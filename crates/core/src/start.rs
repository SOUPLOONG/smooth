//! The layout of Start's pinned area: a grid of apps and folders, kept across restarts.
//!
//! Pinned apps stay in one flat list for search, menus and older versions. `StartLayout` adds
//! the order of the large tiles and the user's folders. Entries in `items` are either
//! `app:<id>` or `folder:<id>`; every app is in exactly one place after `normalized`.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Names longer than this are shortened by the caller.
pub const NAME_CHARS: usize = 32;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartFolder {
    pub id: String,
    pub name: String,
    pub apps: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartLayout {
    /// Top-level tiles: `app:<app id>` or `folder:<folder id>`.
    pub items: Vec<String>,
    pub folders: Vec<StartFolder>,
}

impl StartLayout {
    pub fn from_pins(pins: &[String]) -> Self {
        let mut seen = HashSet::new();
        Self { items: pins.iter().filter(|id| seen.insert(*id)).map(|id| format!("app:{id}")).collect(), folders: Vec::new() }
    }

    /// Drop dangling references, copies and folders that are not on the grid. Older or hand-edited
    /// settings must never be able to show the same app twice or make a pin disappear silently.
    pub fn normalized(&self) -> Self {
        let mut out = Self::default();
        let mut seen_apps = HashSet::new();
        let mut seen_folders = HashSet::new();
        for item in &self.items {
            if let Some(id) = item.strip_prefix("app:") {
                if !id.is_empty() && seen_apps.insert(id.to_string()) {
                    out.items.push(item.clone());
                }
            } else if let Some(id) = item.strip_prefix("folder:") {
                if seen_folders.contains(id) {
                    continue;
                }
                let Some(folder) = self.folders.iter().find(|f| f.id == id) else { continue };
                let mut apps = Vec::new();
                for app in &folder.apps {
                    if seen_apps.insert(app.clone()) {
                        apps.push(app.clone());
                    }
                }
                seen_folders.insert(id.to_string());
                out.folders.push(StartFolder { id: folder.id.clone(), name: if folder.name.trim().is_empty() { "Folder".into() } else { folder.name.clone() }, apps });
                out.items.push(item.clone());
            }
        }
        out
    }

    /// All pinned apps in Start order, including the ones inside folders. This is what the search
    /// menu's Pin / Unpin entry and the old `start_pins` setting see.
    pub fn flat_apps(&self) -> Vec<String> {
        let mut out = Vec::new();
        for item in &self.items {
            if let Some(id) = item.strip_prefix("app:") {
                out.push(id.to_string());
            } else if let Some(folder) = item.strip_prefix("folder:").and_then(|id| self.folders.iter().find(|f| f.id == id)) {
                out.extend(folder.apps.iter().cloned());
            }
        }
        out
    }

    pub fn folder(&self, id: &str) -> Option<&StartFolder> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub fn folder_mut(&mut self, id: &str) -> Option<&mut StartFolder> {
        self.folders.iter_mut().find(|f| f.id == id)
    }

    fn fresh_id(&self) -> String {
        for n in 1.. {
            let id = format!("f{n}");
            if !self.folders.iter().any(|f| f.id == id) {
                return id;
            }
        }
        unreachable!()
    }

    /// Make a folder at the end of the pinned grid. Returns its id.
    pub fn add_folder(&mut self, name: &str) -> String {
        let id = self.fresh_id();
        let name = shorten_name(name.trim());
        let name = if name.is_empty() { "Folder".to_string() } else { name };
        self.folders.push(StartFolder { id: id.clone(), name, apps: Vec::new() });
        self.items.push(format!("folder:{id}"));
        id
    }

    /// Drop one pinned app onto another to make a new folder in place, the Windows Start gesture.
    /// The app that was under the pointer comes first. Only apps on the main grid can be merged;
    /// folders, apps already inside a folder and tiles from the all-apps list are not top-level pins.
    pub fn merge_apps(&mut self, dragged: &str, target: &str, name: &str) -> Option<String> {
        if dragged == target {
            return None;
        }
        let dragged_item = format!("app:{dragged}");
        let target_item = format!("app:{target}");
        let from = self.items.iter().position(|item| item == &dragged_item)?;
        let onto = self.items.iter().position(|item| item == &target_item)?;
        // The new folder takes the target's place after the dragged tile has been lifted out.
        let at = if from < onto { onto - 1 } else { onto };
        let id = self.fresh_id();
        let name = shorten_name(name);
        let name = if name.is_empty() { "Folder".to_string() } else { name };
        self.items.retain(|item| item != &dragged_item && item != &target_item);
        self.items.insert(at.min(self.items.len()), format!("folder:{id}"));
        self.folders.push(StartFolder { id: id.clone(), name, apps: vec![target.to_string(), dragged.to_string()] });
        Some(id)
    }

    pub fn rename_folder(&mut self, id: &str, name: &str) -> bool {
        let name = shorten_name(name.trim());
        if name.is_empty() {
            return false;
        }
        let Some(folder) = self.folder_mut(id) else { return false };
        folder.name = name;
        true
    }

    /// Put a folder's apps back on the main grid, where the folder was.
    pub fn ungroup(&mut self, id: &str) -> bool {
        let Some(pos) = self.items.iter().position(|i| i == &format!("folder:{id}")) else { return false };
        let Some(folder) = self.folder(id).cloned() else { return false };
        self.items.remove(pos);
        self.folders.retain(|f| f.id != id);
        for (n, app) in folder.apps.into_iter().enumerate() {
            if !self.items.iter().any(|i| i == &format!("app:{app}")) {
                let entry = format!("app:{app}");
                let at = (pos + n).min(self.items.len());
                self.items.insert(at, entry);
            }
        }
        true
    }

    /// Move a top-level tile to another place on the grid. Works for apps and folders alike.
    pub fn move_item(&mut self, from: usize, to: usize) -> bool {
        if from == to || from >= self.items.len() || to >= self.items.len() {
            return false;
        }
        crate::layout::move_item(&mut self.items, from, to);
        true
    }

    /// Drag a pinned app onto a folder: it leaves the main grid and joins the end of that folder.
    pub fn move_app_to_folder(&mut self, app_id: &str, folder_id: &str) -> bool {
        let item = format!("app:{app_id}");
        let Some(pos) = self.items.iter().position(|i| i == &item) else { return false };
        let Some(folder) = self.folder_mut(folder_id) else { return false };
        if folder.apps.iter().any(|a| a == app_id) {
            return false;
        }
        folder.apps.push(app_id.to_string());
        self.items.remove(pos);
        true
    }

    /// Take an app out of a folder and pin it at the end of the main grid.
    pub fn unfile(&mut self, app_id: &str) -> bool {
        let Some(folder) = self.folders.iter_mut().find(|f| f.apps.iter().any(|a| a == app_id)) else { return false };
        folder.apps.retain(|a| a != app_id);
        let item = format!("app:{app_id}");
        if !self.items.contains(&item) {
            self.items.push(item);
        }
        true
    }

    /// Reorder the apps shown inside one folder.
    pub fn reorder_folder(&mut self, folder_id: &str, from: usize, to: usize) -> bool {
        let Some(folder) = self.folder_mut(folder_id) else { return false };
        if from == to || from >= folder.apps.len() || to >= folder.apps.len() {
            return false;
        }
        crate::layout::move_item(&mut folder.apps, from, to);
        true
    }

    /// Pin an app unless it is already pinned (at the top level or inside a folder).
    pub fn add_pin(&mut self, app_id: &str) {
        if !self.flat_apps().iter().any(|a| a == app_id) {
            self.items.push(format!("app:{app_id}"));
        }
    }

    /// Unpin an app wherever it is. Folders stay, even when they become empty.
    pub fn remove_pin(&mut self, app_id: &str) {
        let item = format!("app:{app_id}");
        self.items.retain(|i| i != &item);
        for folder in &mut self.folders {
            folder.apps.retain(|a| a != app_id);
        }
    }

    /// Let the taskbar or Start menu's Pin entry follow pinned apps.
    pub fn pin(&mut self, app_id: &str, on: bool) {
        if on {
            self.add_pin(app_id);
        } else {
            self.remove_pin(app_id);
        }
    }
}

/// Trim and cut a folder name without splitting a character.
pub fn shorten_name(name: &str) -> String {
    name.trim().chars().take(NAME_CHARS).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> StartLayout {
        StartLayout::from_pins(&["a".into(), "b".into(), "c".into(), "d".into()])
    }

    #[test]
    fn old_pins_become_the_same_grid_in_order() {
        let l = StartLayout::from_pins(&["a".into(), "b".into(), "b".into(), "c".into()]);
        assert_eq!(l.items, ["app:a", "app:b", "app:c"]);
        assert_eq!(l.flat_apps(), ["a", "b", "c"]);
    }

    #[test]
    fn folders_can_be_made_renamed_and_ungrouped_without_losing_pins() {
        let mut l = layout();
        let f = l.add_folder("  Work  ");
        assert_eq!(f, "f1");
        assert_eq!(l.items.last().unwrap(), "folder:f1");
        assert!(l.rename_folder(&f, "Research"));
        assert!(!l.rename_folder(&f, "   "));
        assert_eq!(l.folder(&f).unwrap().name, "Research");
        assert!(l.move_app_to_folder("b", &f));
        assert!(l.move_app_to_folder("c", &f));
        assert_eq!(l.folder(&f).unwrap().apps, ["b", "c"]);
        assert_eq!(l.items, ["app:a", "app:d", "folder:f1"]);
        assert_eq!(l.flat_apps(), ["a", "d", "b", "c"]);
        assert!(l.ungroup(&f));
        assert!(l.folder(&f).is_none());
        assert_eq!(l.items, ["app:a", "app:d", "app:b", "app:c"]);
        assert_eq!(l.flat_apps(), ["a", "d", "b", "c"]);
    }

    #[test]
    fn a_second_folder_gets_a_new_id_and_stays_separate() {
        let mut l = layout();
        let first = l.add_folder("One");
        let second = l.add_folder("Two");
        assert_ne!(first, second);
        assert!(l.move_app_to_folder("a", &first));
        assert!(l.move_app_to_folder("b", &second));
        assert_eq!(l.folder(&first).unwrap().apps, ["a"]);
        assert_eq!(l.folder(&second).unwrap().apps, ["b"]);
        assert!(!l.move_app_to_folder("a", &second)); // already inside a folder, not at the top level
    }

    #[test]
    fn top_level_tiles_reorder_as_whole_units() {
        let mut l = layout();
        let f = l.add_folder("One");
        assert!(l.move_app_to_folder("b", &f));
        assert_eq!(l.items, ["app:a", "app:c", "app:d", "folder:f1"]);
        assert!(l.move_item(1, 2)); // c past d, before the folder; the folder stays one tile
        assert_eq!(l.items, ["app:a", "app:d", "app:c", "folder:f1"]);
        assert!(l.move_item(3, 0));
        assert_eq!(l.items, ["folder:f1", "app:a", "app:d", "app:c"]);
        assert_eq!(l.flat_apps(), ["b", "a", "d", "c"]);
        assert!(!l.move_item(0, 0));
        assert!(!l.move_item(0, 9));
    }

    #[test]
    fn inside_a_folder_apps_reorder_and_one_can_move_out_to_pinned() {
        let mut l = layout();
        let f = l.add_folder("One");
        l.move_app_to_folder("a", &f);
        l.move_app_to_folder("c", &f);
        l.move_app_to_folder("d", &f);
        assert!(l.reorder_folder(&f, 0, 2));
        assert_eq!(l.folder(&f).unwrap().apps, ["c", "d", "a"]);
        assert!(l.unfile("d"));
        assert_eq!(l.folder(&f).unwrap().apps, ["c", "a"]);
        assert_eq!(l.items, ["app:b", "folder:f1", "app:d"]);
        assert!(!l.unfile("d")); // already on the main grid
    }

    #[test]
    fn pin_and_unpin_work_inside_folders_and_keep_empty_folders() {
        let mut l = layout();
        let f = l.add_folder("One");
        l.move_app_to_folder("a", &f);
        l.add_pin("a"); // already inside a folder
        l.add_pin("new");
        assert_eq!(l.items, ["app:b", "app:c", "app:d", "folder:f1", "app:new"]);
        l.remove_pin("a");
        assert!(l.folder(&f).unwrap().apps.is_empty());
        assert!(l.items.contains(&format!("folder:{f}")));
        assert_eq!(l.flat_apps(), ["b", "c", "d", "new"]);
        l.pin("new", false);
        assert!(!l.flat_apps().contains(&"new".into()));
        l.pin("new", true);
        assert_eq!(l.items.last().unwrap(), "app:new");
    }

    #[test]
    fn broken_settings_are_repaired_instead_of_duplicating_apps() {
        let broken = StartLayout {
            items: vec!["app:a".into(), "folder:missing".into(), "folder:f1".into(), "app:a".into(), "app:b".into(), "folder:f1".into()],
            folders: vec![
                StartFolder { id: "f1".into(), name: " ".into(), apps: vec!["b".into(), "c".into(), "c".into(), "a".into(), "ghost".into()] },
                StartFolder { id: "orphan".into(), name: "Orphan".into(), apps: vec!["z".into()] },
            ],
        };
        let l = broken.normalized();
        assert_eq!(l.items, ["app:a", "folder:f1"]);
        assert_eq!(l.folders.len(), 1);
        assert_eq!(l.folders[0].name, "Folder");
        assert_eq!(l.folders[0].apps, ["b", "c", "ghost"]);
        assert_eq!(l.flat_apps(), ["a", "b", "c", "ghost"]);
        assert_eq!(l.normalized(), l);
    }

    #[test]
    fn names_are_trimmed_and_bounded_without_breaking_characters() {
        assert_eq!(shorten_name("  学习资料  "), "学习资料");
        let long = "文".repeat(60);
        assert_eq!(shorten_name(&long).chars().count(), NAME_CHARS);
        let mut l = layout();
        let f = l.add_folder(&long);
        assert_eq!(l.folder(&f).unwrap().name, shorten_name(&long));
    }

    #[test]
    fn dropping_an_app_onto_another_makes_a_folder_in_the_targets_place() {
        // Drag a from the left onto c: [a b c d] -> [b (c a) d].
        let mut l = layout();
        let f = l.merge_apps("a", "c", "  新文件夹  ").unwrap();
        assert_eq!(f, "f1");
        assert_eq!(l.items, ["app:b", "folder:f1", "app:d"]);
        assert_eq!(l.folder(&f).unwrap().name, "新文件夹");
        assert_eq!(l.folder(&f).unwrap().apps, ["c", "a"]);
        assert_eq!(l.flat_apps(), ["b", "c", "a", "d"]);
        // The new folder behaves like any other: it takes another app and can be ungrouped.
        assert!(l.move_app_to_folder("d", &f));
        assert_eq!(l.items, ["app:b", "folder:f1"]);
        assert_eq!(l.folder(&f).unwrap().apps, ["c", "a", "d"]);
        assert!(l.ungroup(&f));
        assert_eq!(l.items, ["app:b", "app:c", "app:a", "app:d"]);
        assert_eq!(l.flat_apps(), ["b", "c", "a", "d"]);
    }

    #[test]
    fn merging_from_right_to_left_keeps_the_other_tiles_order_and_rejects_non_pairs() {
        // Drag d from the right onto b: [a b c d] -> [a (b d) c].
        let mut l = layout();
        let f = l.merge_apps("d", "b", " ").unwrap();
        assert_eq!(l.items, ["app:a", "folder:f1", "app:c"]);
        assert_eq!(l.folder(&f).unwrap().name, "Folder");
        assert_eq!(l.folder(&f).unwrap().apps, ["b", "d"]);
        assert_eq!(l.flat_apps(), ["a", "b", "d", "c"]);
        assert_eq!(l.merge_apps("a", "a", "x"), None);
        assert_eq!(l.merge_apps("a", "ghost", "x"), None);
        assert_eq!(l.merge_apps(&f, "a", "x"), None);
        // An app already inside a folder cannot be taken out by this operation.
        let other = l.add_folder("Other");
        assert_eq!(l.merge_apps("d", "a", "x"), None);
        assert_eq!(l.merge_apps("a", other.as_str(), "x"), None);
        assert_eq!(l.flat_apps(), ["a", "b", "d", "c"]);
    }
}
