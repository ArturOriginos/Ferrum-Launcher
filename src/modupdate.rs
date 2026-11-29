//! Updating installed mods. The newest compatible version is looked up on Modrinth by the SHA-1
//! checksum of each installed file, so it works for every mod that Modrinth knows, whichever site
//! it was downloaded from. Mods that Modrinth does not know are left alone.

use crate::config::Loader;
use crate::mods::{list_installed, pick_modrinth_file, safe_file_name};
use crate::net::{download, sha1_hex, Job};
use anyhow::Result;
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::{collections::HashMap, fs, path::Path};

#[derive(Clone, Debug)]
pub struct Update {
    /// The installed file that will be replaced.
    pub file: String,
    pub new_file: String,
    pub url: String,
    pub sha1: Option<String>,
}

/// Looks for newer versions of the enabled mods in the folder.
pub fn check(http: &Client, dir: &Path, mc: &str, loader: Loader) -> Result<Vec<Update>> {
    let mut by_hash: HashMap<String, String> = HashMap::new();
    for m in list_installed(dir, &[".jar"]) {
        if !m.enabled {
            continue;
        }
        if let Ok(bytes) = fs::read(dir.join(&m.file)) {
            by_hash.insert(sha1_hex(&bytes), m.file.clone());
        }
    }
    if by_hash.is_empty() {
        return Ok(Vec::new());
    }
    let hashes: Vec<String> = by_hash.keys().cloned().collect();
    let loaders: Vec<String> = loader.modrinth_names().iter().map(|s| s.to_string()).collect();
    let body = json!({
        "hashes": hashes,
        "algorithm": "sha1",
        "loaders": loaders,
        "game_versions": [mc],
    });
    let resp: Value = http
        .post("https://api.modrinth.com/v2/version_files/update")
        .json(&body)
        .send()?
        .error_for_status()?
        .json()?;
    Ok(parse_updates(&resp, &by_hash))
}

/// `resp` maps the checksum of an installed file to the newest compatible version.
fn parse_updates(resp: &Value, by_hash: &HashMap<String, String>) -> Vec<Update> {
    let mut out = Vec::new();
    let Some(obj) = resp.as_object() else {
        return out;
    };
    for (hash, ver) in obj {
        let Some(old) = by_hash.get(hash) else {
            continue;
        };
        let Ok((name, url, sha1)) = pick_modrinth_file(ver) else {
            continue;
        };
        // the newest file is the one that is already installed
        if sha1.as_deref() == Some(hash.as_str()) {
            continue;
        }
        // a file with the same name would not be downloaded over the old one
        if &name == old || safe_file_name(&name).is_err() {
            continue;
        }
        out.push(Update {
            file: old.clone(),
            new_file: name,
            url,
            sha1,
        });
    }
    out.sort_by_key(|u| u.file.to_lowercase());
    out
}

/// Downloads the new file and removes the old one. If the download fails, the old file stays.
pub fn apply(http: &Client, dir: &Path, u: &Update) -> Result<()> {
    let new_name = safe_file_name(&u.new_file)?;
    let dest = dir.join(&new_name);
    download(
        http,
        &Job {
            url: u.url.clone(),
            dest,
            sha1: u.sha1.clone(),
            size: None,
        },
    )?;
    if new_name != u.file {
        let _ = fs::remove_file(dir.join(&u.file));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(file: &str, sha1: &str) -> Value {
        json!({"files": [{"filename": file, "url": "https://cdn.modrinth.com/x", "primary": true, "hashes": {"sha1": sha1}}]})
    }

    #[test]
    fn only_really_newer_files_are_reported() {
        let mut by_hash = HashMap::new();
        by_hash.insert("h_old".to_string(), "sodium-1.0.jar".to_string());
        by_hash.insert("h_same".to_string(), "lithium-2.0.jar".to_string());
        by_hash.insert("h_name".to_string(), "iris-3.0.jar".to_string());
        let resp = json!({
            "h_old": version("sodium-1.1.jar", "h_new"),
            "h_same": version("lithium-2.0.jar", "h_same"),
            "h_name": version("iris-3.0.jar", "h_other"),
            "h_unknown": version("x.jar", "h_x"),
        });
        let list = parse_updates(&resp, &by_hash);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].file, "sodium-1.0.jar");
        assert_eq!(list[0].new_file, "sodium-1.1.jar");
        assert_eq!(list[0].sha1.as_deref(), Some("h_new"));
    }

    #[test]
    fn an_empty_or_odd_answer_gives_no_updates() {
        let by_hash = HashMap::new();
        assert!(parse_updates(&json!({}), &by_hash).is_empty());
        assert!(parse_updates(&json!([]), &by_hash).is_empty());
    }
}
