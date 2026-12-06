//! The fonts of the launcher.
//!
//! 24 fonts are built into the program (packed in `assets/fonts/fonts.zip`), all of them have
//! Latin and Cyrillic letters (Russian and Ukrainian) and a free licence, see
//! `assets/fonts/LICENSES.md`. The chosen font goes first in the list of fonts; the standard fonts
//! of egui stay behind it, so a symbol that the chosen font lacks (an emoji, an arrow) is still shown.

use eframe::egui;
use std::io::Read;

/// All the fonts in one deflated archive.
static PACK: &[u8] = include_bytes!("../assets/fonts/fonts.zip");

/// The value of the setting for "the standard font of the launcher".
pub const DEFAULT_ID: &str = "default";

pub struct FontInfo {
    pub id: &'static str,
    pub label: &'static str,
    /// The name of the file inside the archive.
    pub file: &'static str,
    /// A short hint for the list: serif, monospace…
    pub style: &'static str,
}

pub static FONTS: [FontInfo; 24] = [
    FontInfo { id: "inter", label: "Inter", file: "inter.otf", style: "sans-serif" },
    FontInfo { id: "fira-sans", label: "Fira Sans", file: "fira-sans.ttf", style: "sans-serif" },
    FontInfo { id: "fira-sans-light", label: "Fira Sans Light", file: "fira-sans-light.ttf", style: "sans-serif" },
    FontInfo { id: "open-sans", label: "Open Sans", file: "open-sans.ttf", style: "sans-serif" },
    FontInfo { id: "roboto", label: "Roboto", file: "roboto.ttf", style: "sans-serif" },
    FontInfo { id: "carlito", label: "Carlito", file: "carlito.ttf", style: "sans-serif" },
    FontInfo { id: "liberation-sans", label: "Liberation Sans", file: "liberation-sans.ttf", style: "sans-serif" },
    FontInfo { id: "dejavu-sans", label: "DejaVu Sans", file: "dejavu-sans.ttf", style: "sans-serif" },
    FontInfo { id: "dejavu-condensed", label: "DejaVu Sans Condensed", file: "dejavu-sans-condensed.ttf", style: "narrow" },
    FontInfo { id: "jura", label: "Jura", file: "jura.ttf", style: "techno" },
    FontInfo { id: "tektur", label: "Tektur", file: "tektur.ttf", style: "techno" },
    FontInfo { id: "arsenal-sc", label: "Arsenal SC", file: "arsenal-sc.ttf", style: "small caps" },
    FontInfo { id: "poiret-one", label: "Poiret One", file: "poiret-one.ttf", style: "thin" },
    FontInfo { id: "comic-relief", label: "Comic Relief", file: "comic-relief.ttf", style: "handwritten" },
    FontInfo { id: "lora", label: "Lora", file: "lora.ttf", style: "serif" },
    FontInfo { id: "plex-serif", label: "IBM Plex Serif", file: "ibm-plex-serif.ttf", style: "serif" },
    FontInfo { id: "liberation-serif", label: "Liberation Serif", file: "liberation-serif.ttf", style: "serif" },
    FontInfo { id: "dejavu-serif", label: "DejaVu Serif", file: "dejavu-serif.ttf", style: "serif" },
    FontInfo { id: "jetbrains-mono", label: "JetBrains Mono", file: "jetbrains-mono.ttf", style: "monospace" },
    FontInfo { id: "plex-mono", label: "IBM Plex Mono", file: "ibm-plex-mono.ttf", style: "monospace" },
    FontInfo { id: "geist-mono", label: "Geist Mono", file: "geist-mono.ttf", style: "monospace" },
    FontInfo { id: "liberation-mono", label: "Liberation Mono", file: "liberation-mono.ttf", style: "monospace" },
    FontInfo { id: "dejavu-mono", label: "DejaVu Sans Mono", file: "dejavu-sans-mono.ttf", style: "monospace" },
    FontInfo { id: "anonymous-pro", label: "Anonymous Pro", file: "anonymous-pro.ttf", style: "monospace" },
];

pub fn find(id: &str) -> Option<&'static FontInfo> {
    FONTS.iter().find(|f| f.id == id)
}

/// The name that is shown for a setting value; an unknown value is the standard font.
pub fn label_of(id: &str) -> String {
    match find(id) {
        Some(f) => format!("{} ({})", f.label, f.style),
        None => String::new(),
    }
}

fn load_bytes(file: &str) -> Option<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(PACK)).ok()?;
    let mut f = z.by_name(file).ok()?;
    let mut v = Vec::with_capacity(f.size() as usize);
    f.read_to_end(&mut v).ok()?;
    Some(v)
}

/// The fonts for egui: the standard ones, and the chosen one in front of them.
pub fn definitions(id: &str) -> egui::FontDefinitions {
    let mut defs = egui::FontDefinitions::default();
    if let Some(bytes) = find(id).and_then(|f| load_bytes(f.file)) {
        let name = format!("ferrum-{id}");
        defs.font_data.insert(name.clone(), egui::FontData::from_owned(bytes).into());
        if let Some(list) = defs.families.get_mut(&egui::FontFamily::Proportional) {
            list.insert(0, name);
        }
    }
    defs
}

pub fn apply(ctx: &egui::Context, id: &str) {
    ctx.set_fonts(definitions(id));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_about_25_fonts_with_unique_names() {
        // 24 built in + the standard one = 25
        assert!(FONTS.len() >= 24);
        let mut ids: Vec<&str> = FONTS.iter().map(|f| f.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), FONTS.len(), "ids must be unique");
        let mut files: Vec<&str> = FONTS.iter().map(|f| f.file).collect();
        files.sort();
        files.dedup();
        assert_eq!(files.len(), FONTS.len(), "files must be unique");
        let mut labels: Vec<&str> = FONTS.iter().map(|f| f.label).collect();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), FONTS.len(), "names must be unique");
        assert!(FONTS.iter().all(|f| f.id != DEFAULT_ID && !f.id.is_empty()));
    }

    #[test]
    fn every_font_is_in_the_archive_and_looks_like_a_font() {
        for f in &FONTS {
            let b = load_bytes(f.file).unwrap_or_else(|| panic!("{} is missing", f.file));
            assert!(b.len() > 10_000, "{} is too small", f.file);
            assert!(
                b[..4] == [0u8, 1, 0, 0] || b[..4] == *b"OTTO" || b[..4] == *b"true",
                "{} is not a TrueType/OpenType file",
                f.file
            );
        }
    }

    #[test]
    fn the_chosen_font_goes_first_and_an_unknown_one_changes_nothing() {
        let plain = definitions(DEFAULT_ID);
        let bad = definitions("no-such-font");
        assert_eq!(plain.families[&egui::FontFamily::Proportional], bad.families[&egui::FontFamily::Proportional]);
        let d = definitions("lora");
        let list = &d.families[&egui::FontFamily::Proportional];
        assert_eq!(list[0], "ferrum-lora");
        assert_eq!(list.len(), plain.families[&egui::FontFamily::Proportional].len() + 1);
        assert!(d.font_data.contains_key("ferrum-lora"));
    }

    #[test]
    fn egui_can_read_and_use_every_font() {
        // egui panics while it parses a broken font, so this test lays out a line with each one
        for f in &FONTS {
            let ctx = egui::Context::default();
            ctx.set_fonts(definitions(f.id));
            let mut width = 0.0;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                let galley = ctx.fonts(|fonts| {
                    fonts.layout_no_wrap(
                        "Привіт, світе! Съешь ещё ґєії Hello 123".to_string(),
                        egui::FontId::proportional(15.0),
                        egui::Color32::WHITE,
                    )
                });
                width = galley.rect.width();
            });
            assert!(width > 50.0, "{}: the text has no width", f.id);
        }
    }

    #[test]
    fn labels_show_the_style() {
        assert_eq!(label_of("lora"), "Lora (serif)");
        assert_eq!(label_of(DEFAULT_ID), "");
        assert_eq!(label_of("zzz"), "");
    }
}
