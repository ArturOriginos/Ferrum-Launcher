//! Interface languages: English, Russian and Ukrainian.
//!
//! The texts in the program are written in English and the English text is the key of the table in
//! `i18n_data.rs`. In another language the text is looked up there; a text without a translation is
//! simply shown in English. Texts with changing parts (`Found: {}`) are matched as templates.

use crate::i18n_data::TABLE;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    English,
    Russian,
    Ukrainian,
}

impl Lang {
    pub fn all() -> [Lang; 3] {
        [Lang::English, Lang::Russian, Lang::Ukrainian]
    }

    /// The name of the language in the language itself.
    pub fn label(self) -> &'static str {
        match self {
            Lang::English => "English",
            Lang::Russian => "Русский",
            Lang::Ukrainian => "Українська",
        }
    }
}

/// The language of the system if it is one of ours (from the usual environment variables), else English.
pub fn detect() -> Lang {
    for var in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
        if let Ok(v) = std::env::var(var) {
            let v = v.to_lowercase();
            if v.starts_with("ru") {
                return Lang::Russian;
            }
            if v.starts_with("uk") {
                return Lang::Ukrainian;
            }
        }
    }
    Lang::English
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(l: Lang) {
    let n = match l {
        Lang::English => 0,
        Lang::Russian => 1,
        Lang::Ukrainian => 2,
    };
    CURRENT.store(n, Ordering::Relaxed);
}

pub fn get() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        1 => Lang::Russian,
        2 => Lang::Ukrainian,
        _ => Lang::English,
    }
}

struct Template {
    /// The English text cut at every `{}`.
    segs: Vec<&'static str>,
    ru: &'static str,
    uk: &'static str,
}

struct Tables {
    exact: HashMap<&'static str, (&'static str, &'static str)>,
    templates: Vec<Template>,
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut exact = HashMap::new();
        let mut templates = Vec::new();
        for &(en, ru, uk) in TABLE {
            if en.contains("{}") {
                templates.push(Template {
                    segs: en.split("{}").collect(),
                    ru,
                    uk,
                });
            } else {
                exact.insert(en, (ru, uk));
            }
        }
        // the template with more fixed text is the more specific one and is tried first
        templates.sort_by_key(|t| std::cmp::Reverse(t.segs.iter().map(|s| s.len()).sum::<usize>()));
        Tables { exact, templates }
    })
}

/// "" means that there is no translation for the language.
fn pick(l: Lang, ru: &'static str, uk: &'static str) -> &'static str {
    match l {
        Lang::Russian => ru,
        Lang::Ukrainian => uk,
        Lang::English => "",
    }
}

fn translate_static(l: Lang, s: &'static str) -> &'static str {
    if l == Lang::English {
        return s;
    }
    match tables().exact.get(s) {
        Some(&(ru, uk)) => {
            let t = pick(l, ru, uk);
            if t.is_empty() {
                s
            } else {
                t
            }
        }
        None => s,
    }
}

/// Translates a fixed text (a string literal of the program).
pub fn tr(s: &'static str) -> &'static str {
    translate_static(get(), s)
}

/// Translates a finished text, for example the result of `format!`. What is not in the table stays as it is.
pub fn tr_dyn(s: &str) -> String {
    translate_dyn(get(), s)
}

fn translate_dyn(l: Lang, s: &str) -> String {
    if l == Lang::English || s.is_empty() {
        return s.to_string();
    }
    if let Some(t) = translate_whole(l, s) {
        return t;
    }
    if s.contains('\n') {
        // a long message: translate it line by line
        return s
            .split('\n')
            .map(|line| translate_whole(l, line).unwrap_or_else(|| line.to_string()))
            .collect::<Vec<String>>()
            .join("\n");
    }
    s.to_string()
}

fn translate_whole(l: Lang, s: &str) -> Option<String> {
    let t = tables();
    if let Some(&(ru, uk)) = t.exact.get(s) {
        let x = pick(l, ru, uk);
        return if x.is_empty() { None } else { Some(x.to_string()) };
    }
    for tpl in &t.templates {
        let Some(args) = match_template(&tpl.segs, s) else {
            continue;
        };
        let x = pick(l, tpl.ru, tpl.uk);
        if x.is_empty() {
            continue;
        }
        // after "Error: " (and before the launch log) there is another message of the program: translate it too
        // (the message after a crash holds the mod lines and the possible cause, they are translated too)
        let recurse = tpl.segs.first().map_or(false, |f| {
            *f == "Error: "
                || *f == "Microsoft sign-in failed: "
                || *f == "Possible cause: "
                || f.starts_with("The game exited with an error")
        }) || tpl.segs.iter().any(|s| s.contains("Launch log:"));
        let args: Vec<String> = args
            .iter()
            .map(|a| if recurse { translate_dyn(l, a) } else { a.to_string() })
            .collect();
        return Some(fill(x, &args));
    }
    None
}

/// Cuts the changing parts out of `s` if it has the shape of the template.
fn match_template<'a>(segs: &[&str], s: &'a str) -> Option<Vec<&'a str>> {
    if segs.len() < 2 {
        return None;
    }
    let first = segs[0];
    let last = segs[segs.len() - 1];
    let rest = s.strip_prefix(first)?;
    let mut body = rest.strip_suffix(last)?;
    let mut args = Vec::new();
    for m in &segs[1..segs.len() - 1] {
        let i = if m.is_empty() { 0 } else { body.find(m)? };
        args.push(&body[..i]);
        body = &body[i + m.len()..];
    }
    args.push(body);
    Some(args)
}

fn fill(tpl: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut it = args.iter();
    for (i, part) in tpl.split("{}").enumerate() {
        if i > 0 {
            if let Some(a) = it.next() {
                out.push_str(a);
            }
        }
        out.push_str(part);
    }
    out
}

/// The terms of use in the chosen language.
pub fn terms_text() -> &'static str {
    match get() {
        Lang::English => include_str!("../TERMS.md"),
        Lang::Russian => include_str!("../TERMS.ru.md"),
        Lang::Ukrainian => include_str!("../TERMS.uk.md"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_texts_are_translated_and_english_stays() {
        assert_eq!(translate_static(Lang::English, "Play"), "Play");
        assert_eq!(translate_static(Lang::Russian, "Play"), "Играть");
        assert_eq!(translate_static(Lang::Ukrainian, "Play"), "Грати");
        assert_eq!(translate_static(Lang::Russian, "no such text"), "no such text");
    }

    #[test]
    fn texts_with_changing_parts_are_matched() {
        assert_eq!(translate_dyn(Lang::Russian, "Found: 12"), "Найдено: 12");
        assert_eq!(translate_dyn(Lang::Ukrainian, "Found: 12"), "Знайдено: 12");
        assert_eq!(
            translate_dyn(Lang::Russian, "Minecraft version 1.21 not found"),
            "Версия Minecraft 1.21 не найдена"
        );
        assert_eq!(
            translate_dyn(Lang::Russian, "Java: 17 (version 17.0.9)"),
            "Java: 17 (версия 17.0.9)"
        );
        assert_eq!(translate_dyn(Lang::English, "Found: 12"), "Found: 12");
    }

    #[test]
    fn a_message_after_error_is_translated_too() {
        assert_eq!(
            translate_dyn(Lang::Russian, "Error: Could not reach GitHub"),
            "Ошибка: Не удалось связаться с GitHub"
        );
        // an unknown message stays English but the prefix is translated
        assert_eq!(translate_dyn(Lang::Russian, "Error: something odd"), "Ошибка: something odd");
    }

    #[test]
    fn the_crash_message_is_translated_with_its_mod_lines() {
        let msg = "The game exited with an error (code 1).\n\nCrash logs saved to the folder:\n/tmp/c\n\nMod that most likely crashed the game: Sodium (s.jar)\nA Mixin of this mod failed to apply.\n\nPossible cause: The mods folder contains two copies of the same mod. Keep only one.";
        let ru = translate_dyn(Lang::Russian, msg);
        assert!(ru.starts_with("Игра завершилась с ошибкой (код 1)."), "{ru}");
        assert!(ru.contains("/tmp/c"), "{ru}");
        assert!(ru.contains("Мод, который, скорее всего, вызвал краш: Sodium (s.jar)"), "{ru}");
        assert!(ru.contains("Не удалось применить Mixin этого мода."), "{ru}");
        assert!(
            ru.contains("Возможная причина: В папке mods лежат две копии одного мода. Оставьте только одну."),
            "{ru}"
        );
        let uk = translate_dyn(Lang::Ukrainian, msg);
        assert!(uk.contains("Мод, який, імовірно, спричинив крах: Sodium (s.jar)"), "{uk}");
    }

    #[test]
    fn a_long_message_is_translated_line_by_line() {
        assert_eq!(
            translate_dyn(Lang::Ukrainian, "Game running\nGame closed"),
            "Гра запущена\nГру закрито"
        );
    }

    #[test]
    fn user_texts_are_left_alone() {
        assert_eq!(translate_dyn(Lang::Russian, "My Survival World"), "My Survival World");
        assert_eq!(translate_dyn(Lang::Russian, ""), "");
    }

    #[test]
    fn the_table_is_consistent() {
        let mut seen = std::collections::HashSet::new();
        for &(en, ru, uk) in TABLE {
            assert!(seen.insert(en), "duplicate key {en:?}");
            assert_eq!(en.matches("{}").count(), ru.matches("{}").count(), "{en:?}");
            assert_eq!(en.matches("{}").count(), uk.matches("{}").count(), "{en:?}");
            assert!(!ru.is_empty() && !uk.is_empty(), "{en:?}");
        }
    }

    #[test]
    fn language_names_and_numbers() {
        assert_eq!(Lang::all().len(), 3);
        assert_eq!(Lang::Ukrainian.label(), "Українська");
        assert_eq!(Lang::default(), Lang::English);
    }
}
