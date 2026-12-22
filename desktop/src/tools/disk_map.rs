//! The disk map tool: where the space goes under the home folder or on another disk.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use allclean_engine::{DiskMapRequest, DiskNode, TrashTarget, disk_map_cancellable};
use gpui::Context;

use crate::app::{CleanPlan, Phase, Root};
use crate::i18n::{self, tr};
use crate::tools::places::{self, Place};

/// Levels of folders mapped below the root: as deep as the engine goes, so zooming in
/// keeps finding something.
const MAX_DEPTH: u32 = 6;

pub struct DiskMap {
    pub place: Place,
    pub phase: Phase,
    pub progress: String,
    pub root: Option<DiskNode>,
    /// Folders that could not be read.
    pub skipped: u64,
    /// Paths of the folders from the root down to the one on screen.
    pub trail: Vec<String>,
    /// The child of the folder on screen under the pointer, by index.
    pub hovered: Option<usize>,
    pub selected: HashSet<String>,
    /// Size of the map's box in the last frame, to lay the map out for its shape.
    pub area: Rc<Cell<(f32, f32)>>,
    searched: Place,
    generation: u64,
    cancel: Option<Arc<AtomicBool>>,
}

impl Default for DiskMap {
    fn default() -> Self {
        DiskMap {
            place: None,
            phase: Phase::Idle,
            progress: String::new(),
            root: None,
            skipped: 0,
            trail: Vec::new(),
            hovered: None,
            selected: HashSet::new(),
            area: Rc::new(Cell::new((0.0, 0.0))),
            searched: None,
            generation: 0,
            cancel: None,
        }
    }
}

impl DiskMap {
    /// The folder on screen and the folders above it, from the root down.
    pub fn path_nodes(&self) -> Vec<&DiskNode> {
        let Some(root) = &self.root else {
            return Vec::new();
        };
        let mut nodes = vec![root];
        for path in &self.trail {
            let Some(child) = nodes
                .last()
                .and_then(|node| node.children.iter().find(|c| &c.path == path))
            else {
                break;
            };
            nodes.push(child);
        }
        nodes
    }

    /// The folder on screen.
    pub fn current(&self) -> Option<&DiskNode> {
        self.path_nodes().last().copied()
    }

    /// The parts of the folder on screen worth drawing: anything with a size.
    pub fn shown_children(&self) -> Vec<&DiskNode> {
        self.current()
            .map(|node| node.children.iter().filter(|c| c.size > 0).collect())
            .unwrap_or_default()
    }

    pub fn can_select(node: &DiskNode) -> bool {
        !node.protected && !node.path.is_empty()
    }

    fn chosen(&self) -> Vec<&DiskNode> {
        let mut found = Vec::new();
        if let Some(root) = &self.root {
            collect_selected(root, &self.selected, &mut found);
        }
        found
    }

    pub fn chosen_total(&self) -> (usize, u64) {
        self.chosen()
            .iter()
            .fold((0, 0), |(n, s), node| (n + 1, s + node.size))
    }

    pub fn plan(&self) -> CleanPlan {
        CleanPlan {
            targets: self
                .chosen()
                .into_iter()
                .map(|node| {
                    let target = TrashTarget {
                        path: node.path.clone(),
                        ..TrashTarget::default()
                    };
                    (target, node.size)
                })
                .collect(),
            volumes: places::trash_volumes(&self.searched),
            admin: Vec::new(),
        }
    }

    pub fn forget(&mut self, done: &HashSet<&String>) {
        if let Some(root) = &mut self.root {
            prune(root, done);
        }
        self.selected.retain(|p| !done.contains(p));
        // A folder on the way down that is gone ends the way there.
        let depth = self.path_nodes().len().saturating_sub(1);
        self.trail.truncate(depth);
        self.hovered = None;
    }

    /// The name of the place the map shows, for the first step of the breadcrumb.
    pub fn place_name(&self, volumes: &[allclean_engine::Volume]) -> String {
        match &self.searched {
            None => tr(
                "Sua pasta pessoal",
                "Your home folder",
                "Tu carpeta personal",
            ),
            Some(root) => volumes
                .iter()
                .find(|v| &v.path == root)
                .map(|v| v.name.clone())
                .unwrap_or_else(|| root.clone()),
        }
    }
}

/// Every selected node, without looking inside one already taken.
fn collect_selected<'a>(
    node: &'a DiskNode,
    selected: &HashSet<String>,
    found: &mut Vec<&'a DiskNode>,
) {
    for child in &node.children {
        if DiskMap::can_select(child) && selected.contains(&child.path) {
            found.push(child);
        } else {
            collect_selected(child, selected, found);
        }
    }
}

/// Takes the nodes in `done` out of the tree and their sizes out of every folder above
/// them. Returns the bytes taken out under `node`.
pub fn prune(node: &mut DiskNode, done: &HashSet<&String>) -> u64 {
    let mut removed = 0;
    node.children.retain(|child| {
        let gone = !child.path.is_empty() && done.contains(&child.path);
        if gone {
            removed += child.size;
        }
        !gone
    });
    for child in &mut node.children {
        removed += prune(child, done);
    }
    node.size = node.size.saturating_sub(removed);
    removed
}

impl Root {
    pub fn set_map_place(&mut self, place: Place, cx: &mut Context<Self>) {
        self.disk_map.place = place;
        // Once a map was asked for, a new disk is mapped right away.
        if self.disk_map.phase != Phase::Idle {
            self.map_disk(cx);
        }
        cx.notify();
    }

    pub fn map_disk(&mut self, cx: &mut Context<Self>) {
        self.stop_map();
        self.disk_map.generation += 1;
        let generation = self.disk_map.generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.disk_map.cancel = Some(cancel.clone());
        self.disk_map.phase = Phase::Loading;
        self.disk_map.progress.clear();
        self.disk_map.selected.clear();
        self.disk_map.trail.clear();
        self.disk_map.hovered = None;
        let place = self.disk_map.place.clone();
        let request = DiskMapRequest {
            lang: i18n::lang(),
            rules: self.settings.engine_rules(),
            root: place.clone(),
            max_depth: MAX_DEPTH,
            ..DiskMapRequest::default()
        };
        self.run(
            cx,
            move |progress| disk_map_cancellable(&request, &mut |m| progress.set(m), &cancel),
            move |this, message, cx| {
                if this.disk_map.generation == generation {
                    this.disk_map.progress = message;
                    cx.notify();
                }
            },
            move |this, result, cx| {
                if this.disk_map.generation != generation {
                    return;
                }
                let map = &mut this.disk_map;
                map.cancel = None;
                map.progress.clear();
                map.searched = place;
                match result {
                    Some(result) if result.cancelled => map.phase = Phase::Idle,
                    Some(result) if result.root.is_some() => {
                        map.root = result.root;
                        map.skipped = result.skipped_folders;
                        map.phase = Phase::Loaded;
                    }
                    _ => {
                        map.root = None;
                        map.phase = Phase::Failed;
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Stops the map being drawn up. What was on screen before stays.
    pub fn cancel_map(&mut self, cx: &mut Context<Self>) {
        if self.disk_map.phase != Phase::Loading {
            return;
        }
        self.stop_map();
        self.disk_map.generation += 1;
        self.disk_map.progress.clear();
        self.disk_map.phase = if self.disk_map.root.is_some() {
            Phase::Loaded
        } else {
            Phase::Idle
        };
        cx.notify();
    }

    fn stop_map(&mut self) {
        if let Some(cancel) = self.disk_map.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Opens a folder of the one on screen.
    pub fn zoom_into(&mut self, path: String, cx: &mut Context<Self>) {
        let opens = self
            .disk_map
            .current()
            .and_then(|node| node.children.iter().find(|c| c.path == path))
            .is_some_and(|child| child.is_dir && !child.children.is_empty());
        if opens {
            self.disk_map.trail.push(path);
            self.disk_map.hovered = None;
            cx.notify();
        }
    }

    /// Goes back up to the folder `depth` steps below the root.
    pub fn zoom_to(&mut self, depth: usize, cx: &mut Context<Self>) {
        self.disk_map.trail.truncate(depth);
        self.disk_map.hovered = None;
        cx.notify();
    }

    pub fn hover_map(&mut self, index: usize, on: bool, cx: &mut Context<Self>) {
        let next = if on {
            Some(index)
        } else if self.disk_map.hovered == Some(index) {
            None
        } else {
            self.disk_map.hovered
        };
        if self.disk_map.hovered != next {
            self.disk_map.hovered = next;
            cx.notify();
        }
    }

    pub fn set_map_selected(&mut self, path: &str, on: bool, cx: &mut Context<Self>) {
        if on {
            self.disk_map.selected.insert(path.to_string());
        } else {
            self.disk_map.selected.remove(path);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(path: &str, size: u64, children: Vec<DiskNode>) -> DiskNode {
        DiskNode {
            name: path.rsplit('/').next().unwrap_or_default().to_string(),
            path: path.into(),
            size,
            is_dir: !children.is_empty(),
            protected: false,
            children,
            other_count: None,
        }
    }

    fn sample() -> DiskNode {
        node(
            "/h",
            100,
            vec![
                node(
                    "/h/a",
                    70,
                    vec![node("/h/a/x", 50, vec![]), node("/h/a/y", 20, vec![])],
                ),
                node("/h/b", 30, vec![]),
            ],
        )
    }

    #[test]
    fn pruning_takes_sizes_off_every_folder_above() {
        let mut root = sample();
        let gone = "/h/a/x".to_string();
        let done: HashSet<&String> = [&gone].into_iter().collect();
        assert_eq!(prune(&mut root, &done), 50);
        assert_eq!(root.size, 50);
        assert_eq!(root.children[0].size, 20);
        assert_eq!(root.children[0].children.len(), 1);
    }

    #[test]
    fn the_trail_ends_where_a_folder_is_gone() {
        let mut map = DiskMap {
            root: Some(sample()),
            trail: vec!["/h/a".into()],
            ..DiskMap::default()
        };
        assert_eq!(map.current().map(|n| n.path.as_str()), Some("/h/a"));
        let gone = "/h/a".to_string();
        map.forget(&[&gone].into_iter().collect());
        assert!(map.trail.is_empty());
        assert_eq!(map.current().map(|n| n.size), Some(30));
    }

    #[test]
    fn a_folder_chosen_counts_once_with_what_is_inside() {
        let map = DiskMap {
            root: Some(sample()),
            selected: ["/h/a", "/h/a/x"].iter().map(|s| s.to_string()).collect(),
            ..DiskMap::default()
        };
        assert_eq!(map.chosen_total(), (1, 70));
    }
}
