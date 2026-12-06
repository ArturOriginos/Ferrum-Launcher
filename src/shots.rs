//! The screenshots of an instance: the pictures in its `screenshots` folder.

use crate::config::Instance;
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub path: PathBuf,
    pub name: String,
    /// Seconds since 1970 (0 if unknown).
    pub modified: u64,
}

pub fn dir_of(inst: &Instance) -> PathBuf {
    inst.dir().join("screenshots")
}

/// Minecraft saves PNG files; JPEG and WebP that people put there are shown too.
pub fn is_shot(name: &str) -> bool {
    let l = name.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| l.ends_with(e))
}

/// The pictures of the folder, the newest first.
pub fn list(dir: &Path) -> Vec<Shot> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Shot> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let meta = e.metadata().ok()?;
            if !meta.is_file() || !is_shot(&name) {
                return None;
            }
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Some(Shot { path: e.path(), name, modified })
        })
        .collect();
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| b.name.cmp(&a.name)));
    out
}

/// Deletes one picture of the folder. Only a plain file name of a picture is accepted, so nothing
/// outside the folder can be deleted.
pub fn delete(dir: &Path, name: &str) -> std::io::Result<()> {
    let plain = Path::new(name).file_name().map_or(false, |f| f == std::ffi::OsStr::new(name));
    if !plain || !is_shot(name) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a screenshot file name",
        ));
    }
    fs::remove_file(dir.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ferrum-test-shots-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_pictures_are_screenshots() {
        assert!(is_shot("2026-12-01_10.15.32.png"));
        assert!(is_shot("A.JPG") && is_shot("b.jpeg") && is_shot("c.webp"));
        assert!(!is_shot("notes.txt") && !is_shot("png") && !is_shot(""));
    }

    #[test]
    fn the_newest_picture_comes_first_and_other_files_are_skipped() {
        let d = temp("list");
        fs::write(d.join("2026-12-01_10.00.00.png"), b"a").unwrap();
        fs::write(d.join("readme.txt"), b"x").unwrap();
        fs::create_dir_all(d.join("folder.png")).unwrap();
        fs::write(d.join("2026-12-02_10.00.00.png"), b"b").unwrap();
        let l = list(&d);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].name, "2026-12-02_10.00.00.png");
        assert_eq!(l[1].name, "2026-12-01_10.00.00.png");
        assert!(list(&d.join("missing")).is_empty());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn delete_removes_only_a_picture_inside_the_folder() {
        let d = temp("delete");
        let inner = d.join("shots");
        fs::create_dir_all(&inner).unwrap();
        fs::write(inner.join("a.png"), b"a").unwrap();
        fs::write(d.join("secret.png"), b"s").unwrap();
        fs::write(inner.join("notes.txt"), b"n").unwrap();
        assert!(delete(&inner, "../secret.png").is_err());
        assert!(delete(&inner, "sub/a.png").is_err());
        assert!(delete(&inner, "notes.txt").is_err());
        assert!(d.join("secret.png").exists() && inner.join("notes.txt").exists());
        assert!(delete(&inner, "a.png").is_ok());
        assert!(!inner.join("a.png").exists());
        assert!(delete(&inner, "a.png").is_err());
        let _ = fs::remove_dir_all(&d);
    }
}
