//! Icons of mods: in the search results (downloaded in the background and shown when they arrive)
//! and in the list of installed files (taken from inside the file, nothing is downloaded).
//!
//! Only the image hosts of Modrinth and CurseForge are contacted, every icon is limited in size
//! and shrunk to 64×64 pixels. A mod whose icon cannot be loaded simply keeps a letter placeholder.

use crate::{jarinfo, net};
use eframe::egui;
use rayon::prelude::*;
use reqwest::blocking::Client;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Modrinth icons are at most 256 KiB and CurseForge thumbnails are smaller still.
const MAX_BYTES: usize = 1024 * 1024;
const SIZE: u32 = 64;

/// Icons are loaded only from the image servers of Modrinth and CurseForge, over https.
pub fn allowed_url(u: &str) -> bool {
    let Some(rest) = u.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split(|c| c == '/' || c == '?' || c == '#')
        .next()
        .unwrap_or("");
    if host.is_empty() || host.contains('@') || host.contains(':') {
        return false;
    }
    host == "cdn.modrinth.com"
        || host == "forgecdn.net"
        || host.ends_with(".forgecdn.net")
        || host == "curseforge.com"
        || host.ends_with(".curseforge.com")
}

/// Where the background threads leave finished icons; the interface picks them up on its next frame.
#[derive(Clone, Default)]
pub struct IconInbox(Arc<Mutex<Vec<(String, egui::ColorImage)>>>);

impl IconInbox {
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&self, url: String, img: egui::ColorImage) {
        if let Ok(mut g) = self.0.lock() {
            g.push((url, img));
        }
    }

    pub fn drain(&self) -> Vec<(String, egui::ColorImage)> {
        match self.0.lock() {
            Ok(mut g) => std::mem::take(&mut *g),
            Err(_) => Vec::new(),
        }
    }
}

/// Starts downloading the icons on a background thread (several at a time).
pub fn fetch(http: Client, urls: Vec<String>, inbox: IconInbox, ctx: egui::Context) {
    if urls.is_empty() {
        return;
    }
    net::spawn_guarded(
        |_| {},
        move || {
            urls.par_iter().for_each(|u| {
                if let Some(img) = download(&http, u) {
                    inbox.push(u.clone(), img);
                    ctx.request_repaint();
                }
            });
        },
    );
}

/// The key under which the icon of an installed file is kept (the keys of web icons are links).
pub fn file_key(p: &Path) -> String {
    format!("file:{}", p.display())
}

/// Loads the icons of installed files (mods, resource packs) in the background. The picture is taken
/// from inside the file: the icon that the mod declares or `pack.png` of a resource pack.
pub fn fetch_files(paths: Vec<PathBuf>, inbox: IconInbox, ctx: egui::Context) {
    if paths.is_empty() {
        return;
    }
    net::spawn_guarded(
        |_| {},
        move || {
            paths.par_iter().for_each(|p| {
                if let Some(img) = load_from_file(p) {
                    inbox.push(file_key(p), img);
                    ctx.request_repaint();
                }
            });
        },
    );
}

/// The icon inside a mod file or a resource pack, shrunk to 64×64 pixels.
pub fn load_from_file(path: &Path) -> Option<egui::ColorImage> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let meta = jarinfo::read_meta(&mut z);
    let candidates: Vec<String> = meta
        .icon
        .into_iter()
        .chain(std::iter::once("pack.png".to_string()))
        .collect();
    for c in candidates {
        let name = c.trim_start_matches('/').to_string();
        let Ok(f) = z.by_name(&name) else {
            continue;
        };
        let mut bytes = Vec::new();
        if f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).is_err() || bytes.len() > MAX_BYTES {
            continue;
        }
        if let Some(img) = decode(&bytes) {
            return Some(img);
        }
    }
    None
}

fn download(http: &Client, url: &str) -> Option<egui::ColorImage> {
    if !allowed_url(url) {
        return None;
    }
    let resp = http.get(url).send().ok()?.error_for_status().ok()?;
    // a redirect must not lead away from the allowed hosts
    if !allowed_url(resp.url().as_str()) {
        return None;
    }
    if resp.content_length().map_or(false, |n| n > MAX_BYTES as u64) {
        return None;
    }
    let mut bytes = Vec::new();
    resp.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > MAX_BYTES {
        return None;
    }
    decode(&bytes)
}

/// Decodes PNG / JPEG / WebP and shrinks it to a square of 64×64 pixels.
fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let small = shrink_premultiplied(&img, SIZE);
    let (w, h) = small.dimensions();
    Some(egui::ColorImage::from_rgba_premultiplied(
        [w as usize, h as usize],
        small.as_raw(),
    ))
}

/// Resizes to a square in premultiplied colours. A transparent pixel of a file is usually black;
/// averaging it with the colour of its neighbour gave a dark line along the edge of the icon.
/// Small pictures (pixel art) are enlarged without blurring.
fn shrink_premultiplied(img: &image::DynamicImage, side: u32) -> image::RgbaImage {
    let mut rgba = img.to_rgba8();
    premultiply(&mut rgba);
    let src = image::DynamicImage::ImageRgba8(rgba);
    let filter = if src.width() < side || src.height() < side {
        image::imageops::FilterType::Nearest
    } else {
        image::imageops::FilterType::Triangle
    };
    src.resize_to_fill(side, side, filter).to_rgba8()
}

/// Multiplies the colour of every pixel by its opacity ("premultiplied alpha"): the form in which
/// pictures can be resized without a dark fringe around transparent parts.
pub fn premultiply(img: &mut image::RgbaImage) {
    for p in img.pixels_mut() {
        let a = p.0[3] as u32;
        for c in 0..3 {
            p.0[c] = ((p.0[c] as u32 * a + 127) / 255) as u8;
        }
    }
}

/// The reverse of `premultiply`; colours that grew above the opacity after resizing are cut to 255.
pub fn unpremultiply(img: &mut image::RgbaImage) {
    for p in img.pixels_mut() {
        let a = p.0[3] as u32;
        if a == 0 {
            p.0 = [0, 0, 0, 0];
        } else if a < 255 {
            for c in 0..3 {
                p.0[c] = ((p.0[c] as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// Screenshots are big: at most this many bytes of a file are read.
const MAX_SHOT_BYTES: u64 = 40 * 1024 * 1024;

/// The key under which a screenshot of the given size (the longer side) is kept.
pub fn shot_key(p: &Path, max: u32) -> String {
    format!("shot{max}:{}", p.display())
}

/// Decodes a picture and shrinks it (never enlarges it) so that it fits into `max`×`max` pixels.
pub fn decode_fit(bytes: &[u8], max: u32) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 || max == 0 {
        return None;
    }
    let scale = (max as f32 / w.max(h) as f32).min(1.0);
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let small = if (nw, nh) == (w, h) {
        img.to_rgba8()
    } else {
        img.resize_exact(nw, nh, image::imageops::FilterType::Triangle)
            .to_rgba8()
    };
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [nw as usize, nh as usize],
        small.as_raw(),
    ))
}

/// Loads screenshots (for example 320 pixels for the grid, 1600 for the big view) in the background.
pub fn fetch_shots(paths: Vec<PathBuf>, max: u32, inbox: IconInbox, ctx: egui::Context) {
    if paths.is_empty() {
        return;
    }
    net::spawn_guarded(
        |_| {},
        move || {
            paths.par_iter().for_each(|p| {
                let Ok(f) = std::fs::File::open(p) else {
                    return;
                };
                let mut bytes = Vec::new();
                if f.take(MAX_SHOT_BYTES + 1).read_to_end(&mut bytes).is_err()
                    || bytes.len() as u64 > MAX_SHOT_BYTES
                {
                    return;
                }
                if let Some(img) = decode_fit(&bytes, max) {
                    inbox.push(shot_key(p, max), img);
                    ctx.request_repaint();
                }
            });
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_trusted_https_hosts_are_allowed() {
        assert!(allowed_url("https://cdn.modrinth.com/data/AANobbMI/icon.png"));
        assert!(allowed_url("https://media.forgecdn.net/avatars/thumbnails/1/2/64/64/x.png"));
        assert!(allowed_url("https://edge.forgecdn.net/modules/x.png"));
        assert!(!allowed_url("http://cdn.modrinth.com/x.png"));
        assert!(!allowed_url("https://evil.com/cdn.modrinth.com/x.png"));
        assert!(!allowed_url("https://cdn.modrinth.com.evil.com/x.png"));
        assert!(!allowed_url("https://cdn.modrinth.com@evil.com/x.png"));
        assert!(!allowed_url("https://forgecdn.net.evil.com/x.png"));
        assert!(!allowed_url("https://cdn.modrinth.com:8443/x.png"));
        assert!(!allowed_url("file:///etc/passwd"));
        assert!(!allowed_url(""));
    }

    #[test]
    fn a_wide_png_becomes_a_64_pixel_square() {
        let src = image::DynamicImage::ImageRgba8(image::RgbaImage::new(128, 64));
        let mut cur = std::io::Cursor::new(Vec::new());
        src.write_to(&mut cur, image::ImageFormat::Png).unwrap();
        let img = decode(&cur.into_inner()).expect("decodes");
        assert_eq!(img.size, [64, 64]);
    }

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let src = image::DynamicImage::ImageRgba8(image::RgbaImage::new(w, h));
        let mut cur = std::io::Cursor::new(Vec::new());
        src.write_to(&mut cur, image::ImageFormat::Png).unwrap();
        cur.into_inner()
    }

    fn write_zip(path: &Path, files: &[(&str, Vec<u8>)]) {
        use std::io::Write;
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for (name, data) in files {
            w.start_file(*name, o.clone()).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn the_icon_of_a_mod_file_is_read_from_inside_it() {
        let dir = std::env::temp_dir().join(format!("ferrum-test-modicon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let with_icon = dir.join("demo.jar");
        write_zip(
            &with_icon,
            &[
                ("fabric.mod.json", br#"{"id":"demo","icon":"assets/demo/icon.png"}"#.to_vec()),
                ("assets/demo/icon.png", png_bytes(128, 64)),
            ],
        );
        assert_eq!(load_from_file(&with_icon).expect("icon").size, [64, 64]);

        // a resource pack has pack.png
        let pack = dir.join("pack.zip");
        write_zip(&pack, &[("pack.png", png_bytes(32, 32)), ("pack.mcmeta", b"{}".to_vec())]);
        assert_eq!(load_from_file(&pack).expect("pack icon").size, [64, 64]);

        // a mod without a picture, a damaged picture and a file that is not an archive
        let plain = dir.join("plain.jar");
        write_zip(&plain, &[("fabric.mod.json", br#"{"id":"plain"}"#.to_vec())]);
        assert!(load_from_file(&plain).is_none());
        let broken = dir.join("broken.jar");
        write_zip(
            &broken,
            &[
                ("fabric.mod.json", br#"{"id":"b","icon":"i.png"}"#.to_vec()),
                ("i.png", b"not a picture".to_vec()),
            ],
        );
        assert!(load_from_file(&broken).is_none());
        let junk = dir.join("junk.jar");
        std::fs::write(&junk, b"this is not a zip").unwrap();
        assert!(load_from_file(&junk).is_none());
        assert!(load_from_file(&dir.join("missing.jar")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_keys_differ_from_links() {
        let k = file_key(Path::new("/m/a.jar"));
        assert!(k.starts_with("file:"));
        assert!(!allowed_url(&k));
    }

    #[test]
    fn a_transparent_edge_gets_no_dark_line() {
        // a red square in the middle of a transparent (black) picture
        let mut src = image::RgbaImage::new(128, 128);
        for y in 32..96 {
            for x in 32..96 {
                src.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        let mut cur = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(src)
            .write_to(&mut cur, image::ImageFormat::Png)
            .unwrap();
        let img = decode(&cur.into_inner()).expect("decodes");
        let mut seen = 0;
        for p in &img.pixels {
            if p.a() > 0 {
                seen += 1;
                // premultiplied red: the red part is as strong as the opacity (no black mixed in)
                assert!(p.r() as i32 + 2 >= p.a() as i32, "dark edge: r={} a={}", p.r(), p.a());
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn premultiplying_can_be_undone() {
        let mut img = image::RgbaImage::new(3, 1);
        img.put_pixel(0, 0, image::Rgba([200, 100, 50, 255]));
        img.put_pixel(1, 0, image::Rgba([200, 100, 50, 128]));
        img.put_pixel(2, 0, image::Rgba([9, 9, 9, 0]));
        premultiply(&mut img);
        assert_eq!(img.get_pixel(0, 0).0, [200, 100, 50, 255]);
        assert_eq!(img.get_pixel(1, 0).0, [100, 50, 25, 128]);
        assert_eq!(img.get_pixel(2, 0).0, [0, 0, 0, 0]);
        unpremultiply(&mut img);
        let p = img.get_pixel(1, 0).0;
        assert!((p[0] as i32 - 200).abs() <= 2 && (p[1] as i32 - 100).abs() <= 2 && p[3] == 128, "{p:?}");
        assert_eq!(img.get_pixel(0, 0).0, [200, 100, 50, 255]);
    }

    #[test]
    fn small_pixel_art_is_enlarged_sharply() {
        let mut src = image::RgbaImage::new(16, 16);
        for y in 0..16 {
            for x in 0..16 {
                let c = if x < 8 { [255, 0, 0, 255] } else { [0, 0, 255, 255] };
                src.put_pixel(x, y, image::Rgba(c));
            }
        }
        let mut cur = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(src)
            .write_to(&mut cur, image::ImageFormat::Png)
            .unwrap();
        let img = decode(&cur.into_inner()).expect("decodes");
        // only two colours: nothing is blurred between the halves
        let mut colours: Vec<[u8; 4]> = img.pixels.iter().map(|p| p.to_array()).collect();
        colours.sort();
        colours.dedup();
        assert_eq!(colours.len(), 2);
    }

    #[test]
    fn a_screenshot_is_shrunk_but_never_enlarged() {
        let big = image::DynamicImage::ImageRgba8(image::RgbaImage::new(1920, 1080));
        let mut cur = std::io::Cursor::new(Vec::new());
        big.write_to(&mut cur, image::ImageFormat::Png).unwrap();
        let bytes = cur.into_inner();
        let thumb = decode_fit(&bytes, 320).expect("decodes");
        assert_eq!(thumb.size, [320, 180]);
        let same = decode_fit(&bytes, 4000).expect("decodes");
        assert_eq!(same.size, [1920, 1080]);
        assert!(decode_fit(b"junk", 320).is_none());
        assert_ne!(shot_key(Path::new("/s/a.png"), 320), shot_key(Path::new("/s/a.png"), 1600));
    }

    #[test]
    fn garbage_is_not_an_image() {
        assert!(decode(b"definitely not a picture").is_none());
    }

    #[test]
    fn inbox_hands_over_everything_once() {
        let inbox = IconInbox::new();
        inbox.push(
            "a".into(),
            egui::ColorImage::from_rgba_unmultiplied([1, 1], &[255, 255, 255, 255]),
        );
        assert_eq!(inbox.drain().len(), 1);
        assert!(inbox.drain().is_empty());
    }
}
