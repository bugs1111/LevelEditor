use super::{pair, tile_anchor};
use eframe::egui::{Pos2, Rect};
use ldtk_core::Project;
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::HashMap,
    ops::{Deref, DerefMut},
};

pub(crate) const MIN_INDEXED_TILES: usize = 2048;
const GROUP_SIZE: usize = 128;

/// A borrowed tile slice identifies its bounds only while the document is unchanged.
#[derive(Default)]
pub(crate) struct TileGroups(RefCell<HashMap<usize, Vec<Rect>>>);

impl TileGroups {
    pub(super) fn for_each_visible<'a>(
        &self,
        tiles: &'a [Value],
        visible: impl Fn(Rect) -> bool,
        mut draw: impl FnMut(&'a [Value]),
    ) {
        let mut groups = self.0.borrow_mut();
        let bounds = groups.entry(tiles.as_ptr() as usize).or_insert_with(|| {
            tiles
                .chunks(GROUP_SIZE)
                .map(|group| {
                    group.iter().fold(Rect::NOTHING, |bounds, tile| {
                        bounds.union(Rect::from_pos(Pos2::from(pair(tile_anchor(tile), [0.; 2]))))
                    })
                })
                .collect()
        });
        for (group, &bounds) in tiles.chunks(GROUP_SIZE).zip(bounds.iter()) {
            if visible(bounds) {
                draw(group);
            }
        }
    }
}

/// Keep the index with the live editor document, outside saved files and undo snapshots.
pub(crate) struct EditorProject {
    model: Project,
    pub(crate) tile_groups: TileGroups,
}

impl From<Project> for EditorProject {
    fn from(model: Project) -> Self {
        Self {
            model,
            tile_groups: TileGroups::default(),
        }
    }
}

impl Deref for EditorProject {
    type Target = Project;
    fn deref(&self) -> &Project {
        &self.model
    }
}

impl DerefMut for EditorProject {
    fn deref_mut(&mut self) -> &mut Project {
        self.tile_groups.0.get_mut().clear();
        &mut self.model
    }
}
