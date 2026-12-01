//! Finding the mod that crashed the game.
//!
//! After a crash the crash report, the end of the game output and the files of the mods folder are
//! read. The result is a short list of suspect mods with the reason for each one. Everything
//! happens on this computer, nothing is sent anywhere.
//!
//! The clues, from the most reliable to the least reliable:
//! 1. the crash report names suspects itself (Forge, NeoForge: `Suspected Mods`);
//! 2. the mod loader says that a mod could not be loaded (`Mod 'X' (id) requires ...`, `Mod file:`);
//! 3. a Mixin of a mod failed (`Mixin apply for mod X failed`, `... from mod X`);
//! 4. the error was thrown in the code of a mod: the first mod in the stack trace.

use crate::jarinfo;
use crate::mods::list_installed;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// At most this many mods are reported.
const MAX: usize = 4;
/// Only the end of the game output is read: that is where the crash is.
const LOG_LINES: usize = 600;
/// Without a crash report the stack trace is looked for in the last lines of the game output.
const TRACE_LINES: usize = 300;
const MAX_REPORT: usize = 600_000;

/// Ids that belong to the game or the mod loader, not to a mod that the person installed.
const IGNORED: [&str; 9] = [
    "minecraft",
    "java",
    "fabricloader",
    "fabric-loader",
    "forge",
    "neoforge",
    "fml",
    "javafml",
    "quilt_loader",
];

/// One enabled file of the mods folder.
#[derive(Clone, Debug, Default)]
pub struct ModEntry {
    pub file: String,
    pub id: Option<String>,
    pub name: Option<String>,
    /// Folders with classes inside the file, like `me/author/mod/client`.
    pub packages: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The crash report names the mod.
    Suspect,
    /// A Mixin of the mod failed.
    Mixin,
    /// The error was thrown in the code of the mod.
    Stack,
    /// The mod loader could not load the mod; the line of the loader, if there is one.
    Loader(Option<String>),
}

impl Reason {
    fn text(&self) -> String {
        match self {
            Reason::Suspect => "The crash report names this mod as the suspect.".to_string(),
            Reason::Mixin => "A Mixin of this mod failed to apply.".to_string(),
            Reason::Stack => {
                "The error happened in the code of this mod (see the stack trace in the crash report)."
                    .to_string()
            }
            Reason::Loader(Some(d)) => format!("The mod loader reports a problem with this mod: {d}"),
            Reason::Loader(None) => "The mod loader could not load this mod.".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Culprit {
    /// What identifies the mod (the lower-case file name or the id), used to avoid repeats.
    pub key: String,
    /// What is shown: `Name (file.jar)`.
    pub label: String,
    pub reason: Reason,
}

/// Who a clue points at: a mod id or a file name.
#[derive(Clone, Debug)]
enum Who {
    Id(String),
    File(String),
}

/// Reads the enabled mods of a folder: id, name and the folders with classes.
pub fn scan_mods(dir: &Path) -> Vec<ModEntry> {
    list_installed(dir, &[".jar"])
        .into_iter()
        .filter(|m| m.enabled)
        .filter_map(|m| {
            let file = fs::File::open(dir.join(&m.file)).ok()?;
            let mut z = zip::ZipArchive::new(file).ok()?;
            let meta = jarinfo::read_meta(&mut z);
            Some(ModEntry {
                packages: jarinfo::packages(&z),
                id: meta.id,
                name: meta.name,
                file: m.file,
            })
        })
        .collect()
}

/// The text of the newest crash report that appeared after `started`.
fn newest_report(dir: &Path, started: SystemTime) -> Option<String> {
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for e in fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if !(name.starts_with("crash-") && name.ends_with(".txt")) {
            continue;
        }
        let Ok(t) = fs::metadata(&p).and_then(|m| m.modified()) else {
            continue;
        };
        if t < started {
            continue;
        }
        if best.as_ref().map_or(true, |(bt, _)| t > *bt) {
            best = Some((t, p));
        }
    }
    let (_, p) = best?;
    let bytes = fs::read(p).ok()?;
    let cut = bytes.len().min(MAX_REPORT);
    Some(String::from_utf8_lossy(&bytes[..cut]).to_string())
}

/// Looks for the mods that crashed the game. `log_text` is the end of the launch log (it holds the
/// game output), `started` is the moment the game was started.
pub fn analyze(game_dir: &Path, log_text: &str, started: SystemTime) -> Vec<Culprit> {
    let mods = scan_mods(&game_dir.join("mods"));
    if mods.is_empty() {
        return Vec::new();
    }
    let report = newest_report(&game_dir.join("crash-reports"), started);
    find(&mods, report.as_deref(), log_text)
}

/// The lines for the log and the error window; empty if nothing was found.
pub fn describe(list: &[Culprit]) -> Vec<String> {
    let Some(first) = list.first() else {
        return Vec::new();
    };
    let mut v = vec![
        format!("Mod that most likely crashed the game: {}", first.label),
        first.reason.text(),
    ];
    if list.len() > 1 {
        let rest: Vec<&str> = list[1..].iter().map(|c| c.label.as_str()).collect();
        v.push(format!("Other suspect mods: {}", rest.join(", ")));
    }
    v
}

/// The clues in the order of their reliability (see the top of the file).
pub fn find(mods: &[ModEntry], report: Option<&str>, log: &str) -> Vec<Culprit> {
    let mut out: Vec<Culprit> = Vec::new();
    let log_tail = last_lines(log, LOG_LINES);
    let mut texts: Vec<&str> = Vec::new();
    if let Some(r) = report {
        texts.push(r);
    }
    texts.push(&log_tail);

    for t in &texts {
        for id in suspects(t) {
            push(&mut out, mods, Who::Id(id), Reason::Suspect, false);
        }
    }
    for t in &texts {
        for (who, detail) in loader_failures(t) {
            push(&mut out, mods, who, Reason::Loader(detail), false);
        }
    }
    for t in &texts {
        for id in mixin_ids(t) {
            push(&mut out, mods, Who::Id(id), Reason::Mixin, true);
        }
    }
    // When the memory ran out, the mod that happened to ask for memory is not to blame.
    let out_of_memory = texts.iter().any(|t| t.contains("OutOfMemoryError"));
    if !out_of_memory {
        let trace = match report {
            Some(r) => r.to_string(),
            None => last_lines(log, TRACE_LINES),
        };
        for file in stack_mods(mods, &trace) {
            push(&mut out, mods, Who::File(file), Reason::Stack, true);
        }
    }
    out
}

fn describe_mod(m: &ModEntry) -> String {
    match &m.name {
        Some(n) => format!("{n} ({})", m.file),
        None => m.file.clone(),
    }
}

fn by_id<'a>(mods: &'a [ModEntry], id: &str) -> Option<&'a ModEntry> {
    mods.iter()
        .find(|m| m.id.as_deref().map_or(false, |x| x.eq_ignore_ascii_case(id)))
}

/// Adds a suspect unless it is already there. With `need_known` only mods that are really in the
/// mods folder are accepted (for clues that can be a coincidence).
fn push(out: &mut Vec<Culprit>, mods: &[ModEntry], who: Who, reason: Reason, need_known: bool) {
    if out.len() >= MAX {
        return;
    }
    let found = match &who {
        Who::Id(id) => by_id(mods, id),
        Who::File(f) => mods.iter().find(|m| m.file.eq_ignore_ascii_case(f)),
    };
    let (key, label) = match (found, &who) {
        (Some(m), _) => (m.file.to_lowercase(), describe_mod(m)),
        (None, _) if need_known => return,
        (None, Who::Id(id)) => {
            if IGNORED.contains(&id.to_ascii_lowercase().as_str()) {
                return;
            }
            (id.to_lowercase(), id.clone())
        }
        (None, Who::File(f)) => (f.to_lowercase(), f.clone()),
    };
    if out.iter().any(|c| c.key == key) {
        return;
    }
    out.push(Culprit { key, label, reason });
}

// ---------- reading the texts ----------

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect::<String>() + "…"
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

/// `Create (create), Version: 0.5` → `create`
fn id_in_parens(s: &str) -> Option<String> {
    let a = s.find('(')?;
    let b = s[a + 1..].find(')')? + a + 1;
    let id = s[a + 1..b].trim();
    valid_id(id).then(|| id.to_string())
}

/// Forge and NeoForge crash reports: `Suspected Mods:` followed by the indented list of mods.
fn suspects(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let Some(rest) = line.trim().strip_prefix("Suspected Mod") else {
            continue;
        };
        let Some((_, after)) = rest.split_once(':') else {
            continue;
        };
        let indent = line.len() - line.trim_start().len();
        let mut entries: Vec<&str> = Vec::new();
        if !after.trim().is_empty() {
            entries.push(after.trim());
        }
        for next in &lines[i + 1..] {
            let next_indent = next.len() - next.trim_start().len();
            if next.trim().is_empty() || next_indent <= indent {
                break;
            }
            entries.push(next.trim());
        }
        for e in entries {
            if e.eq_ignore_ascii_case("none") || e.contains("://") {
                continue;
            }
            if let Some(id) = id_in_parens(e) {
                out.push(id);
            }
        }
    }
    out
}

/// The mod loader's own messages about a mod that cannot be loaded:
/// - Fabric, Quilt: `Mod 'Name' (id) 1.0 requires version 2 of mod 'Other' (other), which is missing!`
/// - Forge, NeoForge: `Failure message: ...` and then `Mod file: /path/to/mod.jar`
/// - sections `-- MOD id --` of a crash report.
fn loader_failures(text: &str) -> Vec<(Who, Option<String>)> {
    const BAD: [&str; 5] = ["requires", "incompatible", "conflicts", "breaks", "depends on"];
    let mut out: Vec<(Who, Option<String>)> = Vec::new();
    let mut last_failure: Option<(usize, String)> = None;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim().replace('‘', "'").replace('’', "'");
        if let Some(rest) = strip_prefix_ci(&line, "failure message:") {
            let m = rest.trim();
            last_failure = (!m.is_empty()).then(|| (i, cut(m, 160)));
            continue;
        }
        if let Some(rest) = strip_prefix_ci(&line, "mod file:") {
            let name = rest
                .trim()
                .rsplit(|c: char| c == '/' || c == '\\')
                .next()
                .unwrap_or("");
            if name.to_ascii_lowercase().ends_with(".jar") {
                let detail = last_failure
                    .take()
                    .filter(|(n, _)| i - n <= 6)
                    .map(|(_, m)| m);
                out.push((Who::File(name.to_string()), detail));
            }
            continue;
        }
        if let Some(id) = line
            .strip_prefix("-- MOD ")
            .and_then(|r| r.strip_suffix(" --"))
        {
            let id = id.trim();
            if valid_id(id) {
                out.push((Who::Id(id.to_string()), None));
            }
            continue;
        }
        if let Some(a) = line.find("Mod '") {
            let rest = &line[a + 5..];
            let Some(b) = rest.find("' (") else {
                continue;
            };
            let after = &rest[b + 3..];
            let Some(c) = after.find(')') else {
                continue;
            };
            let id = after[..c].trim();
            let detail = after[c + 1..].trim();
            if valid_id(id) && BAD.iter().any(|w| detail.contains(w)) {
                out.push((Who::Id(id.to_string()), Some(cut(detail, 160))));
            }
        }
    }
    out
}

/// Mixin failures name the mod: `Mixin apply for mod sodium failed ...`, `... from mod sodium`.
fn mixin_ids(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines().filter(|l| l.contains("ixin")) {
        for needle in ["Mixin apply for mod ", " from mod "] {
            for (idx, _) in line.match_indices(needle) {
                let id: String = line[idx + needle.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || matches!(*c, '_' | '-' | '.'))
                    .collect();
                let id = id.trim_end_matches('.').to_string();
                if valid_id(&id) {
                    out.push(id);
                }
            }
        }
    }
    out
}

/// The files of the first mods (up to three) found in the stack trace, from the top.
fn stack_mods(mods: &[ModEntry], trace: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in trace
        .lines()
        .filter(|l| l.trim_start().starts_with("at "))
        .take(400)
    {
        if let Some(m) = resolve_frame(mods, line) {
            if !out.contains(&m.file) {
                out.push(m.file.clone());
            }
            if out.len() >= 3 {
                break;
            }
        }
    }
    out
}

/// Which mod a line of a stack trace belongs to, if any.
fn resolve_frame<'a>(mods: &'a [ModEntry], line: &str) -> Option<&'a ModEntry> {
    let rest = line.trim().strip_prefix("at ")?;

    // 1. the game log names the file at the end of the line: `~[sodium-0.5.jar%23123!/:?]`
    if let Some(i) = rest.rfind(".jar") {
        if let Some(s) = rest[..i].rfind('[') {
            let name = rest[s + 1..i + 4]
                .rsplit(|c: char| c == '/' || c == '\\')
                .next()
                .unwrap_or("");
            if let Some(m) = mods.iter().find(|m| m.file.eq_ignore_ascii_case(name)) {
                return Some(m);
            }
        }
    }

    // 2. Forge: `TRANSFORMER/create@0.5.1/com.simibubi...`
    if let Some(r) = rest.strip_prefix("TRANSFORMER/") {
        if let Some(id) = r.split('@').next() {
            if let Some(m) = by_id(mods, id) {
                return Some(m);
            }
        }
    }

    // 3. the folder of the class is found in exactly one mod file
    let head = rest.split('(').next().unwrap_or("");
    let head = head.rsplit('/').next().unwrap_or(head);
    let (class, method) = head.rsplit_once('.')?;
    if let Some((pkg, _)) = class.rsplit_once('.') {
        let dir = pkg.replace('.', "/");
        let own_game_code = ["net/minecraft", "com/mojang", "java/", "javax/", "jdk/", "sun/"]
            .iter()
            .any(|p| dir.starts_with(p));
        if !own_game_code {
            let mut it = mods.iter().filter(|m| m.packages.contains(&dir));
            if let (Some(a), None) = (it.next(), it.next()) {
                return Some(a);
            }
        }
    }

    // 4. a method that a Mixin added to a game class: `handler$zbi000$modid$onRender`
    let parts: Vec<&str> = method.split('$').collect();
    if parts.len() >= 3 && parts[1].len() == 6 && parts[1].starts_with('z') {
        for p in &parts[2..] {
            if let Some(m) = by_id(mods, p) {
                return Some(m);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(file: &str, id: &str, name: &str, pkgs: &[&str]) -> ModEntry {
        ModEntry {
            file: file.to_string(),
            id: Some(id.to_string()),
            name: Some(name.to_string()),
            packages: pkgs.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn mods() -> Vec<ModEntry> {
        vec![
            entry("sodium-0.5.8.jar", "sodium", "Sodium", &["me/jellysquid/mods/sodium/client"]),
            entry("create-1.20.1.jar", "create", "Create", &["com/simibubi/create/content"]),
            entry("a.jar", "liba", "Lib A", &["org/shared/lib"]),
            entry("b.jar", "libb", "Lib B", &["org/shared/lib"]),
        ]
    }

    #[test]
    fn forge_suspected_mods_are_read() {
        let report = "Details:\n\tMinecraft Version: 1.20.1\n\tSuspected Mods: \n\t\tCreate (create), Version: 0.5.1.f\n\t\t\tIssue tracker URL: https://x.org/a(b)\n\nOther:\n";
        assert_eq!(suspects(report), vec!["create".to_string()]);
        assert!(suspects("\tSuspected Mods: NONE\n").is_empty());
        assert_eq!(
            suspects("Suspected Mods: Sodium (sodium), Version: 1\n"),
            vec!["sodium".to_string()]
        );
    }

    #[test]
    fn fabric_loader_complaints_name_the_mod() {
        let log = "net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible\n\t - Mod 'Sodium Extra' (sodium-extra) 0.5.4 requires version 0.5.0 of mod 'Sodium' (sodium), which is missing!\n\t - Mod ‘Fine’ (fine) 1.0 is fine\n";
        let found = loader_failures(log);
        assert_eq!(found.len(), 1);
        match &found[0] {
            (Who::Id(id), Some(d)) => {
                assert_eq!(id, "sodium-extra");
                assert!(d.contains("requires version 0.5.0"));
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn forge_mod_file_with_the_failure_message() {
        let log = "Failure message: Create (create) has failed to load correctly\n\tMod file: C:\\Games\\mods\\create-1.20.1.jar\n";
        let found = loader_failures(log);
        assert_eq!(found.len(), 1);
        match &found[0] {
            (Who::File(f), Some(d)) => {
                assert_eq!(f, "create-1.20.1.jar");
                assert!(d.contains("failed to load"));
            }
            other => panic!("unexpected: {other:?}"),
        }
        // a failure message that is far away is not attached
        let far = "Failure message: old\n1\n2\n3\n4\n5\n6\n7\nMod file: /m/x.jar\n";
        assert!(matches!(&loader_failures(far)[0], (Who::File(_), None)));
    }

    #[test]
    fn mod_sections_of_a_crash_report() {
        let found = loader_failures("-- MOD create --\nDetails:\n");
        assert!(matches!(&found[0], (Who::Id(id), None) if id == "create"));
    }

    #[test]
    fn mixin_failures_name_the_mod() {
        let log = "[FATAL] Mixin apply for mod sodium failed sodium.mixins.json:core.Foo from mod sodium -> net.minecraft.client.X: boom\nLoading mod from mod folder\n";
        let ids = mixin_ids(log);
        assert!(ids.iter().all(|i| i == "sodium"), "{ids:?}");
        assert!(!ids.is_empty());
    }

    #[test]
    fn frames_are_matched_to_mods() {
        let m = mods();
        // the game log names the file
        let f1 = "\tat net.minecraft.client.Foo.bar(Foo.java:1) ~[create-1.20.1.jar%23245!/:0.5.1]";
        assert_eq!(resolve_frame(&m, f1).unwrap().file, "create-1.20.1.jar");
        // Forge transformer
        let f2 = "\tat TRANSFORMER/create@0.5.1/net.minecraft.Foo.bar(Foo.java:1)";
        assert_eq!(resolve_frame(&m, f2).unwrap().file, "create-1.20.1.jar");
        // the folder of the class
        let f3 = "\tat me.jellysquid.mods.sodium.client.Render.draw(Render.java:55)";
        assert_eq!(resolve_frame(&m, f3).unwrap().file, "sodium-0.5.8.jar");
        // a folder that two files have is not a proof
        let f4 = "\tat org.shared.lib.Util.run(Util.java:5)";
        assert!(resolve_frame(&m, f4).is_none());
        // a Mixin handler with the id of the mod in its name
        let f5 = "\tat net.minecraft.client.Minecraft.handler$zbi000$sodium$onTick(Minecraft.java:9)";
        assert_eq!(resolve_frame(&m, f5).unwrap().file, "sodium-0.5.8.jar");
        // the game itself and lambdas are nobody's fault
        let f6 = "\tat net.minecraft.client.Minecraft.lambda$run$sodium$0(Minecraft.java:9)";
        assert!(resolve_frame(&m, f6).is_none());
        let f7 = "\tat java.base/java.lang.Thread.run(Thread.java:840)";
        assert!(resolve_frame(&m, f7).is_none());
        assert!(resolve_frame(&m, "not a frame").is_none());
    }

    #[test]
    fn the_first_mod_of_the_trace_is_found() {
        let trace = "java.lang.NullPointerException\n\tat net.minecraft.A.b(A.java:1)\n\tat com.simibubi.create.content.Gear.spin(Gear.java:3)\n\tat me.jellysquid.mods.sodium.client.R.d(R.java:4)\n";
        let files = stack_mods(&mods(), trace);
        assert_eq!(files, vec!["create-1.20.1.jar".to_string(), "sodium-0.5.8.jar".to_string()]);
    }

    #[test]
    fn explicit_clues_come_before_the_stack_trace() {
        let report = "java.lang.Error\n\tat me.jellysquid.mods.sodium.client.R.d(R.java:4)\n\tSuspected Mods: \n\t\tCreate (create), Version: 1\n";
        let list = find(&mods(), Some(report), "");
        assert_eq!(list[0].label, "Create (create-1.20.1.jar)");
        assert_eq!(list[0].reason, Reason::Suspect);
        assert_eq!(list[1].label, "Sodium (sodium-0.5.8.jar)");
        assert_eq!(list[1].reason, Reason::Stack);
    }

    #[test]
    fn a_mod_is_listed_once_and_the_list_is_short() {
        let log = "Mixin apply for mod sodium failed x from mod sodium\n\tat me.jellysquid.mods.sodium.client.R.d(R.java:4)\n";
        let list = find(&mods(), None, log);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].reason, Reason::Mixin);
        let mut many = String::new();
        for i in 0..10 {
            many.push_str(&format!("Mod 'M{i}' (m{i}) 1 requires something\n"));
        }
        assert_eq!(find(&mods(), None, &many).len(), MAX);
    }

    #[test]
    fn out_of_memory_does_not_blame_a_mod_by_the_stack() {
        let log = "java.lang.OutOfMemoryError: Java heap space\n\tat me.jellysquid.mods.sodium.client.R.d(R.java:4)\n";
        assert!(find(&mods(), None, log).is_empty());
    }

    #[test]
    fn nothing_found_is_an_empty_answer() {
        assert!(find(&mods(), None, "all fine\n").is_empty());
        assert!(describe(&[]).is_empty());
    }

    #[test]
    fn game_and_loader_ids_are_not_blamed() {
        let log = "Mod 'Fabric Loader' (fabricloader) 0.15 requires something\n";
        assert!(find(&mods(), None, log).is_empty());
    }

    #[test]
    fn description_lines() {
        let list = vec![
            Culprit { key: "a".into(), label: "Sodium (s.jar)".into(), reason: Reason::Mixin },
            Culprit { key: "b".into(), label: "Create (c.jar)".into(), reason: Reason::Stack },
            Culprit { key: "c".into(), label: "Iris (i.jar)".into(), reason: Reason::Stack },
        ];
        let d = describe(&list);
        assert_eq!(d.len(), 3);
        assert_eq!(d[0], "Mod that most likely crashed the game: Sodium (s.jar)");
        assert_eq!(d[1], "A Mixin of this mod failed to apply.");
        assert_eq!(d[2], "Other suspect mods: Create (c.jar), Iris (i.jar)");
        assert_eq!(
            Reason::Loader(Some("x".into())).text(),
            "The mod loader reports a problem with this mod: x"
        );
    }

    #[test]
    fn a_real_crash_folder_is_analyzed() {
        use std::io::Write;
        let game = std::env::temp_dir().join(format!("ferrum-test-crash-{}", std::process::id()));
        let _ = fs::remove_dir_all(&game);
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::create_dir_all(game.join("crash-reports")).unwrap();
        let mut w = zip::ZipWriter::new(fs::File::create(game.join("mods").join("demo-1.0.jar")).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        w.start_file("fabric.mod.json", o.clone()).unwrap();
        w.write_all(br#"{"id":"demo","name":"Demo Mod"}"#).unwrap();
        w.start_file("me/author/demo/Main.class", o.clone()).unwrap();
        w.write_all(b"x").unwrap();
        w.finish().unwrap();
        fs::write(
            game.join("crash-reports").join("crash-2026-01-01_00.00.00-client.txt"),
            "java.lang.IllegalStateException\n\tat me.author.demo.Main.tick(Main.java:7)\n",
        )
        .unwrap();
        let started = SystemTime::now() - std::time::Duration::from_secs(60);
        let list = analyze(&game, "", started);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].label, "Demo Mod (demo-1.0.jar)");
        assert_eq!(list[0].reason, Reason::Stack);
        let _ = fs::remove_dir_all(&game);
    }
}
