//! Animated GIF pictures for avatars and the background.
//!
//! A GIF is decoded into frames that are already shrunk to the size they are shown at, so the
//! memory stays small. A GIF with too many frames loses every second frame (and the time of the
//! lost frame is added to its neighbour), so the whole loop is kept and plays at the same speed.

use crate::icons;
use anyhow::{anyhow, bail, Result};
use eframe::egui;
use image::{codecs::gif::GifDecoder, AnimationDecoder, DynamicImage, ImageDecoder};
use std::{
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

/// At most this many frames of a file are read (the rest of a longer GIF is cut off).
const MAX_SOURCE_FRAMES: usize = 4000;
/// At most this many frames are kept, however small they are.
const MAX_KEPT_FRAMES: usize = 300;

/// How a frame is shrunk.
#[derive(Clone, Copy, Debug)]
pub enum Fit {
    /// Cropped in the middle to a square of this side (avatars).
    Square(u32),
    /// Fits into this width and height, never enlarged (backgrounds).
    Inside(u32, u32),
}

/// The frames of an animation (a still picture has one) and how long each one is shown.
#[derive(Clone)]
pub struct Anim {
    pub frames: Vec<Arc<egui::ColorImage>>,
    pub delays_ms: Vec<u32>,
}

impl Anim {
    pub fn still(img: egui::ColorImage) -> Self {
        Anim {
            frames: vec![Arc::new(img)],
            delays_ms: vec![100],
        }
    }
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }
}

/// Does the file start like a GIF?
pub fn is_gif_bytes(b: &[u8]) -> bool {
    b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")
}

/// A file with the extension `.gif` that really is a GIF (the first bytes are checked).
pub fn is_gif_file(path: &Path) -> bool {
    let ext_ok = path
        .extension()
        .and_then(|e| e.to_str())
        .map_or(false, |e| e.eq_ignore_ascii_case("gif"));
    if !ext_ok {
        return false;
    }
    let mut head = [0u8; 6];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && is_gif_bytes(&head)
}

/// A delay of 0 or 1 hundredth of a second means "as fast as possible", browsers show it as 0.1 s.
pub fn clean_delay(ms: u32) -> u32 {
    if ms <= 10 {
        100
    } else {
        ms.min(10_000)
    }
}

/// Reads the size of a GIF and checks that its first frame can be decoded.
pub fn check_gif(bytes: &[u8]) -> Result<(u32, u32)> {
    if !is_gif_bytes(bytes) {
        bail!("Could not read the image: this is not a GIF file");
    }
    let dec = GifDecoder::new(Cursor::new(bytes)).map_err(|e| anyhow!("Could not read the image: {e}"))?;
    let dims = dec.dimensions();
    let first = dec.into_frames().next();
    match first {
        Some(Ok(_)) => Ok(dims),
        Some(Err(e)) => bail!("Could not read the image: {e}"),
        None => bail!("Could not read the image: the file has no frames"),
    }
}

/// Keeps at most `max` items by dropping every second one when there are too many; the time of a
/// dropped item goes to the one before it.
pub struct Collector<T> {
    items: Vec<(T, u32)>,
    step: usize,
    seen: usize,
    max: usize,
}

impl<T> Collector<T> {
    pub fn new(max: usize) -> Self {
        Collector {
            items: Vec::new(),
            step: 1,
            seen: 0,
            max: max.max(2),
        }
    }

    pub fn push(&mut self, item: T, delay_ms: u32) {
        if self.seen % self.step == 0 {
            self.items.push((item, delay_ms));
        } else if let Some(last) = self.items.last_mut() {
            last.1 += delay_ms;
        }
        self.seen += 1;
        if self.items.len() > self.max {
            let old = std::mem::take(&mut self.items);
            let mut it = old.into_iter();
            while let Some(mut a) = it.next() {
                if let Some(b) = it.next() {
                    a.1 += b.1;
                }
                self.items.push(a);
            }
            self.step *= 2;
        }
    }

    pub fn finish(self) -> Vec<(T, u32)> {
        self.items
    }
}

/// Shrinks a frame in premultiplied colours (no dark edge around transparent parts).
fn shrink(img: DynamicImage, fit: Fit) -> egui::ColorImage {
    let mut rgba = img.into_rgba8();
    icons::premultiply(&mut rgba);
    let src = DynamicImage::ImageRgba8(rgba);
    let out = match fit {
        Fit::Square(side) => {
            // small pictures are enlarged without blurring
            let filter = if src.width() < side || src.height() < side {
                image::imageops::FilterType::Nearest
            } else {
                image::imageops::FilterType::Triangle
            };
            src.resize_to_fill(side, side, filter).to_rgba8()
        }
        Fit::Inside(w, h) => {
            if src.width() <= w && src.height() <= h {
                src.to_rgba8()
            } else {
                src.resize(w, h, image::imageops::FilterType::Triangle).to_rgba8()
            }
        }
    };
    let (w, h) = out.dimensions();
    egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], out.as_raw())
}

/// Decodes a GIF. `budget` is the number of bytes that all the kept frames may take together.
pub fn decode_gif(bytes: &[u8], fit: Fit, budget: usize) -> Result<Anim> {
    if !is_gif_bytes(bytes) {
        bail!("Could not read the image: this is not a GIF file");
    }
    let dec = GifDecoder::new(Cursor::new(bytes)).map_err(|e| anyhow!("Could not read the image: {e}"))?;
    let mut col: Option<Collector<Arc<egui::ColorImage>>> = None;
    for (n, frame) in dec.into_frames().enumerate() {
        if n >= MAX_SOURCE_FRAMES {
            break;
        }
        let frame = frame.map_err(|e| anyhow!("Could not read the image: {e}"))?;
        let (num, den) = frame.delay().numer_denom_ms();
        let ms = clean_delay(if den == 0 { 0 } else { num / den });
        let img = shrink(DynamicImage::ImageRgba8(frame.into_buffer()), fit);
        let per_frame = (img.size[0] * img.size[1] * 4).max(1);
        let c = col.get_or_insert_with(|| Collector::new((budget / per_frame).clamp(2, MAX_KEPT_FRAMES)));
        c.push(Arc::new(img), ms);
    }
    let Some(c) = col else {
        bail!("Could not read the image: the file has no frames");
    };
    let (frames, delays_ms) = c.finish().into_iter().unzip();
    Ok(Anim { frames, delays_ms })
}

/// Plays an animation: remembers the frame that is shown and when the next one is due.
pub struct Player {
    pub anim: Anim,
    pub idx: usize,
    pub next: Instant,
}

impl Player {
    pub fn new(anim: Anim) -> Self {
        let d = anim.delays_ms.first().copied().unwrap_or(100);
        Player {
            anim,
            idx: 0,
            next: Instant::now() + Duration::from_millis(d as u64),
        }
    }

    pub fn frame(&self) -> Arc<egui::ColorImage> {
        self.anim.frames[self.idx.min(self.anim.frames.len() - 1)].clone()
    }

    /// Moves on to the next frame if its time has come. Returns true if the frame changed.
    /// A late call does not catch up with the missed frames.
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.anim.is_animated() || now < self.next {
            return false;
        }
        self.idx = (self.idx + 1) % self.anim.frames.len();
        let d = self.anim.delays_ms.get(self.idx).copied().unwrap_or(100);
        self.next = now + Duration::from_millis(d as u64);
        true
    }

    /// How long until the next frame (None for a still picture).
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        if self.anim.is_animated() {
            Some(self.next.saturating_duration_since(now))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::gif::{GifEncoder, Repeat}, Delay, Frame, Rgba, RgbaImage};

    fn make_gif(frames: u32, w: u32, h: u32, delay_ms: u32) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut buf);
            enc.set_repeat(Repeat::Infinite).unwrap();
            for i in 0..frames {
                let img = RgbaImage::from_pixel(w, h, Rgba([(i * 5 % 256) as u8, 40, 200, 255]));
                let f = Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1));
                enc.encode_frame(f).unwrap();
            }
        }
        buf
    }

    #[test]
    fn gif_files_are_recognised_by_their_first_bytes() {
        assert!(is_gif_bytes(b"GIF89a...."));
        assert!(is_gif_bytes(b"GIF87a"));
        assert!(!is_gif_bytes(b"\x89PNG"));
        assert!(!is_gif_bytes(b""));
        let dir = std::env::temp_dir().join(format!("ferrum-test-gifmagic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("a.gif");
        std::fs::write(&ok, make_gif(2, 8, 8, 100)).unwrap();
        let fake = dir.join("b.gif");
        std::fs::write(&fake, b"this is not a gif").unwrap();
        let png = dir.join("c.png");
        std::fs::write(&png, make_gif(2, 8, 8, 100)).unwrap();
        assert!(is_gif_file(&ok));
        assert!(!is_gif_file(&fake));
        assert!(!is_gif_file(&png), "the extension counts too");
        assert!(!is_gif_file(&dir.join("missing.gif")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn too_fast_and_too_slow_delays_are_corrected() {
        assert_eq!(clean_delay(0), 100);
        assert_eq!(clean_delay(10), 100);
        assert_eq!(clean_delay(40), 40);
        assert_eq!(clean_delay(60_000), 10_000);
    }

    #[test]
    fn the_collector_keeps_the_whole_loop_in_few_frames() {
        let mut c = Collector::new(8);
        for i in 0..100u32 {
            c.push(i, 10);
        }
        let v = c.finish();
        assert!(v.len() <= 8 && v.len() >= 4, "{}", v.len());
        assert_eq!(v[0].0, 0);
        assert!(v.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(v.iter().map(|x| x.1).sum::<u32>(), 1000, "the loop keeps its length");
    }

    #[test]
    fn a_short_loop_is_kept_as_it_is() {
        let mut c = Collector::new(8);
        for i in 0..5u32 {
            c.push(i, 30);
        }
        assert_eq!(c.finish(), vec![(0, 30), (1, 30), (2, 30), (3, 30), (4, 30)]);
    }

    #[test]
    fn a_gif_is_decoded_to_small_frames() {
        let gif = make_gif(4, 64, 32, 100);
        let a = decode_gif(&gif, Fit::Square(32), 1 << 20).unwrap();
        assert_eq!(a.frames.len(), 4);
        assert!(a.is_animated());
        assert!(a.frames.iter().all(|f| f.size == [32, 32]));
        assert_eq!(a.delays_ms, vec![100; 4]);
        let b = decode_gif(&gif, Fit::Inside(32, 32), 1 << 20).unwrap();
        assert_eq!(b.frames[0].size, [32, 16], "the shape is kept and nothing is enlarged");
        let c = decode_gif(&gif, Fit::Inside(500, 500), 1 << 20).unwrap();
        assert_eq!(c.frames[0].size, [64, 32]);
        assert_eq!(check_gif(&gif).unwrap(), (64, 32));
    }

    #[test]
    fn a_long_gif_fits_into_the_memory_budget() {
        let gif = make_gif(60, 32, 32, 50);
        // 32×32×4 = 4096 bytes per frame; the budget allows 10 frames
        let a = decode_gif(&gif, Fit::Inside(32, 32), 10 * 4096).unwrap();
        assert!(a.frames.len() <= 10, "{}", a.frames.len());
        assert_eq!(a.delays_ms.iter().sum::<u32>(), 60 * 50);
    }

    #[test]
    fn broken_files_are_refused() {
        assert!(decode_gif(b"GIF89a-garbage", Fit::Square(32), 1 << 20).is_err());
        assert!(decode_gif(b"nothing", Fit::Square(32), 1 << 20).is_err());
        assert!(check_gif(b"GIF89a-garbage").is_err());
        assert!(check_gif(b"").is_err());
    }

    #[test]
    fn the_player_moves_on_when_the_time_comes() {
        let gif = make_gif(3, 8, 8, 100);
        let mut p = Player::new(decode_gif(&gif, Fit::Square(8), 1 << 20).unwrap());
        let t0 = Instant::now();
        assert!(!p.tick(t0 - Duration::from_millis(1)), "too early");
        let later = p.next + Duration::from_millis(5);
        assert!(p.tick(later));
        assert_eq!(p.idx, 1);
        assert!(!p.tick(later), "the next frame is not due yet");
        // a very late call moves one frame only
        assert!(p.tick(later + Duration::from_secs(10)));
        assert_eq!(p.idx, 2);
        assert!(p.tick(later + Duration::from_secs(30)));
        assert_eq!(p.idx, 0, "it loops");
        assert!(p.wait(later).is_some());
        let still = Player::new(Anim::still(egui::ColorImage::new([2, 2], egui::Color32::RED)));
        assert!(still.wait(Instant::now()).is_none());
        let mut still = still;
        assert!(!still.tick(Instant::now() + Duration::from_secs(5)));
    }
}
