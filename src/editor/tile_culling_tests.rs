use super::*;
use serde_json::json;

fn check_edits(generated: bool) {
    let mut p = Project::new();
    let key = p.level_keys()[0];
    let uid = p
        .add_layer("Ground", if generated { "IntGrid" } else { "Tiles" }, 16)
        .unwrap();
    p.resize_level(key, 128 * 16, 64 * 16, 0, 0).unwrap();
    let atlas = p.add_tileset(Path::new("tiles.png"), 16, 64, 64).unwrap();
    p.assign_tileset(uid, atlas).unwrap();
    p.json["defs"]["tilesets"][0]["embedAtlas"] = json!("LdtkIcons");
    p.json["defs"]["tilesets"][0]["relPath"] = Value::Null;
    if generated {
        p.update_layer_properties(
            uid,
            &json!({
                "intGridValues": [{"value": 1, "groupUid": 0}],
                "autoRuleGroups": [{"uid": 50, "active": true, "rules": [{
                    "uid": 51, "active": true, "size": 1, "pattern": [1],
                    "tileRectsIds": [[1]], "chance": 1, "breakOnMatch": true
                }]}]
            }),
        )
        .unwrap();
        let grid: Vec<_> = (0..128 * 64).map(|i| i32::from(i % 128 >= 64)).collect();
        p.layer_mut(key, 0).unwrap()["intGridCsv"] = json!(grid);
        p.rebuild_auto_layers(key).unwrap();
    } else {
        let mut tiles = Vec::new();
        for y in 0..64 {
            for x in 64..128 {
                tiles.push(json!({
                    "px": [x * 16, y * 16], "src": [16, 0],
                    "t": 1, "f": 0, "a": 1, "d": [y * 128 + x]
                }));
            }
        }
        p.layer_mut(key, 0).unwrap()["gridTiles"] = Value::Array(tiles);
    }
    let ctx = egui::Context::default();
    let mut app = EditorApp::empty();
    app.set_project(p);
    app.viewport = Viewport {
        center: [64., 64.],
        zoom: 1.,
    };
    app.world = false;
    app.int_value = 1;
    app.set_atlas_selection(atlas, vec![1]);
    let texture = app.assets.embedded(&ctx).unwrap().id();
    let draw = |app: &mut EditorApp| {
        let rect = Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(128., 128.));
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(rect),
                ..Default::default()
            },
            |ctx| {
                app.draw_project_canvas(
                    ctx,
                    &ctx.layer_painter(egui::LayerId::background()),
                    rect,
                    key,
                );
            },
        );
        output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Mesh(m) if m.texture_id == texture => {
                    Some(m.vertices.as_chunks::<4>().0)
                }
                _ => None,
            })
            .flatten()
            .map(|q| (q[0].pos.x as i32, q[0].pos.y as i32))
            .collect::<Vec<_>>()
    };
    assert!(draw(&mut app).is_empty());
    canvas::TILE_ANCHOR_READS.with(|n| n.set(0));
    assert!(draw(&mut app).is_empty());
    let reads = canvas::TILE_ANCHOR_READS.with(|n| n.get());
    assert!(
        reads < 256,
        "a warm frame read {reads} offscreen tile anchors"
    );

    let begin = |app: &mut EditorApp| {
        app.history.begin(app.project.as_ref().unwrap(), key);
        app.stroke = true;
    };
    begin(&mut app);
    app.paint_cells(&[[2, 2]], false);
    assert_eq!(draw(&mut app), [(32, 32)]);
    app.paint_cells(&[[3, 2], [4, 2]], false);
    let full = draw(&mut app);
    assert_eq!(full.len(), 3);
    assert!(full.contains(&(48, 32)) && full.contains(&(64, 32)));
    app.finish_stroke();
    assert_eq!(draw(&mut app), full);
    begin(&mut app);
    app.paint_cells(&[[3, 2], [4, 2]], true);
    assert_eq!(draw(&mut app), [(32, 32)]);
    app.finish_stroke();
    app.undo_action(false);
    assert_eq!(draw(&mut app), full);
    app.undo_action(true);
    assert_eq!(draw(&mut app), [(32, 32)]);
    if generated {
        app.project.as_mut().unwrap().layer_mut(key, 0).unwrap()["intGridCsv"][2 * 128 + 2] =
            json!(0);
        app.project.as_mut().unwrap().layer_mut(key, 0).unwrap()["intGridCsv"][3 * 128 + 3] =
            json!(1);
        app.project
            .as_mut()
            .unwrap()
            .rebuild_auto_layers(key)
            .unwrap();
        assert_eq!(draw(&mut app), [(48, 48)]);
    } else {
        let tiles = app.project.as_mut().unwrap().layer_mut(key, 0).unwrap()["gridTiles"]
            .as_array_mut()
            .unwrap();
        // Move an offscreen tile into view without changing the allocation or length.
        tiles
            .iter_mut()
            .find(|tile| tile["px"] == json!([1024, 0]))
            .unwrap()["px"] = json!([96, 64]);
        let visible = draw(&mut app);
        assert_eq!(visible.len(), 2);
        assert!(visible.contains(&(96, 64)) && visible.contains(&(32, 32)));

        let small_count = canvas::tile_groups::MIN_INDEXED_TILES - 1;
        app.project.as_mut().unwrap().layer_mut(key, 0).unwrap()["gridTiles"]
            .as_array_mut()
            .unwrap()
            .truncate(small_count);
        draw(&mut app);
        canvas::TILE_ANCHOR_READS.with(|n| n.set(0));
        draw(&mut app);
        assert_eq!(canvas::TILE_ANCHOR_READS.with(|n| n.get()), small_count);
    }
}

#[test]
fn large_manual_tile_culling_after_edits() {
    check_edits(false);
}

#[test]
fn large_auto_tile_culling_after_edits() {
    check_edits(true);
}
