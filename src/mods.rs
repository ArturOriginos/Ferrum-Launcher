use crate::config::{Loader, ModSource};
use crate::net::{download, Job};
use anyhow::{anyhow, bail, Context, Result};
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

/// The CurseForge key. It is user-provided only: embedding a shared key into a public build
/// is against CurseForge rules, so everyone enters their own in the settings.
pub fn curseforge_key(from_settings: &str) -> String {
    from_settings.trim().to_string()
}

/// What is searched and installed: mods, resource packs, shaders or whole modpacks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mod,
    ResourcePack,
    Shader,
    Modpack,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Mod => "Mods",
            Kind::ResourcePack => "Resource packs",
            Kind::Shader => "Shaders",
            Kind::Modpack => "Modpacks",
        }
    }

    fn modrinth_type(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::ResourcePack => "resourcepack",
            Kind::Shader => "shader",
            Kind::Modpack => "modpack",
        }
    }

    /// CurseForge `classId`.
    fn cf_class(self) -> u32 {
        match self {
            Kind::Mod => 6,
            Kind::ResourcePack => 12,
            Kind::Shader => 6552,
            Kind::Modpack => 4471,
        }
    }

    /// The folder of the instance where the files go (empty for modpacks, they become instances).
    pub fn folder(self) -> &'static str {
        match self {
            Kind::Mod => "mods",
            Kind::ResourcePack => "resourcepacks",
            Kind::Shader => "shaderpacks",
            Kind::Modpack => "",
        }
    }

    /// File extensions of the installed files.
    pub fn exts(self) -> &'static [&'static str] {
        match self {
            Kind::Mod => &[".jar"],
            Kind::ResourcePack | Kind::Shader => &[".zip"],
            Kind::Modpack => &[],
        }
    }
}

#[derive(Clone, Debug)]
pub struct ModHit {
    pub source: ModSource,
    pub id: String,
    pub title: String,
    pub author: String,
    pub description: String,
    pub downloads: u64,
    /// Link to the icon of the mod (shown in the search results).
    pub icon_url: Option<String>,
}

pub fn search(
    http: &Client,
    source: ModSource,
    cf_key: &str,
    query: &str,
    mc: &str,
    loader: Loader,
    kind: Kind,
) -> Result<Vec<ModHit>> {
    match source {
        ModSource::Modrinth => modrinth_search(http, query, mc, loader, kind),
        ModSource::CurseForge => cf_search(http, cf_key, query, mc, loader, kind),
    }
}

pub fn install(
    http: &Client,
    source: ModSource,
    cf_key: &str,
    id: &str,
    mc: &str,
    loader: Loader,
    dir: &Path,
    kind: Kind,
) -> Result<Vec<String>> {
    fs::create_dir_all(dir)?;
    let mut done = HashSet::new();
    let mut log = Vec::new();
    match kind {
        Kind::Mod => match source {
            ModSource::Modrinth => modrinth_install(http, id, mc, loader, dir, &mut done, &mut log)?,
            ModSource::CurseForge => cf_install(http, cf_key, id, mc, loader, dir, &mut done, &mut log)?,
        },
        Kind::ResourcePack | Kind::Shader => {
            let (name, url, sha1) = match source {
                ModSource::Modrinth => modrinth_latest_file(http, id, Some(mc))?,
                ModSource::CurseForge => {
                    let params = vec![("gameVersion", mc.to_string()), ("pageSize", "20".to_string())];
                    let (name, url) = cf_latest_file(http, cf_key, id, &params)?;
                    (name, url, None)
                }
            };
            let dest = dir.join(safe_file_name(&name)?);
            download(http, &Job { url, dest, sha1, size: None })?;
            log.push(name);
        }
        Kind::Modpack => bail!("Modpacks are installed as new instances"),
    }
    Ok(log)
}

/// Downloads the newest file of a modpack (a .mrpack or a CurseForge .zip) into `dir` and returns its path.
/// The caller imports it with the usual modpack import.
pub fn download_pack(
    http: &Client,
    source: ModSource,
    cf_key: &str,
    id: &str,
    dir: &Path,
) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let (name, url, sha1) = match source {
        ModSource::Modrinth => modrinth_latest_file(http, id, None)?,
        ModSource::CurseForge => {
            let params = vec![("pageSize", "20".to_string())];
            let (name, url) = cf_latest_file(http, cf_key, id, &params)?;
            (name, url, None)
        }
    };
    let dest = dir.join(safe_file_name(&name)?);
    let _ = fs::remove_file(&dest);
    download(http, &Job { url, dest: dest.clone(), sha1, size: None })?;
    Ok(dest)
}

/// A file name without any folders: names from the internet must never leave the target folder.
pub fn safe_file_name(name: &str) -> Result<String> {
    Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Unsafe file name: {name}"))
}

/// The newest version of a Modrinth project (optionally for one game version): (file name, link, sha1).
fn modrinth_latest_file(
    http: &Client,
    id: &str,
    mc: Option<&str>,
) -> Result<(String, String, Option<String>)> {
    let mut q: Vec<(&str, String)> = Vec::new();
    if let Some(mc) = mc {
        q.push(("game_versions", format!("[\"{mc}\"]")));
    }
    let vs: Value = http
        .get(format!("https://api.modrinth.com/v2/project/{id}/version"))
        .query(&q)
        .send()?
        .error_for_status()?
        .json()?;
    let ver = vs
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow!("No suitable version was found"))?;
    pick_modrinth_file(ver)
}

/// The main file of a Modrinth version: (file name, link, sha1).
pub fn pick_modrinth_file(ver: &Value) -> Result<(String, String, Option<String>)> {
    let files = ver["files"].as_array().context("The version has no files")?;
    let f = files
        .iter()
        .find(|f| f["primary"].as_bool().unwrap_or(false))
        .or(files.first())
        .context("The version has no files")?;
    let name = f["filename"].as_str().context("No file name")?.to_string();
    let url = f["url"].as_str().context("No file link")?.to_string();
    Ok((name, url, f["hashes"]["sha1"].as_str().map(String::from)))
}

/// The newest release file of a CurseForge project: (file name, link).
fn cf_latest_file(
    http: &Client,
    key: &str,
    id: &str,
    params: &[(&str, String)],
) -> Result<(String, String)> {
    let v = cf_get(http, key, &format!("{CF}/mods/{id}/files"), params)?;
    let mut files: Vec<&Value> = v["data"].as_array().context("No file list")?.iter().collect();
    files.sort_by(|a, b| {
        b["fileDate"]
            .as_str()
            .unwrap_or("")
            .cmp(a["fileDate"].as_str().unwrap_or(""))
    });
    // Prefer releases (releaseType = 1).
    let f = files
        .iter()
        .find(|f| f["releaseType"].as_u64() == Some(1))
        .or(files.first())
        .ok_or_else(|| anyhow!("No suitable file was found"))?;
    let name = f["fileName"].as_str().context("No file name")?.to_string();
    let url = match f["downloadUrl"].as_str() {
        Some(u) if !u.is_empty() => u.to_string(),
        _ => {
            // The author disabled link delivery via the API — we use the direct CDN address.
            let fid = f["id"].as_u64().context("No file id")?;
            format!("https://edge.forgecdn.net/files/{}/{}/{}", fid / 1000, fid % 1000, name)
        }
    };
    Ok((name, url))
}

// ---------- Modrinth ----------

fn quoted_list(items: &[String]) -> String {
    format!(
        "[{}]",
        items
            .iter()
            .map(|s| format!("\"{s}\""))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn modrinth_search(
    http: &Client,
    query: &str,
    mc: &str,
    loader: Loader,
    kind: Kind,
) -> Result<Vec<ModHit>> {
    let mut facets = vec![format!(r#"["project_type:{}"]"#, kind.modrinth_type())];
    // an empty version means "any" (the shared mods are searched without a version)
    if kind != Kind::Modpack && !mc.is_empty() {
        facets.push(format!(r#"["versions:{mc}"]"#));
    }
    if kind == Kind::Mod {
        let cats: Vec<String> = loader
            .modrinth_names()
            .iter()
            .map(|n| format!("categories:{n}"))
            .collect();
        if !cats.is_empty() {
            facets.push(quoted_list(&cats));
        }
    }
    let facets = format!("[{}]", facets.join(","));
    let v: Value = http
        .get("https://api.modrinth.com/v2/search")
        .query(&[("query", query), ("facets", facets.as_str()), ("limit", "25")])
        .send()?
        .error_for_status()?
        .json()?;
    Ok(v["hits"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|h| ModHit {
                    source: ModSource::Modrinth,
                    id: h["project_id"].as_str().unwrap_or("").to_string(),
                    title: h["title"].as_str().unwrap_or("?").to_string(),
                    author: h["author"].as_str().unwrap_or("").to_string(),
                    description: h["description"].as_str().unwrap_or("").to_string(),
                    downloads: h["downloads"].as_u64().unwrap_or(0),
                    icon_url: h["icon_url"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                })
                .collect()
        })
        .unwrap_or_default())
}

fn modrinth_install(
    http: &Client,
    id: &str,
    mc: &str,
    loader: Loader,
    dir: &Path,
    done: &mut HashSet<String>,
    log: &mut Vec<String>,
) -> Result<()> {
    if !done.insert(id.to_string()) {
        return Ok(());
    }
    let names: Vec<String> = loader.modrinth_names().iter().map(|s| s.to_string()).collect();
    let vs: Value = http
        .get(format!("https://api.modrinth.com/v2/project/{id}/version"))
        .query(&[
            ("game_versions", format!("[\"{mc}\"]")),
            ("loaders", quoted_list(&names)),
        ])
        .send()?
        .error_for_status()?
        .json()?;
    let ver = vs
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| anyhow!("No mod version for {mc} / {}", loader.label()))?;
    let files = ver["files"].as_array().context("The version has no files")?;
    let f = files
        .iter()
        .find(|f| f["primary"].as_bool().unwrap_or(false))
        .or(files.first())
        .context("The version has no files")?;
    let name = f["filename"].as_str().context("No file name")?;
    download(
        http,
        &Job {
            url: f["url"].as_str().context("No file link")?.to_string(),
            dest: dir.join(name),
            sha1: f["hashes"]["sha1"].as_str().map(String::from),
            size: None,
        },
    )?;
    log.push(name.to_string());

    // Required dependencies.
    for d in ver["dependencies"].as_array().into_iter().flatten() {
        if d["dependency_type"].as_str() == Some("required") {
            if let Some(pid) = d["project_id"].as_str() {
                let _ = modrinth_install(http, pid, mc, loader, dir, done, log);
            }
        }
    }
    Ok(())
}

// ---------- CurseForge ----------

const CF: &str = "https://api.curseforge.com/v1";

fn cf_get(http: &Client, key: &str, url: &str, params: &[(&str, String)]) -> Result<Value> {
    if key.is_empty() {
        bail!("A CurseForge API key is required. Get one at console.curseforge.com and paste it into Settings, or switch to Modrinth.");
    }
    Ok(http
        .get(url)
        .header("x-api-key", key)
        .query(params)
        .send()?
        .error_for_status()?
        .json::<Value>()?)
}

fn cf_search(
    http: &Client,
    key: &str,
    q: &str,
    mc: &str,
    loader: Loader,
    kind: Kind,
) -> Result<Vec<ModHit>> {
    let mut params: Vec<(&str, String)> = vec![
        ("gameId", "432".to_string()),
        ("classId", kind.cf_class().to_string()),
        ("searchFilter", q.to_string()),
        ("pageSize", "25".to_string()),
        ("sortField", "2".to_string()),
        ("sortOrder", "desc".to_string()),
    ];
    if kind != Kind::Modpack && !mc.is_empty() {
        params.push(("gameVersion", mc.to_string()));
    }
    if kind == Kind::Mod {
        if let Some(t) = loader.curseforge() {
            params.push(("modLoaderType", t.to_string()));
        }
    }
    let v = cf_get(http, key, &format!("{CF}/mods/search"), &params)?;
    Ok(v["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|h| ModHit {
                    source: ModSource::CurseForge,
                    id: h["id"].as_u64().map(|n| n.to_string()).unwrap_or_default(),
                    title: h["name"].as_str().unwrap_or("?").to_string(),
                    author: h["authors"][0]["name"].as_str().unwrap_or("").to_string(),
                    description: h["summary"].as_str().unwrap_or("").to_string(),
                    downloads: h["downloadCount"].as_f64().unwrap_or(0.0) as u64,
                    icon_url: h["logo"]["thumbnailUrl"]
                        .as_str()
                        .or_else(|| h["logo"]["url"].as_str())
                        .filter(|s| !s.is_empty())
                        .map(str::to_string),
                })
                .collect()
        })
        .unwrap_or_default())
}

#[allow(clippy::too_many_arguments)]
fn cf_install(
    http: &Client,
    key: &str,
    id: &str,
    mc: &str,
    loader: Loader,
    dir: &Path,
    done: &mut HashSet<String>,
    log: &mut Vec<String>,
) -> Result<()> {
    if !done.insert(id.to_string()) {
        return Ok(());
    }
    let mut params: Vec<(&str, String)> = vec![
        ("gameVersion", mc.to_string()),
        ("pageSize", "20".to_string()),
    ];
    if let Some(t) = loader.curseforge() {
        params.push(("modLoaderType", t.to_string()));
    }
    let v = cf_get(http, key, &format!("{CF}/mods/{id}/files"), &params)?;
    let mut files: Vec<&Value> = v["data"].as_array().context("No file list")?.iter().collect();
    files.sort_by(|a, b| {
        b["fileDate"]
            .as_str()
            .unwrap_or("")
            .cmp(a["fileDate"].as_str().unwrap_or(""))
    });
    // Prefer releases (releaseType = 1).
    let f = files
        .iter()
        .find(|f| f["releaseType"].as_u64() == Some(1))
        .or(files.first())
        .ok_or_else(|| anyhow!("No mod files for {mc} / {}", loader.label()))?;
    let name = f["fileName"].as_str().context("No file name")?;
    let url = match f["downloadUrl"].as_str() {
        Some(u) if !u.is_empty() => u.to_string(),
        _ => {
            // The author disabled link delivery via the API — we use the direct CDN address.
            let fid = f["id"].as_u64().context("No file id")?;
            format!("https://edge.forgecdn.net/files/{}/{}/{}", fid / 1000, fid % 1000, name)
        }
    };
    download(
        http,
        &Job {
            url,
            dest: dir.join(name),
            sha1: None,
            size: None,
        },
    )?;
    log.push(name.to_string());

    for d in f["dependencies"].as_array().into_iter().flatten() {
        // relationType 3 = required dependency
        if d["relationType"].as_u64() == Some(3) {
            if let Some(mid) = d["modId"].as_u64() {
                let _ = cf_install(http, key, &mid.to_string(), mc, loader, dir, done, log);
            }
        }
    }
    Ok(())
}

// ---------- Installed mods ----------

#[derive(Clone)]
pub struct InstalledMod {
    pub file: String,
    pub enabled: bool,
}

/// Files of the given kind in a folder (`exts` like `[".jar"]`); a name with `.disabled` after the extension is a disabled one.
pub fn list_installed(dir: &Path, exts: &[&str]) -> Vec<InstalledMod> {
    let mut v: Vec<InstalledMod> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    if exts.iter().any(|x| name.ends_with(x)) {
                        Some(InstalledMod { file: name, enabled: true })
                    } else if exts.iter().any(|x| name.ends_with(&format!("{x}.disabled"))) {
                        Some(InstalledMod { file: name, enabled: false })
                    } else {
                        None
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|m| m.file.to_lowercase());
    v
}

pub fn toggle(dir: &Path, m: &InstalledMod) {
    let from = dir.join(&m.file);
    let to = if m.enabled {
        dir.join(format!("{}.disabled", m.file))
    } else {
        dir.join(m.file.trim_end_matches(".disabled"))
    };
    let _ = fs::rename(from, to);
}

pub fn remove(dir: &Path, m: &InstalledMod) {
    let _ = fs::remove_file(dir.join(&m.file));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_list_format() {
        assert_eq!(quoted_list(&["a".to_string(), "b".to_string()]), "[\"a\",\"b\"]");
    }

    #[test]
    fn file_names_cannot_leave_the_folder() {
        assert_eq!(safe_file_name("mod-1.0.jar").unwrap(), "mod-1.0.jar");
        assert_eq!(safe_file_name("../../evil.jar").unwrap(), "evil.jar");
        assert_eq!(safe_file_name("a/b/c.zip").unwrap(), "c.zip");
        assert!(safe_file_name("..").is_err());
        assert!(safe_file_name("").is_err());
    }

    #[test]
    fn kinds_have_folders_and_extensions() {
        assert_eq!(Kind::Mod.folder(), "mods");
        assert_eq!(Kind::ResourcePack.folder(), "resourcepacks");
        assert_eq!(Kind::Shader.folder(), "shaderpacks");
        assert_eq!(Kind::ResourcePack.exts(), &[".zip"]);
        assert!(Kind::Modpack.exts().is_empty());
    }

    #[test]
    fn resource_packs_are_listed_and_disabled_ones_marked() {
        let dir = std::env::temp_dir().join(format!("ferrum-test-rp-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.zip"), b"x").unwrap();
        fs::write(dir.join("b.zip.disabled"), b"x").unwrap();
        fs::write(dir.join("c.jar"), b"x").unwrap();
        let list = list_installed(&dir, Kind::ResourcePack.exts());
        assert_eq!(list.len(), 2);
        assert!(list[0].enabled && list[0].file == "a.zip");
        assert!(!list[1].enabled);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_main_modrinth_file_is_chosen() {
        let v = serde_json::json!({"files": [
            {"filename": "other.jar", "url": "u1", "primary": false, "hashes": {"sha1": "a"}},
            {"filename": "main.jar", "url": "u2", "primary": true, "hashes": {"sha1": "b"}}
        ]});
        let (name, url, sha1) = pick_modrinth_file(&v).unwrap();
        assert_eq!((name.as_str(), url.as_str(), sha1.as_deref()), ("main.jar", "u2", Some("b")));
        assert!(pick_modrinth_file(&serde_json::json!({"files": []})).is_err());
    }

    #[test]
    fn curseforge_key_prefers_settings() {
        assert_eq!(curseforge_key("  my-key "), "my-key");
    }

    #[test]
    fn installed_mods_list_and_toggle() {
        let dir = std::env::temp_dir().join(format!("ferrum-test-mods-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.jar"), b"x").unwrap();
        fs::write(dir.join("b.jar.disabled"), b"x").unwrap();
        fs::write(dir.join("c.txt"), b"x").unwrap();
        let list = list_installed(&dir, &[".jar"]);
        assert_eq!(list.len(), 2);
        assert!(list[0].enabled && list[0].file == "a.jar");
        assert!(!list[1].enabled && list[1].file == "b.jar.disabled");
        toggle(&dir, &list[0]);
        toggle(&dir, &list[1]);
        assert!(dir.join("a.jar.disabled").exists());
        assert!(dir.join("b.jar").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
