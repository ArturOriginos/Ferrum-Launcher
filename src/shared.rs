//! The shared mods: a set of mods for each mod loader (Forge, NeoForge, Quilt) that is added to every
//! new instance with that loader.
//!
//! The set stores references to projects (Modrinth / CurseForge), not files: mods are made for a
//! Minecraft version, so on the first launch of an instance the newest file for ITS version is
//! installed. A small marker file in the instance remembers which mods were already handled, so a
//! mod that the person deleted from the instance does not come back.

use crate::config::{Instance, Loader, Settings, SharedMod, SHARED_LOADERS};
use crate::mods;
use reqwest::blocking::Client;
use std::{collections::BTreeSet, fs, path::Path};

const MARKER: &str = ".ferrum_shared";

/// Messages of `mods::install` that say the mod has no file for this version: trying again at the
/// next launch would give the same answer.
const PERMANENT: [&str; 3] = ["No mod version for", "No mod files for", "No suitable"];

/// Does this mod loader have a shared set?
pub fn has_tab(loader: Loader) -> bool {
    SHARED_LOADERS.contains(&loader)
}

/// What identifies a mod of the set in the marker file: `Modrinth:AANobbMI`.
pub fn key_of(m: &SharedMod) -> String {
    format!("{}:{}", m.source.label(), m.id)
}

/// The mods of the set that belong to the loader and were not handled yet.
pub fn pending<'a>(list: &'a [SharedMod], loader: Loader, done: &BTreeSet<String>) -> Vec<&'a SharedMod> {
    list.iter()
        .filter(|m| m.loader == loader && !done.contains(&key_of(m)))
        .collect()
}

pub fn read_marker(dir: &Path) -> BTreeSet<String> {
    fs::read_to_string(dir.join(MARKER))
        .map(|t| {
            t.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn write_marker(dir: &Path, done: &BTreeSet<String>) {
    let text: Vec<&str> = done.iter().map(|s| s.as_str()).collect();
    let _ = fs::write(dir.join(MARKER), text.join("\n"));
}

/// Forgets what was installed (when the Minecraft version or the loader of an instance changes).
pub fn reset_marker(dir: &Path) {
    let _ = fs::remove_file(dir.join(MARKER));
}

/// Does the instance have shared mods that are waiting to be installed?
pub fn has_pending(st: &Settings, inst: &Instance) -> bool {
    inst.shared_mods
        && has_tab(inst.loader)
        && !pending(&st.shared_mods, inst.loader, &read_marker(&inst.dir())).is_empty()
}

/// A failure that is worth another try at the next launch (no network, no CurseForge key…), as
/// opposed to a mod that simply has no file for this Minecraft version.
fn worth_retrying(message: &str) -> bool {
    !PERMANENT.iter().any(|p| message.contains(p))
}

/// Installs the shared mods that are still pending. Returns lines for the launch log.
/// A failure of one mod does not stop the others.
pub fn install_for(http: &Client, st: &Settings, inst: &Instance) -> Vec<String> {
    let dir = inst.dir();
    let mut done = read_marker(&dir);
    let todo: Vec<SharedMod> = pending(&st.shared_mods, inst.loader, &done)
        .into_iter()
        .cloned()
        .collect();
    let mut lines = Vec::new();
    if todo.is_empty() {
        return lines;
    }
    let key = mods::curseforge_key(&st.curseforge_key);
    for m in todo {
        let r = mods::install(
            http,
            m.source,
            &key,
            &m.id,
            &inst.mc_version,
            inst.loader,
            &inst.mods_dir(),
            mods::Kind::Mod,
        );
        match r {
            Ok(files) => {
                lines.push(format!("Shared mod '{}' installed: {}", m.title, files.join(", ")));
                done.insert(key_of(&m));
            }
            Err(e) => {
                let msg = format!("{e:#}");
                lines.push(format!("Shared mod '{}' was not installed: {msg}", m.title));
                if !worth_retrying(&msg) {
                    done.insert(key_of(&m));
                }
            }
        }
    }
    write_marker(&dir, &done);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ModSource;

    fn m(loader: Loader, id: &str) -> SharedMod {
        SharedMod {
            loader,
            source: ModSource::Modrinth,
            id: id.to_string(),
            title: id.to_string(),
        }
    }

    #[test]
    fn three_loaders_have_a_tab() {
        assert!(has_tab(Loader::Forge) && has_tab(Loader::NeoForge) && has_tab(Loader::Quilt));
        assert!(!has_tab(Loader::Fabric) && !has_tab(Loader::Vanilla));
    }

    #[test]
    fn only_the_mods_of_the_loader_that_are_not_done_are_pending() {
        let list = vec![m(Loader::Forge, "a"), m(Loader::Forge, "b"), m(Loader::Quilt, "c")];
        let mut done = BTreeSet::new();
        assert_eq!(pending(&list, Loader::Forge, &done).len(), 2);
        assert_eq!(pending(&list, Loader::Quilt, &done).len(), 1);
        assert!(pending(&list, Loader::NeoForge, &done).is_empty());
        done.insert(key_of(&list[0]));
        let left = pending(&list, Loader::Forge, &done);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, "b");
    }

    #[test]
    fn the_same_id_from_two_sources_is_two_mods() {
        let a = m(Loader::Forge, "1");
        let mut b = m(Loader::Forge, "1");
        b.source = ModSource::CurseForge;
        assert_ne!(key_of(&a), key_of(&b));
    }

    #[test]
    fn the_marker_is_kept_between_launches() {
        let dir = std::env::temp_dir().join(format!("ferrum-test-shared-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(read_marker(&dir).is_empty());
        let mut done = BTreeSet::new();
        done.insert("Modrinth:abc".to_string());
        done.insert("CurseForge:42".to_string());
        write_marker(&dir, &done);
        assert_eq!(read_marker(&dir), done);
        reset_marker(&dir);
        assert!(read_marker(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_mod_without_a_file_is_not_retried_but_a_network_problem_is() {
        assert!(!worth_retrying("No mod version for 1.20.1 / Forge"));
        assert!(!worth_retrying("No mod files for 1.20.1 / NeoForge"));
        assert!(!worth_retrying("No suitable version was found"));
        assert!(worth_retrying("error sending request for url (https://api.modrinth.com/v2/project/x)"));
        assert!(worth_retrying("A CurseForge API key is required. Get one at console.curseforge.com"));
    }
}
