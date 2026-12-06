//! Preset avatars for accounts: small 8×8 pixel-art heads drawn by the launcher itself.
//!
//! They are simplified original pixel art, not files taken from the game.
//! Every picture is described by 8 rows of 8 characters; each character is a key in the palette.
//! The preview sheet `assets/avatars-preview.png` is rendered from exactly these tables.

use crate::anim::{self, Anim, Fit};
use crate::config::data_dir;
use crate::icons;
use anyhow::{anyhow, bail, Result};
use eframe::egui;
use image::{imageops::FilterType, DynamicImage, GenericImageView, ImageFormat};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// The value of `Account::avatar` that means "the picture that the person chose" (a file in `avatars/`).
/// No preset may use this id.
pub const CUSTOM_ID: &str = "custom";
const CUSTOM_MAX_BYTES: u64 = 5 * 1024 * 1024;
const CUSTOM_MIN: u32 = 32;
const CUSTOM_MAX: u32 = 4096;
/// The size of the saved picture.
const CUSTOM_SIDE: u32 = 128;

/// The frames of an animated avatar take at most this much memory.
const CUSTOM_GIF_BUDGET: usize = 8 * 1024 * 1024;

pub const CUSTOM_RULES: &str = "PNG, JPG, WebP or GIF (animated)  •  up to 5 MB  •  from 32×32 px. A picture that is not square is cropped to a square in the middle. It is shown in the launcher only.";

fn avatars_dir() -> PathBuf {
    data_dir().join("avatars")
}

/// The file of an account's picture. The id is used in a file name, so only what an account id
/// consists of (hex digits and dashes) is accepted.
fn file_in(dir: &Path, uuid: &str) -> Result<PathBuf> {
    if uuid.is_empty() || !uuid.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        bail!("Invalid account id");
    }
    Ok(dir.join(format!("{uuid}.png")))
}

/// The file of an animated avatar.
fn gif_in(dir: &Path, uuid: &str) -> Result<PathBuf> {
    Ok(file_in(dir, uuid)?.with_extension("gif"))
}

/// Takes a GIF as the avatar: the file is kept as it is, it is shrunk when it is shown.
fn set_custom_gif_in(dir: &Path, uuid: &str, src: &Path) -> Result<()> {
    let target = gif_in(dir, uuid)?;
    let meta = fs::metadata(src).map_err(|_| anyhow!("File not found: {}", src.display()))?;
    if meta.len() > CUSTOM_MAX_BYTES {
        bail!(
            "File is too large: {:.1} MB, maximum {} MB",
            meta.len() as f64 / 1_048_576.0,
            CUSTOM_MAX_BYTES / 1_048_576
        );
    }
    let bytes = fs::read(src).map_err(|e| anyhow!("Could not read the image: {e}"))?;
    let (w, h) = anim::check_gif(&bytes)?;
    if w < CUSTOM_MIN || h < CUSTOM_MIN {
        bail!("The picture is too small: {w}×{h}. Minimum is {CUSTOM_MIN}×{CUSTOM_MIN}");
    }
    if w > CUSTOM_MAX || h > CUSTOM_MAX {
        bail!("The picture is too large: {w}×{h}. Maximum is {CUSTOM_MAX}×{CUSTOM_MAX}");
    }
    fs::create_dir_all(dir)?;
    fs::write(&target, &bytes).map_err(|e| anyhow!("Could not save the picture: {e}"))?;
    let _ = fs::remove_file(file_in(dir, uuid)?);
    Ok(())
}

/// Takes a picture from a file, crops it to a square and saves it as 128×128 PNG
/// (a GIF stays a GIF, see `set_custom_gif_in`).
fn set_custom_in(dir: &Path, uuid: &str, src: &Path) -> Result<()> {
    let target = file_in(dir, uuid)?;
    if anim::is_gif_file(src) {
        return set_custom_gif_in(dir, uuid, src);
    }
    let img = crate::custom::open(src, CUSTOM_MAX_BYTES)?;
    let (w, h) = img.dimensions();
    if w < CUSTOM_MIN || h < CUSTOM_MIN {
        bail!("The picture is too small: {w}×{h}. Minimum is {CUSTOM_MIN}×{CUSTOM_MIN}");
    }
    if w > CUSTOM_MAX || h > CUSTOM_MAX {
        bail!("The picture is too large: {w}×{h}. Maximum is {CUSTOM_MAX}×{CUSTOM_MAX}");
    }
    // resized in premultiplied colours, so transparent parts leave no dark edge
    let mut rgba = img.to_rgba8();
    icons::premultiply(&mut rgba);
    let mut out = DynamicImage::ImageRgba8(rgba)
        .resize_to_fill(CUSTOM_SIDE, CUSTOM_SIDE, FilterType::Triangle)
        .to_rgba8();
    icons::unpremultiply(&mut out);
    fs::create_dir_all(dir)?;
    DynamicImage::ImageRgba8(out)
        .save_with_format(&target, ImageFormat::Png)
        .map_err(|e| anyhow!("Could not save the picture: {e}"))?;
    let _ = fs::remove_file(gif_in(dir, uuid)?);
    Ok(())
}

/// The picture of an account: an animation (one frame for a still picture).
fn load_custom_in(dir: &Path, uuid: &str) -> Option<Anim> {
    if let Ok(g) = gif_in(dir, uuid) {
        if let Ok(bytes) = fs::read(&g) {
            return anim::decode_gif(&bytes, Fit::Square(CUSTOM_SIDE), CUSTOM_GIF_BUDGET).ok();
        }
    }
    let bytes = fs::read(file_in(dir, uuid).ok()?).ok()?;
    let mut img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || w > 1024 || h > 1024 {
        return None;
    }
    icons::premultiply(&mut img);
    Some(Anim::still(egui::ColorImage::from_rgba_premultiplied(
        [w as usize, h as usize],
        img.as_raw(),
    )))
}

fn remove_custom_in(dir: &Path, uuid: &str) {
    if let Ok(p) = file_in(dir, uuid) {
        let _ = fs::remove_file(&p);
        let _ = fs::remove_file(p.with_extension("gif"));
    }
}

pub fn set_custom(uuid: &str, src: &Path) -> Result<()> {
    set_custom_in(&avatars_dir(), uuid, src)
}

pub fn load_custom(uuid: &str) -> Option<Anim> {
    load_custom_in(&avatars_dir(), uuid)
}

pub fn remove_custom(uuid: &str) {
    remove_custom_in(&avatars_dir(), uuid);
}

pub struct Preset {
    /// Stored in config.json (`avatar` field of an account). Never change an existing id.
    pub id: &'static str,
    /// Name shown under the picture.
    pub name: &'static str,
    rows: [&'static str; 8],
    palette: &'static [(char, u32)],
}

impl Preset {
    /// 8×8 pixels as RGBA bytes.
    pub fn rgba(&self) -> [u8; 8 * 8 * 4] {
        let mut out = [255u8; 8 * 8 * 4];
        for (y, row) in self.rows.iter().enumerate() {
            for (x, ch) in row.chars().take(8).enumerate() {
                let rgb = self
                    .palette
                    .iter()
                    .find(|(k, _)| *k == ch)
                    .map(|(_, v)| *v)
                    .unwrap_or(0xFF00FF);
                let i = (y * 8 + x) * 4;
                out[i] = (rgb >> 16) as u8;
                out[i + 1] = (rgb >> 8) as u8;
                out[i + 2] = rgb as u8;
            }
        }
        out
    }

    pub fn image(&self) -> egui::ColorImage {
        egui::ColorImage::from_rgba_unmultiplied([8, 8], &self.rgba())
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "axolotl",
        name: "Axolotl",
        rows: [
            "PPPPPPPP",
            "RPPPPPPR",
            "rPKPPKPr",
            "RPPPPPPR",
            "rPBPPBPr",
            "RPPMMPPR",
            "rPPPPPPr",
            "PPPPPPPP",
        ],
        palette: &[
            ('P', 0xF4B6D0),
            ('R', 0xD9608F),
            ('r', 0xE98AB0),
            ('K', 0x1A1420),
            ('B', 0xEF9DBF),
            ('M', 0xC2507C),
        ],
    },
    Preset {
        id: "cat",
        name: "Cat",
        rows: [
            "dOoOOoOd",
            "dOOOOOOd",
            "OOoOOoOO",
            "OYKOOKYO",
            "OOOPPOOO",
            "OWOMMOWO",
            "OOWWWWOO",
            "OOWWWWOO",
        ],
        palette: &[
            ('O', 0xE08A33),
            ('o', 0xB86A22),
            ('d', 0x7A4519),
            ('Y', 0x9BD34A),
            ('K', 0x111111),
            ('P', 0xF2A0A8),
            ('W', 0xF5EBDD),
            ('M', 0x8A4A2A),
        ],
    },
    Preset {
        id: "wolf",
        name: "Wolf",
        rows: [
            "dGGGGGGd",
            "dGgGGgGd",
            "GGGGGGGG",
            "GeKGGKeG",
            "GGWWWWGG",
            "GWWnnWWG",
            "GWWMMWWG",
            "GGWWWWGG",
        ],
        palette: &[
            ('G', 0x9A9EA5),
            ('g', 0x6E727A),
            ('d', 0x4A4D54),
            ('e', 0xD9A441),
            ('K', 0x1A1A1E),
            ('W', 0xD8D8DC),
            ('n', 0x1A1A1E),
            ('M', 0x4A4D54),
        ],
    },
    Preset {
        id: "creeper",
        name: "Creeper",
        rows: [
            "GgGGGgGG",
            "GGGgGGgG",
            "GKKGGKKG",
            "GKKGGKKG",
            "GGGKKGGG",
            "GGKKKKGG",
            "GGKKKKGG",
            "GgKGGKgG",
        ],
        palette: &[('G', 0x5BA84B), ('g', 0x3F7F36), ('K', 0x0E1A0C)],
    },
    Preset {
        id: "zombie",
        name: "Zombie",
        rows: [
            "HHHHHHHH",
            "HHHHHHHH",
            "ZZZZZZZZ",
            "ZKKZZKKZ",
            "ZZZnnZZZ",
            "ZZZZZZZZ",
            "ZZMMMMZZ",
            "ZzZZZZzZ",
        ],
        palette: &[
            ('H', 0x2F4A2B),
            ('Z', 0x5E8F48),
            ('z', 0x4C7A3A),
            ('K', 0x2A2A5C),
            ('n', 0x486F37),
            ('M', 0x2F4A2B),
        ],
    },
    Preset {
        id: "skeleton",
        name: "Skeleton",
        rows: [
            "LLLLLLLL",
            "LgLLLLgL",
            "LLLLLLLL",
            "LKKLLKKL",
            "LKKLLKKL",
            "LLLddLLL",
            "LLKKKKLL",
            "LLLLLLLL",
        ],
        palette: &[
            ('L', 0xCFCFCF),
            ('g', 0xB0B0B0),
            ('K', 0x2B2B2B),
            ('d', 0x8E8E8E),
        ],
    },
    Preset {
        id: "enderman",
        name: "Enderman",
        rows: [
            "KKkKKKkK",
            "KKKKKKKK",
            "KkKKKKkK",
            "KKKKKKKK",
            "KPPKKPPK",
            "KWPKKWPK",
            "KKKKKKKK",
            "KKkKKkKK",
        ],
        palette: &[
            ('K', 0x12101A),
            ('k', 0x1E1A2A),
            ('P', 0xD04BFF),
            ('W', 0xF2C9FF),
        ],
    },
    Preset {
        id: "pig",
        name: "Pig",
        rows: [
            "PPPPPPPP",
            "PpPPPPpP",
            "PPPPPPPP",
            "PWKPPKWP",
            "PPSSSSPP",
            "PPSnnSPP",
            "PPSSSSPP",
            "PPPPPPPP",
        ],
        palette: &[
            ('P', 0xEC9FA6),
            ('p', 0xD98890),
            ('W', 0xFFFFFF),
            ('K', 0x3A2F6B),
            ('S', 0xD9767F),
            ('n', 0x8A3E48),
        ],
    },
    Preset {
        id: "villager",
        name: "Villager",
        rows: [
            "BBBBBBBB",
            "BBBBBBBB",
            "BbbbbbbB",
            "SWGSSGWS",
            "SSSNNSSS",
            "SSSNNSSS",
            "SSSSSSSS",
            "SSSSSSSS",
        ],
        palette: &[
            ('B', 0x6B4A32),
            ('b', 0x4A3322),
            ('S', 0xC08E6C),
            ('W', 0xFFFFFF),
            ('G', 0x3F8F4A),
            ('N', 0x9E6B4E),
        ],
    },
    Preset {
        id: "slime",
        name: "Slime",
        rows: [
            "gggggggg",
            "gGGGGGGg",
            "gGGGGGGg",
            "gGKGGKGg",
            "gGGGGGGg",
            "gGGKKGGg",
            "gGGGGGGg",
            "gggggggg",
        ],
        palette: &[('g', 0x8FD67A), ('G', 0x5DB04C), ('K', 0x1F3B1A)],
    },
    Preset {
        id: "blaze",
        name: "Blaze",
        rows: [
            "YYOYYOYY",
            "YOYYYYOY",
            "YYYYYYYY",
            "YKKYYKKY",
            "YKKYYKKY",
            "YYYYYYYY",
            "YOKKKKOY",
            "YYOYYOYY",
        ],
        palette: &[('Y', 0xF7C531), ('O', 0xE8892B), ('K', 0x3A2410)],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_well_formed() {
        let mut ids = std::collections::HashSet::new();
        for p in PRESETS {
            assert!(ids.insert(p.id), "duplicate id {}", p.id);
            assert!(!p.id.is_empty() && p.id.chars().all(|c| c.is_ascii_lowercase()), "bad id {}", p.id);
            assert!(!p.name.is_empty());
            for row in p.rows {
                assert_eq!(row.chars().count(), 8, "{}: row must have 8 pixels", p.id);
                for ch in row.chars() {
                    assert!(
                        p.palette.iter().any(|(k, _)| *k == ch),
                        "{}: character '{}' is not in the palette",
                        p.id,
                        ch
                    );
                }
            }
        }
    }

    #[test]
    fn rgba_is_opaque_and_sized() {
        for p in PRESETS {
            let px = p.rgba();
            assert_eq!(px.len(), 256);
            assert!(px.chunks(4).all(|c| c[3] == 255));
        }
    }
}

#[cfg(test)]
mod custom_tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ferrum-test-avatar-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn picture(path: &Path, w: u32, h: u32) {
        let mut img = image::RgbaImage::new(w, h);
        for p in img.pixels_mut() {
            *p = image::Rgba([220, 40, 40, 255]);
        }
        DynamicImage::ImageRgba8(img).save(path).unwrap();
    }

    #[test]
    fn no_preset_uses_the_reserved_id() {
        assert!(PRESETS.iter().all(|p| p.id != CUSTOM_ID));
    }

    #[test]
    fn a_wide_picture_becomes_a_square_avatar() {
        let d = temp("set");
        let src = d.join("me.png");
        picture(&src, 300, 150);
        let store = d.join("avatars");
        set_custom_in(&store, "0123-abcd", &src).unwrap();
        assert_eq!(image::open(store.join("0123-abcd.png")).unwrap().dimensions(), (128, 128));
        let shown = load_custom_in(&store, "0123-abcd").expect("loads");
        assert_eq!(shown.frames[0].size, [128, 128]);
        assert!(!shown.is_animated());
        assert!(load_custom_in(&store, "ffff").is_none());
        let _ = fs::remove_dir_all(&d);
    }

    fn gif(path: &Path, frames: u32, w: u32, h: u32) {
        use image::codecs::gif::{GifEncoder, Repeat};
        let mut buf = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut buf);
            enc.set_repeat(Repeat::Infinite).unwrap();
            for i in 0..frames {
                let img = image::RgbaImage::from_pixel(w, h, image::Rgba([(i * 40 % 256) as u8, 90, 200, 255]));
                let f = image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(80, 1));
                enc.encode_frame(f).unwrap();
            }
        }
        fs::write(path, buf).unwrap();
    }

    #[test]
    fn an_animated_avatar_stays_animated_and_replaces_a_still_one() {
        let d = temp("gif");
        let store = d.join("avatars");
        let still = d.join("still.png");
        picture(&still, 64, 64);
        set_custom_in(&store, "abcd", &still).unwrap();
        assert!(store.join("abcd.png").exists());

        let moving = d.join("moving.gif");
        gif(&moving, 5, 96, 48);
        set_custom_in(&store, "abcd", &moving).unwrap();
        assert!(store.join("abcd.gif").exists());
        assert!(!store.join("abcd.png").exists(), "only one picture per account");
        let a = load_custom_in(&store, "abcd").expect("loads");
        assert!(a.is_animated());
        assert_eq!(a.frames.len(), 5);
        assert_eq!(a.frames[0].size, [128, 128]);

        // a still picture takes the place of the animation again
        set_custom_in(&store, "abcd", &still).unwrap();
        assert!(store.join("abcd.png").exists() && !store.join("abcd.gif").exists());
        assert!(!load_custom_in(&store, "abcd").unwrap().is_animated());

        set_custom_in(&store, "abcd", &moving).unwrap();
        remove_custom_in(&store, "abcd");
        assert!(load_custom_in(&store, "abcd").is_none());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_tiny_or_fake_gif_is_refused() {
        let d = temp("gifbad");
        let store = d.join("avatars");
        let tiny = d.join("tiny.gif");
        gif(&tiny, 2, 16, 16);
        let e = set_custom_in(&store, "abcd", &tiny).unwrap_err().to_string();
        assert!(e.contains("too small"), "{e}");
        let fake = d.join("fake.gif");
        fs::write(&fake, b"not really a gif").unwrap();
        assert!(set_custom_in(&store, "abcd", &fake).is_err());
        assert!(!store.join("abcd.gif").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_pictures_and_ids_are_refused() {
        let d = temp("bad");
        let store = d.join("avatars");
        let tiny = d.join("tiny.png");
        picture(&tiny, 16, 16);
        let e = set_custom_in(&store, "abcd", &tiny).unwrap_err().to_string();
        assert!(e.contains("too small") && e.contains("16×16"), "{e}");
        let text = d.join("notes.txt");
        fs::write(&text, b"hello").unwrap();
        assert!(set_custom_in(&store, "abcd", &text).is_err());
        assert!(set_custom_in(&store, "abcd", &d.join("missing.png")).is_err());
        let ok = d.join("ok.png");
        picture(&ok, 64, 64);
        // an id that could point outside the folder
        assert!(set_custom_in(&store, "../evil", &ok).is_err());
        assert!(set_custom_in(&store, "", &ok).is_err());
        assert!(!store.exists() || fs::read_dir(&store).unwrap().next().is_none());
        let _ = fs::remove_dir_all(&d);
    }
}
