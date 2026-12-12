//! Where a tool looks: the home folder, or the root of another mounted disk.

use allclean_engine::{Volume, VolumesRequest, list_volumes};
use gpui::Context;

use crate::app::Root;
use crate::i18n;

/// The place a tool looks in. `None` is the home folder, `Some` the root of another disk.
pub type Place = Option<String>;

/// The disks to open up for cleaning inside `place`. The home folder needs none.
pub fn trash_volumes(place: &Place) -> Vec<String> {
    place.iter().cloned().collect()
}

/// The disks a tool can look in besides the home folder: mounted, not the system disk.
pub fn other_disks(volumes: &[Volume]) -> impl Iterator<Item = &Volume> {
    volumes.iter().filter(|v| !v.is_system)
}

/// True when `place` is still something the picker offers.
pub fn is_offered(place: &Place, volumes: &[Volume]) -> bool {
    match place {
        None => true,
        Some(root) => other_disks(volumes).any(|v| &v.path == root),
    }
}

impl Root {
    /// Reads the mounted disks again, off the UI thread, for the disk pickers.
    pub fn refresh_volumes(&mut self, cx: &mut Context<Self>) {
        if self.volumes_loading {
            return;
        }
        self.volumes_loading = true;
        let request = VolumesRequest { lang: i18n::lang() };
        self.run(
            cx,
            move |_| list_volumes(&request).volumes,
            |_, _, _| {},
            |this, volumes, cx| {
                this.volumes_loading = false;
                if let Some(volumes) = volumes {
                    this.volumes = volumes;
                    this.forget_missing_places();
                }
                cx.notify();
            },
        );
    }

    /// A disk that was taken out goes back to the home folder in every tool.
    fn forget_missing_places(&mut self) {
        if !is_offered(&self.large.place, &self.volumes) {
            self.large.place = None;
        }
        if !is_offered(&self.disk_map.place, &self.volumes) {
            self.disk_map.place = None;
        }
        if !is_offered(&self.dupes.place, &self.volumes) {
            self.dupes.place = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(path: &str, is_system: bool) -> Volume {
        Volume {
            name: path.to_string(),
            path: path.to_string(),
            total_bytes: 100,
            free_bytes: 50,
            is_system,
            is_removable_or_external: false,
        }
    }

    #[test]
    fn only_other_disks_are_offered() {
        let volumes = vec![volume("/", true), volume("/mnt/data", false)];
        assert!(is_offered(&None, &volumes));
        assert!(is_offered(&Some("/mnt/data".into()), &volumes));
        assert!(!is_offered(&Some("/".into()), &volumes));
        assert!(!is_offered(&Some("/mnt/gone".into()), &volumes));
    }

    #[test]
    fn the_home_folder_opens_up_no_disk() {
        assert!(trash_volumes(&None).is_empty());
        assert_eq!(
            trash_volumes(&Some("D:\\".into())),
            vec!["D:\\".to_string()]
        );
    }
}
