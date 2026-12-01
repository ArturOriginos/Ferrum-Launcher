//! What is written inside a mod file (.jar): the mod id, the name, the version and the icon.
//! It is used to show the icons of installed mods and to find out which mod crashed the game.
//! Nothing here touches the network.

use serde_json::Value;
use std::{collections::HashSet, fs, io::Read};

/// Information from `fabric.mod.json`, `quilt.mod.json`, `mods.toml` or `mcmod.info`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub id: Option<String>,
    pub name: Option<String>,
    pub version: Option<String>,
    /// The path of the icon inside the file.
    pub icon: Option<String>,
}

/// Description files are small; anything bigger is cut off.
const MAX_META: u64 = 512 * 1024;

fn read_text(z: &mut zip::ZipArchive<fs::File>, name: &str) -> Option<String> {
    let f = z.by_name(name).ok()?;
    let mut buf = Vec::new();
    f.take(MAX_META).read_to_end(&mut buf).ok()?;
    Some(
        String::from_utf8_lossy(&buf)
            .trim_start_matches('\u{feff}')
            .to_string(),
    )
}

/// Finds the description of the mod inside the file, whichever loader it was made for.
pub fn read_meta(z: &mut zip::ZipArchive<fs::File>) -> Meta {
    if let Some(t) = read_text(z, "fabric.mod.json") {
        if let Ok(v) = serde_json::from_str::<Value>(&t) {
            return meta_fabric(&v);
        }
    }
    if let Some(t) = read_text(z, "quilt.mod.json") {
        if let Ok(v) = serde_json::from_str::<Value>(&t) {
            return meta_quilt(&v);
        }
    }
    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(t) = read_text(z, name) {
            return meta_toml(&t);
        }
    }
    if let Some(t) = read_text(z, "mcmod.info") {
        if let Ok(v) = serde_json::from_str::<Value>(&t) {
            return meta_mcmod(&v);
        }
    }
    Meta::default()
}

/// The folders (packages) that hold classes inside the file, like `me/author/mod/client`.
pub fn packages(z: &zip::ZipArchive<fs::File>) -> HashSet<String> {
    z.file_names()
        .filter(|n| n.ends_with(".class") && !n.starts_with("META-INF/"))
        .filter_map(|n| n.rsplit_once('/').map(|(dir, _)| dir.to_string()))
        .collect()
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// `icon` is a path or a table like `{"16": "a.png", "128": "b.png"}`.
/// From a table the biggest picture up to 256 pixels is taken (else the smallest one).
pub fn icon_path(v: &Value) -> Option<String> {
    if let Some(s) = text(v) {
        return Some(s);
    }
    let obj = v.as_object()?;
    let mut sizes: Vec<(u32, String)> = obj
        .iter()
        .filter_map(|(k, p)| Some((k.parse::<u32>().ok()?, text(p)?)))
        .collect();
    sizes.sort_by_key(|(size, _)| *size);
    sizes
        .iter()
        .rev()
        .find(|(size, _)| *size <= 256)
        .or(sizes.first())
        .map(|(_, p)| p.clone())
}

pub fn meta_fabric(v: &Value) -> Meta {
    Meta {
        id: text(&v["id"]),
        name: text(&v["name"]),
        version: text(&v["version"]),
        icon: icon_path(&v["icon"]),
    }
}

pub fn meta_quilt(v: &Value) -> Meta {
    let q = &v["quilt_loader"];
    Meta {
        id: text(&q["id"]),
        name: text(&q["metadata"]["name"]),
        version: text(&q["version"]),
        icon: icon_path(&q["metadata"]["icon"]),
    }
}

/// Old Forge: a list of mods (or `{"modList": [...]}`); the first one is taken.
pub fn meta_mcmod(v: &Value) -> Meta {
    let first = v
        .as_array()
        .and_then(|a| a.first())
        .or_else(|| v["modList"].as_array().and_then(|a| a.first()));
    let Some(m) = first else {
        return Meta::default();
    };
    Meta {
        id: text(&m["modid"]),
        name: text(&m["name"]),
        version: text(&m["version"]),
        icon: text(&m["logoFile"]),
    }
}

/// A quoted value of a TOML line (`"Create"` or `'Create'`), a trailing comment is ignored.
fn toml_str(v: &str) -> Option<String> {
    let v = v.trim();
    let q = v.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &v[1..];
    let end = rest.find(q)?;
    let s = rest[..end].trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

/// Reads the first `[[mods]]` entry of `mods.toml` / `neoforge.mods.toml` line by line.
/// The `[[dependencies.*]]` tables also have a `modId`, so they are skipped.
pub fn meta_toml(src: &str) -> Meta {
    let mut m = Meta::default();
    let mut section = String::new();
    let mut mods_seen = 0;
    for line in src.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            section = line
                .trim_matches(|c: char| c == '[' || c == ']')
                .trim()
                .to_string();
            if section == "mods" {
                mods_seen += 1;
            }
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let Some(v) = toml_str(v) else {
            continue;
        };
        let first_mod = section == "mods" && mods_seen == 1;
        match k.trim() {
            "modId" if first_mod => m.id = Some(v),
            "displayName" if first_mod => m.name = Some(v),
            "version" if first_mod => {
                // "${file.jarVersion}" is filled in by the build, it is not a real version
                if !v.starts_with("${") {
                    m.version = Some(v);
                }
            }
            "logoFile" if first_mod || section.is_empty() => {
                if first_mod || m.icon.is_none() {
                    m.icon = Some(v);
                }
            }
            _ => {}
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fabric_description_is_read() {
        let v = json!({"id": "sodium", "name": "Sodium", "version": "0.5.8", "icon": "assets/sodium/icon.png"});
        let m = meta_fabric(&v);
        assert_eq!(m.id.as_deref(), Some("sodium"));
        assert_eq!(m.name.as_deref(), Some("Sodium"));
        assert_eq!(m.version.as_deref(), Some("0.5.8"));
        assert_eq!(m.icon.as_deref(), Some("assets/sodium/icon.png"));
    }

    #[test]
    fn the_biggest_reasonable_icon_is_chosen() {
        let v = json!({"16": "a16.png", "128": "a128.png", "512": "a512.png"});
        assert_eq!(icon_path(&v).as_deref(), Some("a128.png"));
        let only_big = json!({"512": "big.png", "1024": "huge.png"});
        assert_eq!(icon_path(&only_big).as_deref(), Some("big.png"));
        assert_eq!(icon_path(&json!(null)), None);
        assert_eq!(icon_path(&json!("")), None);
    }

    #[test]
    fn quilt_description_is_read() {
        let v = json!({"quilt_loader": {"id": "qmod", "version": "1.0", "metadata": {"name": "Q Mod", "icon": "q.png"}}});
        let m = meta_quilt(&v);
        assert_eq!(m.id.as_deref(), Some("qmod"));
        assert_eq!(m.name.as_deref(), Some("Q Mod"));
        assert_eq!(m.icon.as_deref(), Some("q.png"));
    }

    #[test]
    fn mods_toml_reads_only_the_first_mod_and_skips_dependencies() {
        let src = r#"
modLoader="javafml"
logoFile="top.png"
[[mods]]
modId="create"  # the id
version="${file.jarVersion}"
displayName="Create"
logoFile="logo.png"
[[dependencies.create]]
modId="forge"
version="[47,)"
[[mods]]
modId="second"
"#;
        let m = meta_toml(src);
        assert_eq!(m.id.as_deref(), Some("create"));
        assert_eq!(m.name.as_deref(), Some("Create"));
        assert_eq!(m.version, None);
        assert_eq!(m.icon.as_deref(), Some("logo.png"));
    }

    #[test]
    fn mods_toml_top_level_logo_is_a_fallback() {
        let m = meta_toml("logoFile='top.png'\n[[mods]]\nmodId=\"a\"\n");
        assert_eq!(m.icon.as_deref(), Some("top.png"));
    }

    #[test]
    fn old_forge_mcmod_info_is_read() {
        let v = json!([{"modid": "old", "name": "Old Mod", "version": "1.2", "logoFile": "logo.png"}]);
        assert_eq!(meta_mcmod(&v).id.as_deref(), Some("old"));
        let v2 = json!({"modList": [{"modid": "old2"}]});
        assert_eq!(meta_mcmod(&v2).id.as_deref(), Some("old2"));
        assert_eq!(meta_mcmod(&json!({})), Meta::default());
    }

    #[test]
    fn a_jar_is_read_from_disk() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("ferrum-test-jarinfo-{}.jar", std::process::id()));
        let mut w = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        w.start_file("fabric.mod.json", o.clone()).unwrap();
        w.write_all(br#"{"id":"demo","name":"Demo"}"#).unwrap();
        w.start_file("me/author/demo/Main.class", o.clone()).unwrap();
        w.write_all(b"x").unwrap();
        w.start_file("META-INF/other/Skip.class", o.clone()).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        let mut z = zip::ZipArchive::new(fs::File::open(&path).unwrap()).unwrap();
        let meta = read_meta(&mut z);
        assert_eq!(meta.id.as_deref(), Some("demo"));
        let pk = packages(&z);
        assert!(pk.contains("me/author/demo"));
        assert_eq!(pk.len(), 1);
        let _ = fs::remove_file(&path);
    }
}
