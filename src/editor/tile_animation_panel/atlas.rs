use super::*;
use egui::{PointerButton, Pos2};

pub(super) struct Sheet {
    texture: Option<egui::TextureHandle>,
    size: Vec2,
    cell: f32,
    padding: f32,
    stride: f32,
    cols: i64,
    rows: i64,
}

impl Sheet {
    pub(super) fn new(def: &Value, texture: Option<egui::TextureHandle>) -> Self {
        let size = texture
            .as_ref()
            .map(|t| t.size_vec2())
            .unwrap_or_else(|| egui::vec2(number(def, "pxWid", 0.), number(def, "pxHei", 0.)));
        let cell = number(def, "tileGridSize", 16.).max(1.);
        let padding = number(def, "padding", 0.).max(0.);
        let stride = cell + number(def, "spacing", 0.).max(0.);
        let count = |length: f32| ((length - 2. * padding) / stride).ceil().max(0.) as i64;
        Self {
            texture,
            size,
            cell,
            padding,
            stride,
            cols: def["__cWid"]
                .as_i64()
                .filter(|n| *n > 0)
                .unwrap_or_else(|| count(size.x)),
            rows: def["__cHei"]
                .as_i64()
                .filter(|n| *n > 0)
                .unwrap_or_else(|| count(size.y)),
        }
    }

    fn pixels(&self, id: i64) -> Option<Rect> {
        if self.cols == 0 || id < 0 || id / self.cols >= self.rows {
            return None;
        }
        let grid = egui::vec2((id % self.cols) as f32, (id / self.cols) as f32);
        Some(Rect::from_min_size(
            (Vec2::splat(self.padding) + grid * self.stride).to_pos2(),
            Vec2::splat(self.cell),
        ))
    }

    fn tile_at(&self, point: Vec2) -> Option<i64> {
        let local = point - Vec2::splat(self.padding);
        if local.min_elem() < 0.
            || local.x % self.stride >= self.cell
            || local.y % self.stride >= self.cell
        {
            return None;
        }
        let x = (local.x / self.stride).floor() as i64;
        let y = (local.y / self.stride).floor() as i64;
        (x < self.cols && y < self.rows).then_some(y * self.cols + x)
    }

    pub(super) fn draw(&self, painter: &egui::Painter, dest: Rect, tile: i64) {
        if let (Some(texture), Some(source)) = (&self.texture, self.pixels(tile)) {
            let uv = Rect::from_min_max(
                (source.min.to_vec2() / self.size).to_pos2(),
                (source.max.to_vec2() / self.size).to_pos2(),
            );
            painter.image(texture.id(), dest, uv, Color32::WHITE);
        }
    }
}

pub(super) enum Action {
    Base(i64),
    Frames(frames::FrameEdit),
}

#[derive(Clone, Copy)]
pub(super) struct AtlasPress {
    button: PointerButton,
    first: i64,
    origin: Pos2,
    dragged: bool,
    lifted: bool,
}

fn gestures(
    ui: &egui::Ui,
    image: Rect,
    zoom: f32,
    sheet: &Sheet,
    state: &mut TileAnimationEditor,
) -> (Option<Action>, Option<Rect>) {
    let response = ui.interact(image, ui.id().with("atlas cells"), Sense::click_and_drag());
    let point = ui.input(|i| i.pointer.interact_pos());
    let over_image = response.contains_pointer()
        && point.is_some_and(|p| image.intersect(ui.clip_rect()).contains(p));
    let hit = point
        .filter(|_| over_image)
        .and_then(|p| sheet.tile_at((p - image.min) / zoom));
    if ui.input(|i| !i.focused || i.key_pressed(Key::Escape)) {
        state.atlas_press = None;
        return (None, None);
    }
    if state.atlas_press.is_none()
        && let (Some(first), Some(origin)) = (hit, point)
        && let Some(button) = [PointerButton::Primary, PointerButton::Secondary]
            .into_iter()
            .find(|&button| {
                (!state.picking_base || button == PointerButton::Primary)
                    && ui.input(|i| i.pointer.button_pressed(button))
            })
    {
        state.atlas_press = Some(AtlasPress {
            button,
            first,
            origin,
            dragged: false,
            lifted: false,
        });
    }
    let Some(mut press) = state.atlas_press.take() else {
        return (None, None);
    };
    let released = ui.input(|i| i.pointer.button_released(press.button));
    if !released && !ui.input(|i| i.pointer.button_down(press.button))
        || press.lifted && !egui::DragAndDrop::has_payload_of_type::<frames::Drag>(ui.ctx())
    {
        return (None, None);
    }
    let threshold = ui.ctx().options(|o| o.input_options.max_click_dist);
    press.dragged |= point.is_some_and(|p| p.distance(press.origin) > threshold);
    let lift = press.dragged
        && !over_image
        && !state.picking_base
        && press.button == PointerButton::Primary;
    if lift && !press.lifted {
        egui::DragAndDrop::set_payload(ui.ctx(), frames::Drag::Tile(press.first));
    } else if !lift && press.lifted {
        egui::DragAndDrop::clear_payload(ui.ctx());
    }
    press.lifted = lift;
    if !released {
        state.atlas_press = Some(press);
    }
    let Some(last) = hit else { return (None, None) };
    if state.picking_base {
        return (
            (released && !press.dragged && last == press.first).then_some(Action::Base(last)),
            None,
        );
    }
    let (ax, ay) = (press.first % sheet.cols, press.first / sheet.cols);
    let (bx, by) = (last % sheet.cols, last / sheet.cols);
    let (left, right) = (ax.min(bx), ax.max(bx));
    let (top, bottom) = (ay.min(by), ay.max(by));
    if released {
        let ids = (top..=bottom)
            .flat_map(|y| (left..=right).map(move |x| y * sheet.cols + x))
            .collect();
        return (
            Some(Action::Frames(
                if press.button == PointerButton::Secondary {
                    frames::FrameEdit::RemoveTiles(ids)
                } else {
                    frames::FrameEdit::Append(ids)
                },
            )),
            None,
        );
    }
    let from = sheet.pixels(top * sheet.cols + left).unwrap().min;
    let to = sheet.pixels(bottom * sheet.cols + right).unwrap().max;
    (
        None,
        Some(Rect::from_min_max(
            image.min + from.to_vec2() * zoom,
            image.min + to.to_vec2() * zoom,
        )),
    )
}

pub(super) fn checkerboard(ui: &egui::Ui, rect: Rect, pixels: Vec2) {
    egui::Image::new(egui::include_image!("../../../assets/img/transparency.png"))
        .texture_options(egui::TextureOptions::NEAREST_REPEAT)
        .uv(Rect::from_min_size(Pos2::ZERO, pixels / 8.))
        .paint_at(ui, rect);
}

pub(super) fn show(
    ui: &mut egui::Ui,
    grid: Rect,
    sheet: &Sheet,
    state: &mut TileAnimationEditor,
    definition: Option<&TileAnimation>,
    editable: bool,
) -> Option<Action> {
    backdrop(ui, grid);
    let Some(texture) = &sheet.texture else {
        ui.painter().text(
            grid.center(),
            Align2::CENTER_CENTER,
            locale::tr(ui, "Atlas image unavailable"),
            theme::TextRole::PropertyLabel.font(),
            ui.visuals().weak_text_color(),
        );
        return None;
    };
    let mut viewport = child(ui, "animation atlas", grid.shrink(2.));
    let target_cell = if grid.width() >= 430. && grid.height() >= 475. {
        32.
    } else {
        24.
    };
    let zoom = (target_cell / sheet.cell).floor().clamp(1., 4.);
    egui::ScrollArea::both()
        .id_salt(("animation atlas", state.tileset))
        .auto_shrink([false, false])
        .scroll_source(egui::scroll_area::ScrollSource {
            drag: false,
            ..Default::default()
        })
        .show(&mut viewport, |ui| {
            let size = sheet.size * zoom;
            let lane = ui
                .allocate_exact_size(
                    egui::vec2(
                        size.x.max(ui.available_width().min(grid.width() - 4.)),
                        size.y,
                    ),
                    Sense::hover(),
                )
                .0;
            let image = Rect::from_min_size(
                lane.min + egui::vec2(((lane.width() - size.x) / 2.).floor(), 0.),
                size,
            );
            let painter = ui.painter();
            painter.add(
                egui::Shadow {
                    offset: [0, 0],
                    blur: (16. * zoom) as u8,
                    spread: 0,
                    color: Color32::BLACK,
                }
                .as_shape(image, 0),
            );
            painter.rect_stroke(
                image,
                0.,
                Stroke::new(zoom, Color32::from_black_alpha(102)),
                StrokeKind::Outside,
            );
            painter.rect_filled(image, 0., theme::MEDIUM);
            checkerboard(ui, image, sheet.size);
            painter.image(
                texture.id(),
                image,
                Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.)),
                Color32::WHITE,
            );
            let cell_rect = |id| {
                sheet.pixels(id).map(|r| {
                    Rect::from_min_size(image.min + r.min.to_vec2() * zoom, r.size() * zoom)
                })
            };
            if let Some(a) = definition {
                let used: HashSet<_> = a.frames.iter().map(|f| f.tile_id).collect();
                for &id in &used {
                    if let Some(r) = cell_rect(id)
                        && ui.is_rect_visible(r)
                    {
                        painter.rect_filled(
                            r,
                            0.,
                            Color32::from_rgba_unmultiplied(0, 102, 255, 50),
                        );
                        painter.rect_stroke(
                            r,
                            0.,
                            Stroke::new(zoom, Color32::from_rgb(0, 102, 255)),
                            StrokeKind::Inside,
                        );
                    }
                }
                if let Some(r) = cell_rect(a.base_tile_id) {
                    let border = if used.contains(&a.base_tile_id) {
                        r.shrink(zoom)
                    } else {
                        r
                    };
                    painter.rect_stroke(
                        border,
                        0.,
                        Stroke::new(2_f32, theme::ACCENT),
                        StrokeKind::Inside,
                    );
                }
            }
            if !editable || (!state.picking_base && state.base.is_none()) {
                return None;
            }
            if let Some(pos) = ui.ctx().pointer_hover_pos()
                && ui.rect_contains_pointer(image)
                && let Some(r) = sheet.tile_at((pos - image.min) / zoom).and_then(cell_rect)
            {
                painter.rect_stroke(
                    r,
                    0.,
                    Stroke::new(1_f32, Color32::WHITE),
                    StrokeKind::Inside,
                );
            }
            let (action, marquee) = gestures(ui, image, zoom, sheet, state);
            if let Some(r) = marquee {
                let right = state
                    .atlas_press
                    .is_some_and(|p| p.button == PointerButton::Secondary);
                painter.rect_stroke(
                    r,
                    0.,
                    Stroke::new(
                        2_f32,
                        if right {
                            Color32::LIGHT_RED
                        } else {
                            Color32::WHITE
                        },
                    ),
                    StrokeKind::Inside,
                );
            }
            action
        })
        .inner
}
