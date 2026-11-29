//! Checking GitHub for a newer launcher version. It is only a notice with a link: nothing is
//! downloaded or installed automatically.

use crate::config::VERSION;
use anyhow::{Context, Result};
use reqwest::blocking::Client;
use serde_json::Value;

const API: &str = "https://api.github.com/repos/ArturOriginos/ferrum-launcher/releases/latest";
const RELEASES_PAGE: &str = "https://github.com/ArturOriginos/ferrum-launcher/releases";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub url: String,
}

/// The newest published (not draft, not pre-release) release.
pub fn latest(http: &Client) -> Result<Release> {
    let v: Value = http
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .context("Could not reach GitHub")?
        .error_for_status()
        .context("GitHub has no published release yet")?
        .json()?;
    parse_release(&v).context("GitHub returned an unexpected answer")
}

fn parse_release(v: &Value) -> Option<Release> {
    let tag = v["tag_name"].as_str()?.to_string();
    let name = v["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(&tag)
        .to_string();
    // only a GitHub page may be opened from here
    let url = v["html_url"]
        .as_str()
        .filter(|u| u.starts_with("https://github.com/"))
        .unwrap_or(RELEASES_PAGE)
        .to_string();
    Some(Release { tag, name, url })
}

/// `v1.2.3`, `1.2` and `0.16.0-beta` give numbers; anything else (a tag like `test`) gives None.
pub fn parse_version(s: &str) -> Option<[u64; 3]> {
    let t = s.trim();
    let t = t.strip_prefix('v').or_else(|| t.strip_prefix('V')).unwrap_or(t);
    let mut out = [0u64; 3];
    let mut n = 0;
    for part in t.split('.') {
        if n == 3 {
            break;
        }
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            break;
        }
        out[n] = digits.parse().ok()?;
        n += 1;
        if digits.len() != part.len() {
            break; // "0-beta": the numbers end here
        }
    }
    if n >= 2 {
        Some(out)
    } else {
        None
    }
}

/// True when `tag` is a version number higher than the running launcher.
pub fn is_newer(tag: &str) -> bool {
    is_newer_than(tag, VERSION)
}

fn is_newer_than(tag: &str, current: &str) -> bool {
    match (parse_version(tag), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions_are_parsed() {
        assert_eq!(parse_version("v0.16.0"), Some([0, 16, 0]));
        assert_eq!(parse_version("1.2"), Some([1, 2, 0]));
        assert_eq!(parse_version("V2.0.1"), Some([2, 0, 1]));
        assert_eq!(parse_version("0.16.0-beta"), Some([0, 16, 0]));
        assert_eq!(parse_version("test"), None);
        assert_eq!(parse_version("test1"), None);
        assert_eq!(parse_version("2026-11-26"), None);
        assert_eq!(parse_version("7"), None);
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn newer_means_a_higher_number() {
        assert!(is_newer_than("v0.17.0", "0.16.0"));
        assert!(is_newer_than("v1.0.0", "0.16.0"));
        assert!(is_newer_than("0.16.1", "0.16.0"));
        assert!(is_newer_than("v0.100.0", "0.16.0"));
        assert!(!is_newer_than("v0.16.0", "0.16.0"));
        assert!(!is_newer_than("v0.15.9", "0.16.0"));
        assert!(!is_newer_than("beta", "0.16.0"));
    }

    #[test]
    fn a_release_is_read_and_only_github_pages_are_kept() {
        let v = json!({"tag_name": "v0.17.0", "name": "", "html_url": "https://github.com/ArturOriginos/ferrum-launcher/releases/tag/v0.17.0"});
        let r = parse_release(&v).unwrap();
        assert_eq!(r.tag, "v0.17.0");
        assert_eq!(r.name, "v0.17.0");
        assert!(r.url.starts_with("https://github.com/"));
        let v = json!({"tag_name": "v1", "html_url": "https://evil.example/x"});
        assert_eq!(parse_release(&v).unwrap().url, RELEASES_PAGE);
        assert!(parse_release(&json!({})).is_none());
    }
}
