use crate::anim;
use crate::avatar;
use crate::config::*;
use crate::i18n::{self, tr, tr_dyn};
use crate::custom;
use crate::export;
use crate::import;
use crate::fonts;
use crate::shared;
use crate::shots;
use crate::skin;
use crate::launch;
use crate::minecraft::{self, McVersion};
use crate::icons;
use crate::msauth;
use crate::modupdate;
use crate::mods::{self, InstalledMod, ModHit};
use crate::net::{self, Progress, ProgressState, Slot};
use crate::terms;
use crate::theme;
use crate::updates;
use crate::util::{fmt_num, fmt_playtime, open_path, open_url, total_ram_mb};
use eframe::egui::{
    self, vec2, Align, Align2, Color32, FontId, Frame, Layout, Margin, RichText, Sense, Stroke,
    TextEdit,
};
use reqwest::blocking::Client;
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Instances,
    Mods,
    Shared,
    Screenshots,
    Accounts,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum CustomKind {
    Background,
    Icon,
    Skin,
    Avatar,
}

struct ImportState {
    path: String,
    info: Option<Result<import::PackInfo, String>>,
    busy: bool,
    done: Option<(bool, String, Vec<String>)>,
}

struct ExportState {
    inst: Instance,
    name: String,
    version: String,
    embed_unknown: bool,
    include_configs: bool,
    busy: bool,
    done: Option<(bool, String, Vec<String>, Option<std::path::PathBuf>)>,
}

#[derive(Clone)]
struct InstanceForm {
    editing: Option<String>,
    name: String,
    mc: String,
    loader: Loader,
    loader_ver: String,
    custom_ram: bool,
    ram_mb: u32,
    jvm: String,
    snapshots: bool,
    auto_perf: bool,
    shared_mods: bool,
}

/// Screenshots on one page of the gallery, the size of a picture in the grid and in the big view.
const SHOTS_PER_PAGE: usize = 12;
const SHOT_THUMB: u32 = 320;
const SHOT_BIG: u32 = 1600;
const SHOT_CELL: egui::Vec2 = egui::vec2(232.0, 131.0);

pub struct App {
    cfg: Config,
    http: Client,
    tab: Tab,
    dirty: bool,
    msg: String,
    sys_ram_mb: u32,
    applied: (Color32, usize, u32),
    applied_zoom: f32,

    // Minecraft versions
    versions: Vec<McVersion>,
    versions_slot: Slot<Result<Vec<McVersion>, String>>,
    versions_loading: bool,

    // launch
    progress: Option<Progress>,
    prev_running: bool,

    // instances
    form: Option<InstanceForm>,
    confirm_delete: Option<String>,

    // mods
    mod_query: String,
    mod_results: Vec<ModHit>,
    mod_search_slot: Slot<Result<Vec<ModHit>, String>>,
    mod_msg_slot: Slot<String>,
    mod_busy: bool,
    mod_msg: String,
    installed: Vec<InstalledMod>,
    installed_for: Option<String>,

    // accounts
    nick: String,

    // icon and terms
    icon: egui::TextureHandle,
    terms_checked: bool,

    // custom images
    bg_tex: Option<egui::TextureHandle>,
    bg_player: Option<anim::Player>,
    bg_slot: Slot<Option<anim::Anim>>,
    avatar_players: std::collections::HashMap<String, anim::Player>,
    applied_font: String,
    bg_path_input: String,
    icon_path_input: String,
    custom_msg: Option<(bool, String)>,
    pending_drop: Option<std::path::PathBuf>,

    // modpack import
    import: Option<ImportState>,
    import_progress: Option<Progress>,
    import_slot: Slot<Result<(Instance, Vec<String>), String>>,

    // modpack export
    export: Option<ExportState>,
    export_progress: Option<Progress>,
    export_slot: Slot<Result<export::ExportResult, String>>,

    // play time
    running_inst: Option<String>,
    counted_secs: u64,

    // skins
    faces: std::collections::HashMap<String, egui::TextureHandle>,
    avatar_tex: std::collections::HashMap<&'static str, egui::TextureHandle>,
    avatar_edit: Option<String>,
    mod_icons: std::collections::HashMap<String, egui::TextureHandle>,
    mod_icon_requested: std::collections::HashSet<String>,
    icon_inbox: icons::IconInbox,
    ms_login: Option<msauth::LoginHandle>,
    ms_msg: Option<(bool, String)>,
    content_kind: mods::Kind,
    mod_updates: Vec<modupdate::Update>,
    mod_update_slot: Slot<Result<Vec<modupdate::Update>, String>>,
    mod_update_busy: bool,
    mod_update_msg: String,
    update_slot: Slot<Result<updates::Release, String>>,
    update_info: Option<updates::Release>,
    update_msg: Option<(bool, String)>,
    update_manual: bool,
    update_checking: bool,
    update_dismissed: bool,
    skin_edit: Option<String>,
    skin_path_input: String,
    skin_msg: Option<(bool, String)>,
    own_avatars: std::collections::HashMap<String, egui::TextureHandle>,
    avatar_path_input: String,
    avatar_msg: Option<(bool, String)>,
    title_edit: Option<String>,
    title_input: String,

    // shared mods
    shared_tab: Loader,
    shared_query: String,
    shared_results: Vec<ModHit>,
    shared_slot: Slot<Result<Vec<ModHit>, String>>,
    shared_busy: bool,
    shared_msg: String,

    // screenshots
    shots: Vec<shots::Shot>,
    shots_for: Option<String>,
    shot_page: usize,
    shot_open: Option<String>,
    shot_confirm: Option<String>,
    shot_msg: String,
    shot_tex: std::collections::HashMap<String, egui::TextureHandle>,
    shot_requested: std::collections::HashSet<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut cfg = Config::load();
        cfg.purge_expired();
        cfg.save();
        i18n::set(cfg.settings.language);
        let http = net::http_client();
        theme::set_palette(cfg.settings.palette);
        theme::set_radius(cfg.settings.radius);
        let accent0 = accent_of(&cfg.settings);
        theme::apply(&cc.egui_ctx, accent0);
        cc.egui_ctx.set_zoom_factor(cfg.settings.ui_scale);
        fonts::apply(&cc.egui_ctx, &cfg.settings.font);
        let applied_font = cfg.settings.font.clone();

        let versions_slot: Slot<Result<Vec<McVersion>, String>> = Slot::new();
        {
            let (h, s) = (http.clone(), versions_slot.clone());
            let s2 = s.clone();
            net::spawn_guarded(
                move |m| s2.put(Err(m)),
                move || s.put(minecraft::fetch_versions(&h).map_err(|e| format!("{e:#}"))),
            );
        }
        let applied = (accent0, cfg.settings.palette, cfg.settings.radius);
        let applied_zoom = cfg.settings.ui_scale;
        let icon = cc.egui_ctx.load_texture(
            "app-icon",
            egui::ColorImage::from_rgba_unmultiplied(
                [128, 128],
                include_bytes!("../assets/icon_128.rgba"),
            ),
            egui::TextureOptions::LINEAR,
        );
        let mut app = App {
            cfg,
            http,
            tab: Tab::Instances,
            dirty: false,
            msg: String::new(),
            sys_ram_mb: total_ram_mb(),
            applied,
            applied_zoom,
            versions: vec![],
            versions_slot,
            versions_loading: true,
            progress: None,
            prev_running: false,
            form: None,
            confirm_delete: None,
            mod_query: String::new(),
            mod_results: vec![],
            mod_search_slot: Slot::new(),
            mod_msg_slot: Slot::new(),
            mod_busy: false,
            mod_msg: String::new(),
            installed: vec![],
            installed_for: None,
            nick: String::new(),
            icon,
            terms_checked: false,
            bg_tex: None,
            bg_player: None,
            bg_slot: Slot::new(),
            avatar_players: std::collections::HashMap::new(),
            applied_font,
            bg_path_input: String::new(),
            icon_path_input: String::new(),
            custom_msg: None,
            pending_drop: None,
            import: None,
            import_progress: None,
            import_slot: Slot::new(),
            export: None,
            export_progress: None,
            export_slot: Slot::new(),
            faces: std::collections::HashMap::new(),
            avatar_tex: avatar::PRESETS
                .iter()
                .map(|p| {
                    let t = cc.egui_ctx.load_texture(
                        format!("avatar-{}", p.id),
                        p.image(),
                        egui::TextureOptions::NEAREST,
                    );
                    (p.id, t)
                })
                .collect(),
            avatar_edit: None,
            mod_icons: std::collections::HashMap::new(),
            mod_icon_requested: std::collections::HashSet::new(),
            icon_inbox: icons::IconInbox::new(),
            ms_login: None,
            ms_msg: None,
            content_kind: mods::Kind::Mod,
            mod_updates: Vec::new(),
            mod_update_slot: Slot::new(),
            mod_update_busy: false,
            mod_update_msg: String::new(),
            update_slot: Slot::new(),
            update_info: None,
            update_msg: None,
            update_manual: false,
            update_checking: false,
            update_dismissed: false,
            skin_edit: None,
            skin_path_input: String::new(),
            skin_msg: None,
            own_avatars: std::collections::HashMap::new(),
            avatar_path_input: String::new(),
            avatar_msg: None,
            title_edit: None,
            title_input: String::new(),
            shared_tab: Loader::Forge,
            shared_query: String::new(),
            shared_results: Vec::new(),
            shared_slot: Slot::new(),
            shared_busy: false,
            shared_msg: String::new(),
            shots: Vec::new(),
            shots_for: None,
            shot_page: 0,
            shot_open: None,
            shot_confirm: None,
            shot_msg: String::new(),
            shot_tex: std::collections::HashMap::new(),
            shot_requested: std::collections::HashSet::new(),
            running_inst: None,
            counted_secs: 0,
        };
        let uuids: Vec<String> = app.cfg.accounts.iter().map(|a| a.uuid.clone()).collect();
        for u in uuids {
            app.reload_face(&cc.egui_ctx, &u);
            app.reload_own_avatar(&cc.egui_ctx, &u);
        }
        if app.cfg.settings.has_icon {
            app.reload_icon(&cc.egui_ctx);
        }
        if app.cfg.settings.has_bg {
            app.reload_bg(&cc.egui_ctx);
        }
        if app.cfg.settings.check_updates {
            app.start_launcher_update_check(false);
        }
        app
    }

    // ---------- custom images ----------

    fn reload_icon(&mut self, ctx: &egui::Context) {
        let custom_on = self.cfg.settings.has_icon;
        let img = (if custom_on { custom::load_icon(128) } else { None }).unwrap_or_else(|| {
            egui::ColorImage::from_rgba_unmultiplied([128, 128], include_bytes!("../assets/icon_128.rgba"))
        });
        self.icon = ctx.load_texture("app-icon", img, egui::TextureOptions::LINEAR);
        let data = (if custom_on { custom::icon_data() } else { None }).unwrap_or_else(|| egui::IconData {
            rgba: include_bytes!("../assets/icon_256.rgba").to_vec(),
            width: 256,
            height: 256,
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(std::sync::Arc::new(data))));
    }

    fn reload_bg(&mut self, ctx: &egui::Context) {
        self.bg_player = None;
        self.bg_tex = None;
        if !self.cfg.settings.has_bg {
            return;
        }
        if custom::bg_is_gif() {
            // decoding the frames takes a moment: it runs in the background and the picture
            // appears when it is ready
            let slot = self.bg_slot.clone();
            let slot2 = slot.clone();
            net::spawn_guarded(move |_| slot2.put(None), move || slot.put(custom::load_bg_gif()));
        } else {
            self.bg_tex = custom::load_bg()
                .map(|img| ctx.load_texture("app-bg", img, egui::TextureOptions::LINEAR));
        }
    }

    /// Moves the animated pictures (GIF avatars and background) to their next frame when it is due.
    fn tick_animations(&mut self, ctx: &egui::Context) {
        if self.avatar_players.is_empty() && self.bg_player.is_none() {
            return;
        }
        // nothing moves in a window that is not in focus: this saves the processor
        if ctx.input(|i| i.viewport().focused) == Some(false) {
            return;
        }
        let now = std::time::Instant::now();
        let mut wait: Option<std::time::Duration> = None;
        for (uuid, p) in self.avatar_players.iter_mut() {
            if p.tick(now) {
                if let Some(t) = self.own_avatars.get_mut(uuid) {
                    t.set(egui::ImageData::Color(p.frame()), egui::TextureOptions::LINEAR);
                }
            }
            wait = earliest(wait, p.wait(now));
        }
        if let Some(p) = self.bg_player.as_mut() {
            if p.tick(now) {
                if let Some(t) = self.bg_tex.as_mut() {
                    t.set(egui::ImageData::Color(p.frame()), egui::TextureOptions::LINEAR);
                }
            }
            wait = earliest(wait, p.wait(now));
        }
        if let Some(w) = wait {
            ctx.request_repaint_after(w);
        }
    }

    fn set_custom(&mut self, ctx: &egui::Context, kind: CustomKind, path: &str) {
        let p = Path::new(path.trim().trim_matches('"'));
        match kind {
            CustomKind::Background => match custom::set_background(p) {
                Ok(()) => {
                    self.cfg.settings.has_bg = true;
                    self.reload_bg(ctx);
                    self.custom_msg = Some((true, tr("Background applied").to_string()));
                    self.dirty = true;
                }
                Err(e) => self.custom_msg = Some((false, format!("{e:#}"))),
            },
            CustomKind::Icon => match custom::set_icon(p) {
                Ok(()) => {
                    self.cfg.settings.has_icon = true;
                    self.reload_icon(ctx);
                    self.custom_msg = Some((true, tr("Icon applied").to_string()));
                    self.dirty = true;
                }
                Err(e) => self.custom_msg = Some((false, format!("{e:#}"))),
            },
            CustomKind::Skin => {
                let Some(uuid) = self.cfg.selected_account.clone() else {
                    self.custom_msg = Some((false, tr("Create and select an account first").to_string()));
                    return;
                };
                if self.cfg.accounts.iter().any(|a| a.uuid == uuid && a.microsoft) {
                    self.custom_msg = Some((
                        false,
                        tr("The skin of a Microsoft account is changed on minecraft.net").to_string(),
                    ));
                    return;
                }
                self.skin_path_input = path.to_string();
                self.apply_skin(ctx, &uuid, false);
                self.skin_edit = Some(uuid);
                self.tab = Tab::Accounts;
            }
            CustomKind::Avatar => {
                let Some(uuid) = self.cfg.selected_account.clone() else {
                    self.custom_msg = Some((false, tr("Create and select an account first").to_string()));
                    return;
                };
                self.avatar_path_input = path.to_string();
                self.apply_avatar(ctx, &uuid, false);
                self.avatar_edit = Some(uuid);
                self.tab = Tab::Accounts;
            }
        }
    }

    fn clear_custom(&mut self, ctx: &egui::Context, kind: CustomKind) {
        match kind {
            CustomKind::Background => {
                custom::remove_background();
                self.cfg.settings.has_bg = false;
                self.reload_bg(ctx);
                self.custom_msg = Some((true, tr("Background removed").to_string()));
            }
            CustomKind::Icon => {
                custom::remove_icon();
                self.cfg.settings.has_icon = false;
                self.reload_icon(ctx);
                self.custom_msg = Some((true, tr("Default icon restored").to_string()));
            }
            CustomKind::Skin | CustomKind::Avatar => {}
        }
        self.dirty = true;
    }

    fn drop_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.pending_drop.clone() else {
            return;
        };
        let accent = self.accent();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut choice: Option<Option<CustomKind>> = None;
        egui::Window::new(tr("What should be done with the image?"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(RichText::new(name).size(16.0));
                ui.label(muted(tr("Background: up to 10 MB, from 800×450 px. Icon: up to 5 MB, strictly square, from 128×128 px.")));
                ui.horizontal(|ui| {
                    if accent_btn(ui, tr("Use as background"), accent).clicked() {
                        choice = Some(Some(CustomKind::Background));
                    }
                    if ui.button(tr("Use as icon")).clicked() {
                        choice = Some(Some(CustomKind::Icon));
                    }
                    if ui.button(tr("Use as skin")).clicked() {
                        choice = Some(Some(CustomKind::Skin));
                    }
                    if ui.button(tr("Use as account avatar")).clicked() {
                        choice = Some(Some(CustomKind::Avatar));
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        choice = Some(None);
                    }
                });
            });
        if let Some(c) = choice {
            self.pending_drop = None;
            if let Some(kind) = c {
                self.set_custom(ctx, kind, &path.to_string_lossy());
            }
        }
    }

    // ---------- modpack export ----------

    fn open_export(&mut self, inst: Instance) {
        self.export = Some(ExportState {
            name: inst.name.clone(),
            version: "1.0.0".to_string(),
            inst,
            embed_unknown: false,
            include_configs: true,
            busy: false,
            done: None,
        });
    }

    fn start_export(&mut self) {
        let Some(st) = &mut self.export else {
            return;
        };
        st.busy = true;
        st.done = None;
        let inst = st.inst.clone();
        let opts = export::ExportOpts {
            name: st.name.trim().to_string(),
            version: st.version.trim().to_string(),
            embed_unknown: st.embed_unknown,
            include_configs: st.include_configs,
        };
        let progress = Progress::new();
        self.export_progress = Some(progress.clone());
        let http = self.http.clone();
        let slot = self.export_slot.clone();
        let (slot2, progress2) = (slot.clone(), progress.clone());
        net::spawn_guarded(
            move |m| {
                progress2.finish("");
                slot2.put(Err(m));
            },
            move || {
                let r = export::run(&http, &inst, &opts, &progress).map_err(|e| format!("{e:#}"));
                progress.finish("");
                slot.put(r);
            },
        );
    }

    fn export_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.export.take() else {
            return;
        };
        let accent = self.accent();
        let snap = self.export_progress.as_ref().map(|p| p.snapshot());
        let (mut start, mut close, mut open) = (false, false, false);
        egui::Window::new(tr("Export modpack"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.label(muted(
                    tr("Creates a .mrpack file. You can send it to a friend or import it into another launcher."),
                ));
                egui::Grid::new("export_grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(tr("Name"));
                        ui.add(TextEdit::singleline(&mut st.name).desired_width(320.0));
                        ui.end_row();
                        ui.label(tr("Modpack version"));
                        ui.add(TextEdit::singleline(&mut st.version).desired_width(120.0));
                        ui.end_row();
                    });
                ui.checkbox(
                    &mut st.include_configs,
                    tr("Include settings: config, resource packs, shaders, options.txt"),
                );
                ui.checkbox(&mut st.embed_unknown, tr("Put mods that are not on Modrinth into the archive"));
                ui.label(muted(
                    tr("Worlds, logs and screenshots are not included. Mods from the last option are distributed together with the file: make sure their license allows it."),
                ));
                if st.busy {
                    match &snap {
                        Some(s) => {
                            ui.label(tr_dyn(&s.label));
                            if s.total > 0 {
                                ui.add(
                                    egui::ProgressBar::new(s.done as f32 / s.total as f32)
                                        .desired_width(420.0)
                                        .fill(accent)
                                        .show_percentage(),
                                );
                            }
                        }
                        None => {
                            ui.label(tr("Preparing…"));
                        }
                    }
                }
                if let Some((ok, msg, warns, path)) = &st.done {
                    ui.label(RichText::new(tr_dyn(msg)).color(if *ok { accent } else { theme::DANGER }));
                    if let Some(p) = path {
                        ui.label(muted(p.display().to_string()));
                    }
                    if !warns.is_empty() {
                        egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                            for w in warns {
                                ui.label(muted(tr_dyn(w.as_str())));
                            }
                        });
                    }
                }
                let has_file = st.done.as_ref().map_or(false, |d| d.3.is_some());
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(!st.busy, |ui| {
                        if accent_btn(ui, tr("Export"), accent).clicked() {
                            start = true;
                        }
                    });
                    if has_file && ui.button(tr("Open folder")).clicked() {
                        open = true;
                    }
                    if ui.button(tr("Close")).clicked() {
                        close = true;
                    }
                });
            });
        if open {
            open_path(&export::exports_dir());
        }
        if close {
            return;
        }
        self.export = Some(st);
        if start {
            self.start_export();
        }
    }

    // ---------- skins and avatars ----------

    /// The picture shown for an account: the chosen preset avatar, else the face of its skin.
    fn face_of(&self, a: &Account) -> Option<egui::TextureId> {
        let own = if a.avatar.as_deref() == Some(avatar::CUSTOM_ID) {
            self.own_avatars.get(&a.uuid)
        } else {
            None
        };
        own.or_else(|| a.avatar.as_deref().and_then(|id| self.avatar_tex.get(id)))
            .or_else(|| self.faces.get(&a.uuid))
            .map(|t| t.id())
    }

    /// (Re)loads the picture that the person chose for an account, or forgets it if the file is gone.
    fn reload_own_avatar(&mut self, ctx: &egui::Context, uuid: &str) {
        self.avatar_players.remove(uuid);
        match avatar::load_custom(uuid) {
            Some(a) => {
                let t = ctx.load_texture(
                    format!("own-avatar-{uuid}"),
                    egui::ImageData::Color(a.frames[0].clone()),
                    egui::TextureOptions::LINEAR,
                );
                self.own_avatars.insert(uuid.to_string(), t);
                if a.is_animated() {
                    self.avatar_players.insert(uuid.to_string(), anim::Player::new(a));
                }
            }
            None => {
                self.own_avatars.remove(uuid);
            }
        }
    }

    /// Takes the picture from `avatar_path_input` for the account (or removes the picture).
    fn apply_avatar(&mut self, ctx: &egui::Context, uuid: &str, remove: bool) {
        if remove {
            avatar::remove_custom(uuid);
            self.reload_own_avatar(ctx, uuid);
            if let Some(a) = self.cfg.accounts.iter_mut().find(|a| a.uuid == uuid) {
                if a.avatar.as_deref() == Some(avatar::CUSTOM_ID) {
                    a.avatar = None;
                }
            }
            self.avatar_msg = Some((true, tr("Picture removed").to_string()));
            self.dirty = true;
            return;
        }
        let p = self.avatar_path_input.clone();
        match avatar::set_custom(uuid, Path::new(p.trim().trim_matches('"'))) {
            Ok(()) => {
                self.reload_own_avatar(ctx, uuid);
                if let Some(a) = self.cfg.accounts.iter_mut().find(|a| a.uuid == uuid) {
                    a.avatar = Some(avatar::CUSTOM_ID.to_string());
                }
                self.avatar_msg = Some((true, tr("Avatar applied").to_string()));
                self.dirty = true;
            }
            Err(e) => self.avatar_msg = Some((false, format!("{e:#}"))),
        }
    }

    fn reload_face(&mut self, ctx: &egui::Context, uuid: &str) {
        match skin::load_face(uuid) {
            Some(img) => {
                let t = ctx.load_texture(format!("face-{uuid}"), img, egui::TextureOptions::NEAREST);
                self.faces.insert(uuid.to_string(), t);
            }
            None => {
                self.faces.remove(uuid);
            }
        }
    }

    fn apply_skin(&mut self, ctx: &egui::Context, uuid: &str, remove: bool) {
        if remove {
            skin::remove(uuid);
            self.reload_face(ctx, uuid);
            self.skin_msg = Some((true, tr("Skin removed").to_string()));
            return;
        }
        let p = self.skin_path_input.clone();
        match skin::set(uuid, Path::new(p.trim().trim_matches('"'))) {
            Ok(()) => {
                self.reload_face(ctx, uuid);
                self.skin_msg = Some((
                    true,
                    tr("Skin applied. It will appear in the game the next time you launch an instance with a mod loader").to_string(),
                ));
            }
            Err(e) => self.skin_msg = Some((false, format!("{e:#}"))),
        }
    }

    // ---------- modpack import ----------

    fn open_import(&mut self, path: String) {
        let info = if path.trim().is_empty() {
            None
        } else {
            Some(import::inspect(Path::new(path.trim().trim_matches('"'))).map_err(|e| format!("{e:#}")))
        };
        self.import = Some(ImportState { path, info, busy: false, done: None });
        self.tab = Tab::Instances;
    }

    fn start_import(&mut self) {
        let Some(st) = &mut self.import else {
            return;
        };
        st.busy = true;
        st.done = None;
        let path = std::path::PathBuf::from(st.path.trim().trim_matches('"'));
        let progress = Progress::new();
        self.import_progress = Some(progress.clone());
        let http = self.http.clone();
        let key = mods::curseforge_key(&self.cfg.settings.curseforge_key);
        let slot = self.import_slot.clone();
        let (slot2, progress2) = (slot.clone(), progress.clone());
        net::spawn_guarded(
            move |m| {
                progress2.finish("");
                slot2.put(Err(m));
            },
            move || {
                let r = import::run(&http, &path, &key, &progress).map_err(|e| format!("{e:#}"));
                progress.finish("");
                slot.put(r);
            },
        );
    }

    fn import_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.import.take() else {
            return;
        };
        let accent = self.accent();
        let snap = self.import_progress.as_ref().map(|p| p.snapshot());
        let cf_missing = mods::curseforge_key(&self.cfg.settings.curseforge_key).is_empty();
        let (mut check, mut start, mut close) = (false, false, false);
        egui::Window::new(tr("Import modpack"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(580.0)
            .show(ctx, |ui| {
                ui.label(muted(
                    tr("Modrinth (.mrpack) and CurseForge (.zip) modpacks. You can drag the file right into the launcher window."),
                ));
                ui.horizontal(|ui| {
                    let te = ui.add(
                        TextEdit::singleline(&mut st.path)
                            .hint_text(tr("Path to the modpack file"))
                            .desired_width(400.0),
                    );
                    if ui.button(tr("Check")).clicked()
                        || (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        check = true;
                    }
                });
                let mut can_start = false;
                match &st.info {
                    Some(Ok(i)) => {
                        card_frame(false, accent).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(&i.name).size(17.0).color(theme::text()));
                            let l = if i.loader == Loader::Vanilla {
                                "Vanilla".to_string()
                            } else if i.loader_version.is_empty() {
                                i.loader.label().to_string()
                            } else {
                                format!("{} {}", i.loader.label(), i.loader_version)
                            };
                            ui.label(muted(format!("Minecraft {}  •  {}", i.mc_version, l)));
                            ui.label(muted(tr_dyn(&format!(
                                "Files to download: {}  •  format: {}",
                                i.files,
                                if i.kind == import::PackKind::Mrpack { "Modrinth" } else { "CurseForge" }
                            ))));
                        });
                        let blocked = i.kind == import::PackKind::CurseForge && cf_missing;
                        if blocked {
                            ui.label(
                                RichText::new(tr("CurseForge modpacks need an API key (Settings → Mods)."))
                                    .color(theme::WARN),
                            );
                        }
                        can_start = !blocked && !st.busy && st.done.as_ref().map_or(true, |d| !d.0);
                    }
                    Some(Err(e)) => {
                        ui.label(RichText::new(tr_dyn(e)).color(theme::DANGER));
                    }
                    None => {}
                }
                if st.busy {
                    match &snap {
                        Some(s) => {
                            ui.label(tr_dyn(&s.label));
                            if s.total > 0 {
                                ui.add(
                                    egui::ProgressBar::new(s.done as f32 / s.total as f32)
                                        .desired_width(420.0)
                                        .fill(accent)
                                        .show_percentage(),
                                );
                            }
                        }
                        None => {
                            ui.label(tr("Preparing…"));
                        }
                    }
                }
                if let Some((ok, msg, warns)) = &st.done {
                    ui.label(RichText::new(tr_dyn(msg)).color(if *ok { accent } else { theme::DANGER }));
                    if !warns.is_empty() {
                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            for w in warns {
                                ui.label(muted(tr_dyn(w.as_str())));
                            }
                        });
                    }
                }
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(can_start, |ui| {
                        if accent_btn(ui, tr("Import"), accent).clicked() {
                            start = true;
                        }
                    });
                    if ui.button(tr("Close")).clicked() {
                        close = true;
                    }
                });
            });
        if check {
            st.info = Some(
                import::inspect(Path::new(st.path.trim().trim_matches('"'))).map_err(|e| format!("{e:#}")),
            );
            st.done = None;
        }
        if close {
            return;
        }
        self.import = Some(st);
        if start {
            self.start_import();
        }
    }

    // ---------- play time ----------

    fn add_playtime(&mut self, id: &str, secs: u64) {
        if secs == 0 {
            return;
        }
        if let Some(i) = self.cfg.instances.iter_mut().find(|i| i.id == id) {
            i.playtime_secs = i.playtime_secs.saturating_add(secs);
            self.dirty = true;
        }
    }

    /// The instance is being launched or the game is running in it.
    fn is_busy_with(&self, id: &str) -> bool {
        let busy = self.progress.as_ref().map_or(false, |p| {
            let s = p.snapshot();
            s.busy || s.running
        });
        busy && self.running_inst.as_deref() == Some(id)
    }

    fn accent(&self) -> Color32 {
        accent_of(&self.cfg.settings)
    }

    fn selected_instance(&self) -> Option<&Instance> {
        let id = self.cfg.selected_instance.as_ref()?;
        self.cfg.instances.iter().find(|i| &i.id == id)
    }

    fn selected_account(&self) -> Option<&Account> {
        let id = self.cfg.selected_account.as_ref()?;
        self.cfg.accounts.iter().find(|a| &a.uuid == id)
    }

    // ---------- background results ----------

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(h) = self.ms_login.clone() {
            match h.state() {
                msauth::LoginState::Done { name, uuid } => {
                    match self.cfg.accounts.iter().position(|a| a.uuid == uuid) {
                        Some(i) => {
                            self.cfg.accounts[i].name = name.clone();
                            self.cfg.accounts[i].microsoft = true;
                        }
                        None => self.cfg.accounts.push(Account::microsoft(&name, &uuid)),
                    }
                    self.cfg.selected_account = Some(uuid);
                    self.ms_msg = Some((true, tr_dyn(&format!("Signed in as {name}"))));
                    self.ms_login = None;
                    self.dirty = true;
                }
                msauth::LoginState::Failed(m) => {
                    self.ms_msg = Some((false, m));
                    self.ms_login = None;
                }
                msauth::LoginState::Cancelled => self.ms_login = None,
                _ => {}
            }
        }
        if let Some(r) = self.versions_slot.take() {
            self.versions_loading = false;
            match r {
                Ok(v) => self.versions = v,
                Err(e) => self.msg = tr_dyn(&format!("Could not load the version list: {e}")),
            }
        }
        if let Some(r) = self.bg_slot.take() {
            if self.cfg.settings.has_bg && custom::bg_is_gif() {
                match r {
                    Some(a) => {
                        self.bg_tex = Some(ctx.load_texture(
                            "app-bg",
                            egui::ImageData::Color(a.frames[0].clone()),
                            egui::TextureOptions::LINEAR,
                        ));
                        self.bg_player = a.is_animated().then(|| anim::Player::new(a));
                    }
                    None => self.custom_msg = Some((false, tr("The GIF could not be read").to_string())),
                }
            }
        }
        if let Some(r) = self.shared_slot.take() {
            self.shared_busy = false;
            match r {
                Ok(v) => {
                    self.shared_msg = if v.is_empty() {
                        tr("Nothing found").to_string()
                    } else {
                        tr_dyn(&format!("Found: {}", v.len()))
                    };
                    let urls: Vec<String> = v.iter().filter_map(|h| h.icon_url.clone()).collect();
                    self.shared_results = v;
                    self.request_icons(ctx, urls);
                }
                Err(e) => self.shared_msg = tr_dyn(&format!("Error: {e}")),
            }
        }
        if let Some(r) = self.mod_search_slot.take() {
            self.mod_busy = false;
            match r {
                Ok(v) => {
                    self.mod_msg = if v.is_empty() {
                        tr("Nothing found").to_string()
                    } else {
                        tr_dyn(&format!("Found: {}", v.len()))
                    };
                    self.mod_results = v;
                    self.fetch_icons(ctx);
                }
                Err(e) => self.mod_msg = tr_dyn(&format!("Error: {e}")),
            }
        }
        if let Some(r) = self.import_slot.take() {
            self.import_progress = None;
            let done = match r {
                Ok((inst, warns)) => {
                    let mut m = tr_dyn(&format!("Modpack '{}' was imported and selected.", inst.name));
                    if !warns.is_empty() {
                        m.push_str(&tr_dyn(&format!(" Files that could not be fetched: {}.", warns.len())));
                    }
                    self.cfg.selected_instance = Some(inst.id.clone());
                    self.cfg.instances.push(inst);
                    self.dirty = true;
                    (true, m, warns)
                }
                Err(e) => (false, e, vec![]),
            };
            if let Some(st) = &mut self.import {
                st.busy = false;
                st.done = Some(done);
            } else {
                self.msg = done.1;
            }
        }
        if let Some(r) = self.export_slot.take() {
            self.export_progress = None;
            if let Some(st) = &mut self.export {
                st.busy = false;
                st.done = Some(match r {
                    Ok(res) => {
                        let mut m = tr_dyn(&format!("Done. Mods linked via Modrinth: {}", res.from_modrinth));
                        if res.embedded > 0 {
                            m.push_str(&tr_dyn(&format!(", inside the archive: {}", res.embedded)));
                        }
                        m.push('.');
                        (true, m, res.warnings, Some(res.path))
                    }
                    Err(e) => (false, e, vec![], None),
                });
            }
        }
        if let Some(m) = self.mod_msg_slot.take() {
            self.mod_busy = false;
            self.mod_msg = m;
            self.installed_for = None;
        }
        if let Some(r) = self.mod_update_slot.take() {
            self.mod_update_busy = false;
            match r {
                Ok(v) => {
                    self.mod_update_msg = if v.is_empty() {
                        tr("All mods are up to date.").to_string()
                    } else {
                        tr_dyn(&format!("Updates available: {}", v.len()))
                    };
                    self.mod_updates = v;
                }
                Err(e) => self.mod_update_msg = tr_dyn(&format!("Error: {e}")),
            }
        }
        if let Some(r) = self.update_slot.take() {
            self.update_checking = false;
            match r {
                Ok(rel) => {
                    if updates::is_newer(&rel.tag) {
                        self.update_msg = Some((true, tr_dyn(&format!("Version {} is available.", rel.tag))));
                        self.update_info = Some(rel);
                        self.update_dismissed = false;
                    } else {
                        self.update_info = None;
                        if self.update_manual {
                            self.update_msg = Some((true, tr("You have the latest version.").to_string()));
                        }
                    }
                }
                Err(e) => {
                    if self.update_manual {
                        self.update_msg = Some((false, e));
                    }
                }
            }
        }
    }

    // ---------- actions ----------

    fn play(&mut self) {
        let Some(inst) = self.selected_instance().cloned() else {
            self.msg = tr("Select an instance").into();
            return;
        };
        let Some(acc) = self.selected_account().cloned() else {
            self.msg = tr("Create an account in the \"Accounts\" tab").into();
            self.tab = Tab::Accounts;
            return;
        };
        self.msg.clear();
        self.running_inst = Some(inst.id.clone());
        self.counted_secs = 0;
        let progress = Progress::new();
        self.progress = Some(progress.clone());
        if let Some(i) = self.cfg.instances.iter_mut().find(|i| i.id == inst.id) {
            i.last_played = now();
            i.launches = i.launches.saturating_add(1);
        }
        self.cfg.save();
        let http = self.http.clone();
        let st = self.cfg.settings.clone();
        let progress2 = progress.clone();
        net::spawn_guarded(
            move |m| progress2.fail(m),
            move || {
                if let Err(e) = launch::run(&http, &st, &inst, &acc, &progress) {
                    progress.fail(format!("{e:#}"));
                }
            },
        );
    }

    fn new_form(&self) -> InstanceForm {
        let mc = self
            .versions
            .iter()
            .find(|v| v.kind == "release")
            .map(|v| v.id.clone())
            .unwrap_or_else(|| "1.21.1".to_string());
        InstanceForm {
            editing: None,
            name: String::new(),
            mc,
            loader: Loader::Fabric,
            loader_ver: String::new(),
            custom_ram: false,
            ram_mb: self.cfg.settings.ram_mb,
            jvm: String::new(),
            snapshots: false,
            auto_perf: true,
            shared_mods: true,
        }
    }

    fn edit_form(&self, i: &Instance) -> InstanceForm {
        InstanceForm {
            editing: Some(i.id.clone()),
            name: i.name.clone(),
            mc: i.mc_version.clone(),
            loader: i.loader,
            loader_ver: i.loader_version.clone(),
            custom_ram: i.ram_mb > 0,
            ram_mb: if i.ram_mb > 0 { i.ram_mb } else { self.cfg.settings.ram_mb },
            jvm: i.jvm_args.clone(),
            snapshots: false,
            auto_perf: i.auto_perf,
            shared_mods: i.shared_mods,
        }
    }

    fn save_form(&mut self, f: &InstanceForm) {
        let name = if f.name.trim().is_empty() {
            tr("New instance").to_string()
        } else {
            f.name.trim().to_string()
        };
        let ram = if f.custom_ram { f.ram_mb } else { 0 };
        match &f.editing {
            Some(id) => {
                if let Some(i) = self.cfg.instances.iter_mut().find(|i| &i.id == id) {
                    // other Minecraft version or loader: the shared mods have to be fetched again
                    if i.mc_version != f.mc.trim() || i.loader != f.loader {
                        shared::reset_marker(&i.dir());
                    }
                    i.shared_mods = f.shared_mods;
                    i.name = name;
                    i.mc_version = f.mc.trim().to_string();
                    i.loader = f.loader;
                    i.loader_version = f.loader_ver.trim().to_string();
                    i.ram_mb = ram;
                    i.jvm_args = f.jvm.trim().to_string();
                    i.auto_perf = f.auto_perf;
                    let _ = std::fs::remove_file(i.dir().join(".ferrum_perf"));
                    // the loader version may have changed — we'll resolve it again at launch
                    let _ = std::fs::remove_file(i.dir().join(".ferrum_version"));
                }
            }
            None => {
                let inst = Instance {
                    id: unique_instance_id(&name, &self.cfg.instances),
                    name,
                    mc_version: f.mc.trim().to_string(),
                    loader: f.loader,
                    loader_version: f.loader_ver.trim().to_string(),
                    ram_mb: ram,
                    jvm_args: f.jvm.trim().to_string(),
                    last_played: 0,
                    auto_perf: f.auto_perf,
                    playtime_secs: 0,
                    launches: 0,
                    shared_mods: f.shared_mods,
                    extra: Default::default(),
                };
                let _ = std::fs::create_dir_all(inst.mods_dir());
                self.cfg.selected_instance = Some(inst.id.clone());
                self.cfg.instances.push(inst);
            }
        }
        self.dirty = true;
    }

    fn add_account(&mut self, temporary: bool) {
        let name = if temporary {
            random_nick()
        } else {
            self.nick.trim().to_string()
        };
        let valid = (3..=16).contains(&name.chars().count())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            self.msg = tr("Nickname: 3–16 characters, only Latin letters, digits and \"_\"").into();
            return;
        }
        if self.cfg.accounts.iter().any(|a| a.name.eq_ignore_ascii_case(&name)) {
            self.msg = tr("An account with this nickname already exists").into();
            return;
        }
        let acc = Account::offline(&name, if temporary { Some(24 * 3600) } else { None });
        self.cfg.selected_account = Some(acc.uuid.clone());
        self.cfg.accounts.push(acc);
        self.nick.clear();
        self.msg.clear();
        self.dirty = true;
    }

    fn start_search(&mut self, mc: &str, loader: Loader) {
        let kind = self.content_kind;
        self.mod_busy = true;
        self.mod_msg = tr("Searching…").into();
        let http = self.http.clone();
        let slot = self.mod_search_slot.clone();
        let source = self.cfg.settings.mod_source;
        let key = mods::curseforge_key(&self.cfg.settings.curseforge_key);
        let q = self.mod_query.trim().to_string();
        let mc = mc.to_string();
        let slot2 = slot.clone();
        net::spawn_guarded(
            move |m| slot2.put(Err(m)),
            move || {
                let r = mods::search(&http, source, &key, &q, &mc, loader, kind)
                    .map_err(|e| format!("{e:#}"));
                slot.put(r);
            },
        );
    }

    fn start_install(&mut self, inst: &Instance, hit: ModHit) {
        let kind = self.content_kind;
        self.mod_busy = true;
        self.mod_msg = tr_dyn(&format!("Installing '{}'…", hit.title));
        let http = self.http.clone();
        let slot = self.mod_msg_slot.clone();
        let key = mods::curseforge_key(&self.cfg.settings.curseforge_key);
        let (mc, loader, dir) = (inst.mc_version.clone(), inst.loader, inst.dir().join(kind.folder()));
        let slot2 = slot.clone();
        net::spawn_guarded(
            move |m| slot2.put(m),
            move || {
                let r = mods::install(&http, hit.source, &key, &hit.id, &mc, loader, &dir, kind);
                slot.put(match r {
                    Ok(log) => tr_dyn(&format!("Installed: {}", log.join(", "))),
                    Err(e) => tr_dyn(&format!("Error: {e:#}")),
                });
            },
        );
    }

    /// Downloads a modpack from Modrinth or CurseForge and imports it as a new instance.
    fn start_pack_install(&mut self, hit: ModHit) {
        let progress = Progress::new();
        progress.label(tr_dyn(&format!("Downloading '{}'…", hit.title)));
        self.import_progress = Some(progress.clone());
        self.import = Some(ImportState {
            path: String::new(),
            info: None,
            busy: true,
            done: None,
        });
        let http = self.http.clone();
        let key = mods::curseforge_key(&self.cfg.settings.curseforge_key);
        let slot = self.import_slot.clone();
        let (slot2, progress2) = (slot.clone(), progress.clone());
        let tmp = data_dir().join("downloads");
        net::spawn_guarded(
            move |m| {
                progress2.finish("");
                slot2.put(Err(m));
            },
            move || {
                let r = mods::download_pack(&http, hit.source, &key, &hit.id, &tmp)
                    .map_err(|e| format!("{e:#}"))
                    .and_then(|path| {
                        progress.label(tr("Importing the modpack…"));
                        let res = import::run(&http, &path, &key, &progress)
                            .map_err(|e| format!("{e:#}"));
                        let _ = std::fs::remove_file(&path);
                        res
                    });
                progress.finish("");
                slot.put(r);
            },
        );
    }

    /// Looks for newer versions of the installed mods (by checksum, on Modrinth).
    fn start_update_check(&mut self, inst: &Instance) {
        self.mod_update_busy = true;
        self.mod_update_msg = tr("Checking for updates…").into();
        self.mod_updates.clear();
        let http = self.http.clone();
        let slot = self.mod_update_slot.clone();
        let slot2 = slot.clone();
        let (mc, loader, dir) = (inst.mc_version.clone(), inst.loader, inst.dir().join("mods"));
        net::spawn_guarded(
            move |m| slot2.put(Err(m)),
            move || {
                let r = modupdate::check(&http, &dir, &mc, loader).map_err(|e| format!("{e:#}"));
                slot.put(r);
            },
        );
    }

    fn start_apply_updates(&mut self, inst: &Instance, list: Vec<modupdate::Update>) {
        if list.is_empty() {
            return;
        }
        self.mod_busy = true;
        self.mod_msg = tr_dyn(&format!("Updating {} mods…", list.len()));
        self.mod_updates.clear();
        let http = self.http.clone();
        let slot = self.mod_msg_slot.clone();
        let slot2 = slot.clone();
        let dir = inst.dir().join("mods");
        net::spawn_guarded(
            move |m| slot2.put(m),
            move || {
                let mut ok = 0usize;
                let mut failed: Vec<String> = Vec::new();
                for u in &list {
                    match modupdate::apply(&http, &dir, u) {
                        Ok(()) => ok += 1,
                        Err(e) => failed.push(format!("{}: {e:#}", u.file)),
                    }
                }
                let mut m = tr_dyn(&format!("Updated: {ok}"));
                if !failed.is_empty() {
                    m.push_str(&tr_dyn(&format!(". Failed: {}", failed.join("; "))));
                }
                slot.put(m);
            },
        );
    }

    /// Asks GitHub for the latest launcher release (only a notice, nothing is installed).
    fn start_launcher_update_check(&mut self, manual: bool) {
        self.update_manual = manual;
        self.update_checking = true;
        if manual {
            self.update_msg = None;
        }
        let http = self.http.clone();
        let slot = self.update_slot.clone();
        let slot2 = slot.clone();
        net::spawn_guarded(
            move |m| slot2.put(Err(m)),
            move || {
                slot.put(updates::latest(&http).map_err(|e| format!("{e:#}")));
            },
        );
    }

    // ---------- sidebar ----------

    fn sidebar(&mut self, ctx: &egui::Context) {
        let accent = self.accent();
        let icon_id = self.icon.id();
        let face = self.selected_account().and_then(|a| self.face_of(a));
        let acc = self
            .selected_account()
            .map(|a| {
                let kind = account_kind(a);
                // with a name of its own the nickname moves to the small line
                let sub = if a.title.is_empty() { kind } else { format!("{}  •  {}", a.name, kind) };
                (a.display_name().to_string(), sub)
            });
        egui::SidePanel::left("side")
            .exact_width(230.0)
            .resizable(false)
            .frame(Frame::none().fill(theme::sidebar()).inner_margin(Margin::same(16.0)))
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new((icon_id, vec2(46.0, 46.0))));
                    ui.vertical(|ui| {
                        ui.add_space(1.0);
                        ui.label(RichText::new("Ferrum").size(26.0).strong().color(accent));
                        ui.label(RichText::new(tr("Minecraft launcher")).small().color(theme::muted()));
                    });
                });
                ui.add_space(22.0);
                for (tab, icon, label) in [
                    (Tab::Instances, Icon::Grid, tr("Instances")),
                    (Tab::Mods, Icon::Download, tr("Content")),
                    (Tab::Shared, Icon::Layers, tr("Shared mods")),
                    (Tab::Screenshots, Icon::Image, tr("Screenshots")),
                    (Tab::Accounts, Icon::User, tr("Accounts")),
                    (Tab::Settings, Icon::Sliders, tr("Settings")),
                ] {
                    if nav_item(ui, icon, label, self.tab == tab, accent).clicked() {
                        self.tab = tab;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(RichText::new(format!("v{VERSION}")).small().color(theme::muted()));
                    if let Some((name, kind)) = &acc {
                        let r = Frame::none()
                            .fill(theme::card())
                            .rounding(theme::round(14.0))
                            .inner_margin(Margin::same(10.0))
                            .stroke(Stroke::new(1.0, theme::border()))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    avatar(ui, name, accent, 36.0, face);
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(name).strong());
                                        ui.label(
                                            RichText::new(kind.as_str())
                                                .small()
                                                .color(theme::muted()),
                                        );
                                    });
                                });
                            })
                            .response;
                        let click = ui.interact(r.rect, ui.id().with("acc_chip"), Sense::click());
                        if click.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if click.clicked() {
                            self.tab = Tab::Accounts;
                        }
                    }
                });
            });
    }

    // ---------- bottom bar ----------

    fn bottom_bar(&mut self, ctx: &egui::Context, snap: Option<&ProgressState>) {
        let accent = self.accent();
        let busy = snap.map_or(false, |s| s.busy);
        let running = snap.map_or(false, |s| s.running);
        let info = self.selected_instance().map(|i| {
            (
                format!("{}  •  {} {}", i.name, i.mc_version, i.loader.label()),
                i.effective_ram(&self.cfg.settings),
            )
        });
        let mut play = false;
        egui::TopBottomPanel::bottom("play")
            .exact_height(96.0)
            .frame(
                Frame::none()
                    .fill(theme::sidebar())
                    .inner_margin(Margin::symmetric(24.0, 14.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| match snap {
                        Some(s) if s.error.is_some() => {
                            ui.label(
                                RichText::new(tr("Launch failed — see the error window for details"))
                                    .color(theme::DANGER),
                            );
                        }
                        Some(s) if s.busy || s.running => {
                            ui.label(RichText::new(tr_dyn(&s.label)).strong().size(16.0));
                            if s.busy && s.total > 0 {
                                ui.add(
                                    egui::ProgressBar::new(s.done as f32 / s.total as f32)
                                        .desired_width(380.0)
                                        .fill(accent)
                                        .show_percentage(),
                                );
                            }
                        }
                        _ => {
                            match &info {
                                Some((t, ram)) => {
                                    ui.label(RichText::new(t).size(17.0).strong());
                                    ui.label(muted(tr_dyn(&format!(
                                        "Memory: {:.1} GB",
                                        *ram as f32 / 1024.0
                                    ))));
                                }
                                None => {
                                    ui.label(muted(tr("Create or select an instance")));
                                }
                            }
                            if !self.msg.is_empty() {
                                ui.label(RichText::new(tr_dyn(&self.msg)).color(theme::WARN));
                            }
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (text, enabled) = if running {
                            (tr("Game running"), false)
                        } else if busy {
                            (tr("Preparing…"), false)
                        } else {
                            (tr("Play"), true)
                        };
                        if play_button(ui, text, enabled, accent).clicked() {
                            play = true;
                        }
                    });
                });
            });
        if play {
            self.play();
        }
    }

    fn central(&mut self, ctx: &egui::Context) {
        let accent = self.accent();
        let bg = self.bg_tex.as_ref().map(|t| (t.id(), t.size()));
        let dim = self.cfg.settings.bg_dim.min(95);
        let glow = self.cfg.settings.glow;
        egui::CentralPanel::default()
            .frame(Frame::none().fill(theme::bg()).inner_margin(Margin::same(28.0)))
            .show(ctx, |ui| {
                // custom background: the image over the whole area + dimming
                if let Some((tid, [tw, th])) = bg {
                    let full = ui.max_rect().expand(28.0);
                    let ia = tw as f32 / th.max(1) as f32;
                    let ra = full.width() / full.height().max(1.0);
                    let (mut u0, mut u1, mut v0, mut v1) = (0.0_f32, 1.0_f32, 0.0_f32, 1.0_f32);
                    if ia > ra {
                        let f = ra / ia;
                        u0 = (1.0 - f) / 2.0;
                        u1 = 1.0 - u0;
                    } else {
                        let f = ia / ra;
                        v0 = (1.0 - f) / 2.0;
                        v1 = 1.0 - v0;
                    }
                    let painter = ui.painter().with_clip_rect(full);
                    painter.image(
                        tid,
                        full,
                        egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                        Color32::WHITE,
                    );
                    let b = theme::bg();
                    painter.rect_filled(
                        full,
                        0.0,
                        Color32::from_rgba_unmultiplied(b.r(), b.g(), b.b(), (dim as f32 * 2.55) as u8),
                    );
                }
                // soft glow of the accent color at the top of the page
                let rect = ui.max_rect().expand(28.0);
                let alpha = if !glow { 0 } else if theme::is_light() { 34 } else { 40 };
                let c1 = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha);
                let c0 = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 0);
                let (l, r, t) = (rect.left(), rect.right(), rect.top());
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(egui::pos2(l, t), c1);
                mesh.colored_vertex(egui::pos2(r, t), c1);
                mesh.colored_vertex(egui::pos2(r, t + 240.0), c0);
                mesh.colored_vertex(egui::pos2(l, t + 240.0), c0);
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                ui.painter().with_clip_rect(rect).add(egui::Shape::mesh(mesh));

                // a newer launcher version exists on GitHub
                if !self.update_dismissed {
                    if let Some(rel) = self.update_info.clone() {
                        let (mut open, mut later) = (false, false);
                        card_frame(false, accent).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr_dyn(&format!("A new launcher version is available: {}", rel.tag)))
                                        .color(theme::text()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.button(tr("Later")).clicked() {
                                        later = true;
                                    }
                                    if accent_btn(ui, tr("Open the release page"), accent).clicked() {
                                        open = true;
                                    }
                                });
                            });
                        });
                        if open {
                            open_url(&rel.url);
                        }
                        if later {
                            self.update_dismissed = true;
                        }
                    }
                }

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        Tab::Instances => self.page_instances(ui),
                        Tab::Mods => self.page_mods(ui),
                        Tab::Shared => self.page_shared(ui),
                        Tab::Screenshots => self.page_screenshots(ui),
                        Tab::Accounts => self.page_accounts(ui),
                        Tab::Settings => self.page_settings(ui),
                    });
            });
    }

    // ---------- “Instances” page ----------

    fn page_instances(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent();
        let mut new_clicked = false;
        let mut import_clicked = false;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(tr("Instances")).size(32.0).color(theme::text()));
                ui.label(muted(if self.cfg.instances.is_empty() {
                    tr("Create your first instance: game version, mod loader, memory").to_string()
                } else {
                    {
                        let total: u64 = self.cfg.instances.iter().map(|i| i.playtime_secs).sum();
                        let mut t = tr_dyn(&format!("Total: {}. Select an instance and press \"Play\"", self.cfg.instances.len()));
                        if total > 0 {
                            t.push_str(&tr_dyn(&format!("  •  played {}", fmt_playtime(total))));
                        }
                        t
                    }
                }));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if accent_btn(ui, tr("+  New instance"), accent).clicked() {
                    new_clicked = true;
                }
                if ui.button(tr("Import")).clicked() {
                    import_clicked = true;
                }
            });
        });
        ui.add_space(4.0);

        let mut edit: Option<Instance> = None;
        let mut export_req: Option<Instance> = None;
        if let Some(inst) = self.selected_instance().cloned() {
            let busy_this = self.is_busy_with(&inst.id);
            ui.horizontal(|ui| {
                ui.label(RichText::new(&inst.name).size(16.0).color(theme::text()));
                ui.label(muted(tr_dyn(&format!(
                    "played {}  •  launches {}",
                    fmt_playtime(inst.playtime_secs),
                    inst.launches
                ))));
                if ui.button(tr("Edit")).clicked() {
                    edit = Some(inst.clone());
                }
                if ui.button(tr("Open folder")).clicked() {
                    open_path(&inst.dir());
                }
                if ui.button(tr("Export")).clicked() {
                    export_req = Some(inst.clone());
                }
                if ui
                    .add_enabled(!busy_this, egui::Button::new(tr("Delete")))
                    .on_disabled_hover_text(tr("The instance is being launched or the game is running in it"))
                    .clicked()
                {
                    self.confirm_delete = Some(inst.id.clone());
                }
            });
        }
        if let Some(i) = edit {
            self.form = Some(self.edit_form(&i));
        }
        if let Some(i) = export_req {
            self.open_export(i);
        }

        let insts = self.cfg.instances.clone();
        let rams: Vec<u32> = insts
            .iter()
            .map(|i| i.effective_ram(&self.cfg.settings))
            .collect();
        let mut select: Option<String> = None;
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (inst, ram) in insts.iter().zip(rams.iter()) {
                let sel = self.cfg.selected_instance.as_deref() == Some(inst.id.as_str());
                if instance_card(ui, inst, *ram, sel, accent).clicked() {
                    select = Some(inst.id.clone());
                }
            }
            if add_card(ui, accent).clicked() {
                new_clicked = true;
            }
        });
        if let Some(id) = select {
            self.cfg.selected_instance = Some(id);
            self.installed_for = None;
            self.dirty = true;
        }
        if new_clicked {
            self.form = Some(self.new_form());
        }
        if import_clicked {
            self.open_import(String::new());
        }
    }

    // ---------- create / edit instance window ----------

    fn form_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.form.take() else {
            return;
        };
        let accent = self.accent();
        let max_ram = self.sys_ram_mb.max(4096);
        let default_ram = self.cfg.settings.ram_mb;
        let mut keep = true;
        let mut save = false;
        let title = if form.editing.is_some() {
            tr("Edit instance")
        } else {
            tr("New instance")
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::Grid::new("form_grid")
                    .num_columns(2)
                    .spacing([16.0, 12.0])
                    .show(ui, |ui| {
                        ui.label(tr("Name"));
                        ui.add(
                            TextEdit::singleline(&mut form.name)
                                .hint_text(tr("For example, \"Survival with tech mods\""))
                                .desired_width(320.0),
                        );
                        ui.end_row();

                        ui.label(tr("Game version"));
                        ui.vertical(|ui| {
                            if self.versions.is_empty() {
                                ui.add(
                                    TextEdit::singleline(&mut form.mc)
                                        .hint_text("1.21.1")
                                        .desired_width(140.0),
                                );
                                ui.label(muted(if self.versions_loading {
                                    tr("Loading the version list…")
                                } else {
                                    tr("Version list unavailable — enter the number manually")
                                }));
                            } else {
                                let snaps = form.snapshots;
                                egui::ComboBox::from_label("")
                                    .selected_text(form.mc.clone())
                                    .width(180.0)
                                    .show_ui(ui, |ui| {
                                        for v in self
                                            .versions
                                            .iter()
                                            .filter(|v| snaps || v.kind == "release")
                                        {
                                            ui.selectable_value(&mut form.mc, v.id.clone(), v.id.as_str());
                                        }
                                    });
                                ui.checkbox(&mut form.snapshots, tr("Show snapshots"));
                            }
                        });
                        ui.end_row();

                        ui.label(tr("Mod loader"));
                        ui.horizontal(|ui| {
                            for l in Loader::ALL {
                                ui.selectable_value(&mut form.loader, l, l.label());
                            }
                        });
                        ui.end_row();

                        ui.label(tr("Loader version"));
                        ui.add(
                            TextEdit::singleline(&mut form.loader_ver)
                                .hint_text(tr("empty — pick the latest"))
                                .desired_width(320.0),
                        );
                        ui.end_row();

                        ui.label(tr("Memory (RAM)"));
                        ui.vertical(|ui| {
                            ui.checkbox(
                                &mut form.custom_ram,
                                tr_dyn(&format!(
                                    "Custom for this instance (default {:.1} GB)",
                                    default_ram as f32 / 1024.0
                                )),
                            );
                            if form.custom_ram {
                                ui.add(
                                    egui::Slider::new(&mut form.ram_mb, 1024..=max_ram)
                                        .step_by(256.0)
                                        .suffix(tr(" MB")),
                                );
                            }
                        });
                        ui.end_row();

                        ui.label(tr("JVM arguments"));
                        ui.add(
                            TextEdit::singleline(&mut form.jvm)
                                .hint_text(tr("in addition to the global ones"))
                                .desired_width(320.0),
                        );
                        ui.end_row();

                        ui.label(tr("Optimization"));
                        ui.checkbox(
                            &mut form.auto_perf,
                            tr("Install automatically: Sodium (Fabric, Quilt, NeoForge) or OptiFine (Forge)"),
                        );
                        ui.end_row();

                        ui.label(tr("Shared mods"));
                        ui.checkbox(
                            &mut form.shared_mods,
                            tr("Add the mods of the shared set (Forge, NeoForge, Quilt) on the first launch"),
                        );
                        ui.end_row();
                    });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if accent_btn(ui, tr("Save"), accent).clicked() {
                        save = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        keep = false;
                    }
                });
            });
        if save {
            self.save_form(&form);
            keep = false;
        }
        if keep {
            self.form = Some(form);
        }
    }

    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.confirm_delete.clone() else {
            return;
        };
        let Some(inst) = self.cfg.instances.iter().find(|i| i.id == id).cloned() else {
            self.confirm_delete = None;
            return;
        };
        let (mut yes, mut no) = (false, false);
        egui::Window::new(tr("Delete instance?"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(tr_dyn(&format!(
                    "'{}' will be deleted together with its mods, worlds and settings.",
                    inst.name
                )));
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new(tr("Delete")).color(Color32::WHITE))
                                .fill(theme::DANGER),
                        )
                        .clicked()
                    {
                        yes = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        no = true;
                    }
                });
            });
        if yes {
            let _ = std::fs::remove_dir_all(inst.dir());
            self.cfg.instances.retain(|i| i.id != id);
            if self.cfg.selected_instance.as_deref() == Some(id.as_str()) {
                self.cfg.selected_instance = self.cfg.instances.first().map(|i| i.id.clone());
            }
            self.confirm_delete = None;
            self.dirty = true;
        } else if no {
            self.confirm_delete = None;
        }
    }

    fn error_window(&mut self, ctx: &egui::Context, snap: Option<&ProgressState>) {
        let Some(err) = snap.and_then(|s| s.error.clone()) else {
            return;
        };
        let mut close = false;
        egui::Window::new(tr("Launch error"))
            .collapsible(false)
            .resizable(true)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(580.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    let translated = tr_dyn(&err);
                    let mut text: &str = &translated;
                    ui.add(TextEdit::multiline(&mut text).desired_width(f32::INFINITY));
                });
                ui.horizontal(|ui| {
                    if ui.button(tr("Open logs folder")).clicked() {
                        open_path(&logs_dir());
                    }
                    if ui.button(tr("Close")).clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.progress = None;
        }
    }

    // ---------- terms of use ----------

    fn terms_screen(&mut self, ctx: &egui::Context) {
        let accent = self.accent();
        let icon_id = self.icon.id();
        let max_h = (ctx.screen_rect().height() - 360.0).max(160.0);
        let (mut accept, mut decline) = (false, false);
        egui::CentralPanel::default()
            .frame(Frame::none().fill(theme::bg()).inner_margin(Margin::same(24.0)))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Image::new((icon_id, vec2(80.0, 80.0))));
                    ui.heading(tr("Welcome to Ferrum Launcher"));
                    ui.label(muted(tr("Read and accept the terms of use before you start.")));
                    ui.add_space(6.0);
                    card_frame(false, accent).show(ui, |ui| {
                        ui.set_width(740.0);
                        egui::ScrollArea::vertical().max_height(max_h).show(ui, |ui| {
                            ui.label(i18n::terms_text());
                        });
                    });
                    ui.checkbox(&mut self.terms_checked, tr("I have read the agreement and accept its terms"));
                    ui.add_enabled_ui(self.terms_checked, |ui| {
                        if accent_btn(ui, tr("Accept and continue"), accent).clicked() {
                            accept = true;
                        }
                    });
                    if ui.button(tr("Decline and exit")).clicked() {
                        decline = true;
                    }
                });
            });
        if accept {
            self.cfg.settings.accepted_terms = terms::TERMS_VERSION.to_string();
            self.cfg.save();
        }
        if decline {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // ---------- “Mods” page ----------

    fn page_mods(&mut self, ui: &mut egui::Ui) {
        use crate::mods::Kind;
        let accent = self.accent();
        ui.heading(tr("Content"));

        // what to look for: mods, resource packs, shaders or whole modpacks
        let mut kind_changed = false;
        ui.horizontal(|ui| {
            ui.label(tr("Type:"));
            for k in [Kind::Mod, Kind::ResourcePack, Kind::Shader, Kind::Modpack] {
                if ui
                    .selectable_value(&mut self.content_kind, k, tr(k.label()))
                    .changed()
                {
                    kind_changed = true;
                }
            }
        });
        if kind_changed {
            self.mod_results.clear();
            self.mod_msg.clear();
            self.mod_updates.clear();
            self.mod_update_msg.clear();
            self.installed_for = None;
        }
        let kind = self.content_kind;
        let inst_opt = self.selected_instance().cloned();
        let (mc, loader) = match &inst_opt {
            Some(i) => (i.mc_version.clone(), i.loader),
            None => (String::new(), Loader::Vanilla),
        };
        if kind == Kind::Modpack {
            ui.label(muted(
                tr("A modpack is installed as a new instance with its own mods and settings."),
            ));
        } else {
            let Some(inst) = &inst_opt else {
                ui.label(muted(tr("First select an instance on the \"Instances\" tab.")));
                return;
            };
            if kind == Kind::Mod && inst.loader == Loader::Vanilla {
                ui.label(muted(tr_dyn(&format!(
                    "Instance '{}' has no mod loader. Open \"Instances\" → \"Edit\" and choose Fabric, Quilt, Forge or NeoForge.",
                    inst.name
                ))));
                return;
            }
            ui.label(muted(tr_dyn(&format!(
                "Instance '{}': Minecraft {}, {}",
                inst.name,
                inst.mc_version,
                inst.loader.label()
            ))));
            if kind == Kind::Shader {
                ui.label(muted(
                    tr("Shaders need the Iris mod (Fabric, Quilt, NeoForge) or OptiFine (Forge) in the instance."),
                ));
            }
        }

        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label(tr("Source:"));
            for s in [ModSource::Modrinth, ModSource::CurseForge] {
                if ui
                    .selectable_value(&mut self.cfg.settings.mod_source, s, s.label())
                    .changed()
                {
                    changed = true;
                }
            }
        });
        if changed {
            self.dirty = true;
            self.mod_results.clear();
            self.mod_msg.clear();
        }

        let cf_missing = self.cfg.settings.mod_source == ModSource::CurseForge
            && mods::curseforge_key(&self.cfg.settings.curseforge_key).is_empty();
        if cf_missing {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr("CurseForge needs an API key (free, console.curseforge.com)."))
                        .color(theme::WARN),
                );
                if ui.button(tr("Open settings")).clicked() {
                    self.tab = Tab::Settings;
                }
            });
        }

        let hint = match kind {
            Kind::Mod => tr("Mod name: sodium, jei, create…"),
            Kind::ResourcePack => tr("Resource pack: faithful, fresh animations…"),
            Kind::Shader => tr("Shader: complementary, bsl, rethinking voxels…"),
            Kind::Modpack => tr("Modpack: fabulously optimized, all the mods…"),
        };
        let mut go = false;
        ui.horizontal(|ui| {
            let te = ui.add(
                TextEdit::singleline(&mut self.mod_query)
                    .hint_text(hint)
                    .desired_width(380.0),
            );
            if accent_btn(ui, tr("Search"), accent).clicked() {
                go = true;
            }
            if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
        });
        if go && !self.mod_busy && !cf_missing {
            self.start_search(&mc, loader);
        }
        if !self.mod_msg.is_empty() {
            ui.label(muted(tr_dyn(&self.mod_msg)));
        }

        // search results
        let pack_busy = self.import.as_ref().map_or(false, |s| s.busy);
        let hits = self.mod_results.clone();
        let mut install_hit: Option<ModHit> = None;
        for hit in hits {
            let icon = hit
                .icon_url
                .as_ref()
                .and_then(|u| self.mod_icons.get(u))
                .map(|t| t.id());
            card_frame(false, accent).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    mod_icon(ui, &hit.title, icon, 48.0, false);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&hit.title).size(16.0).strong());
                            ui.label(muted(tr_dyn(&format!(
                                "{}  •  {} downloads",
                                hit.author,
                                fmt_num(hit.downloads)
                            ))));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let b = egui::Button::new(
                                    RichText::new(tr("Install")).color(theme::on_accent(accent)),
                                )
                                .fill(accent);
                                if ui.add_enabled(!self.mod_busy && !pack_busy, b).clicked() {
                                    install_hit = Some(hit.clone());
                                }
                            });
                        });
                        let d: String = hit.description.chars().take(180).collect();
                        ui.label(muted(d));
                    });
                });
            });
        }
        if let Some(h) = install_hit {
            match &inst_opt {
                Some(i) if kind != Kind::Modpack => self.start_install(i, h),
                _ => self.start_pack_install(h),
            }
        }

        // installed files (a modpack becomes an instance, so there is nothing to list)
        let Some(inst) = &inst_opt else {
            return;
        };
        if kind == Kind::Modpack {
            return;
        }
        let dir = inst.dir().join(kind.folder());
        let cache_key = format!("{}:{}", inst.id, kind.folder());
        if self.installed_for.as_deref() != Some(cache_key.as_str()) {
            self.installed = mods::list_installed(&dir, kind.exts());
            self.installed_for = Some(cache_key);
            // keep only the pictures of files that are still in the folder
            let keep: std::collections::HashSet<String> = self
                .installed
                .iter()
                .map(|m| icons::file_key(&dir.join(&m.file)))
                .collect();
            self.mod_icons.retain(|k, _| !k.starts_with("file:") || keep.contains(k));
            self.mod_icon_requested.retain(|k| !k.starts_with("file:") || keep.contains(k));
        }
        let n = self.installed.len();
        let (title, folder_btn, empty_msg) = match kind {
            Kind::ResourcePack => (
                tr_dyn(&format!("Installed resource packs ({})", n)),
                tr("Resource packs folder"),
                tr("No resource packs yet. Find one with the search above."),
            ),
            Kind::Shader => (
                tr_dyn(&format!("Installed shaders ({})", n)),
                tr("Shaders folder"),
                tr("No shaders yet. Find one with the search above."),
            ),
            _ => (
                tr_dyn(&format!("Installed mods ({})", n)),
                tr("Mods folder"),
                tr("No mods yet. Find one with the search above."),
            ),
        };
        ui.add_space(14.0);
        let (mut check_updates, mut update_all) = (false, false);
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(18.0).strong());
            if ui.button(folder_btn).clicked() {
                open_path(&dir);
            }
            if ui.button(tr("Refresh")).clicked() {
                self.installed_for = None;
            }
            if kind == Kind::Mod {
                ui.add_enabled_ui(!self.mod_update_busy && !self.mod_busy, |ui| {
                    if ui.button(tr("Check for updates")).clicked() {
                        check_updates = true;
                    }
                });
                if !self.mod_updates.is_empty() {
                    let label = tr_dyn(&format!("Update all ({})", self.mod_updates.len()));
                    ui.add_enabled_ui(!self.mod_busy, |ui| {
                        if accent_btn(ui, &label, accent).clicked() {
                            update_all = true;
                        }
                    });
                }
            }
        });
        if !self.mod_update_msg.is_empty() {
            ui.label(muted(tr_dyn(&self.mod_update_msg)));
        }
        let list = self.installed.clone();
        // the pictures of the files are taken from inside them, in the background
        let wanted: Vec<std::path::PathBuf> = list
            .iter()
            .map(|m| dir.join(&m.file))
            .filter(|p| self.mod_icon_requested.insert(icons::file_key(p)))
            .collect();
        icons::fetch_files(wanted, self.icon_inbox.clone(), ui.ctx().clone());
        let updates = self.mod_updates.clone();
        let mut action: Option<(InstalledMod, bool)> = None; // (file, true = remove)
        let mut single_update: Option<modupdate::Update> = None;
        for m in &list {
            let upd = updates.iter().find(|u| u.file == m.file).cloned();
            let shown = m.file.trim_end_matches(".disabled");
            let tex = self
                .mod_icons
                .get(&icons::file_key(&dir.join(&m.file)))
                .map(|t| t.id());
            ui.horizontal(|ui| {
                mod_icon(ui, shown, tex, 32.0, !m.enabled);
                let color = if m.enabled { theme::text() } else { theme::muted() };
                ui.label(RichText::new(shown).color(color));
                if !m.enabled {
                    ui.label(muted(tr("(disabled)")));
                }
                if let Some(u) = &upd {
                    ui.label(RichText::new(format!("→ {}", u.new_file)).color(accent));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(tr("Delete")).clicked() {
                        action = Some((m.clone(), true));
                    }
                    if ui.button(if m.enabled { tr("Disable") } else { tr("Enable") }).clicked() {
                        action = Some((m.clone(), false));
                    }
                    if let Some(u) = &upd {
                        if ui
                            .add_enabled(!self.mod_busy, egui::Button::new(tr("Update")))
                            .clicked()
                        {
                            single_update = Some(u.clone());
                        }
                    }
                });
            });
        }
        if let Some((m, delete)) = action {
            if delete {
                mods::remove(&dir, &m);
            } else {
                mods::toggle(&dir, &m);
            }
            self.installed_for = None;
        }
        if check_updates {
            self.start_update_check(inst);
        }
        if update_all {
            let all = self.mod_updates.clone();
            self.start_apply_updates(inst, all);
        }
        if let Some(u) = single_update {
            self.start_apply_updates(inst, vec![u]);
        }
        if list.is_empty() {
            ui.label(muted(empty_msg));
        }
    }


    // ---------- “Shared mods” page ----------

    fn start_shared_search(&mut self) {
        self.shared_busy = true;
        self.shared_msg = tr("Searching…").into();
        let http = self.http.clone();
        let slot = self.shared_slot.clone();
        let source = self.cfg.settings.mod_source;
        let key = mods::curseforge_key(&self.cfg.settings.curseforge_key);
        let q = self.shared_query.trim().to_string();
        let loader = self.shared_tab;
        let slot2 = slot.clone();
        net::spawn_guarded(
            move |m| slot2.put(Err(m)),
            move || {
                // no game version: the set is for instances of any version
                let r = mods::search(&http, source, &key, &q, "", loader, mods::Kind::Mod)
                    .map_err(|e| format!("{e:#}"));
                slot.put(r);
            },
        );
    }

    /// The set of mods that is added to every new instance, one tab for each mod loader.
    fn page_shared(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent();
        ui.heading(tr("Shared mods"));
        ui.label(muted(tr(
            "Mods of this set are added to every new instance with the same mod loader: when the instance is launched for the first time, the newest file for its Minecraft version is installed. Existing instances with this option on get new mods of the set at their next launch.",
        )));
        ui.add_space(6.0);

        let mut tab_changed = false;
        ui.horizontal(|ui| {
            for l in SHARED_LOADERS {
                if ui.selectable_value(&mut self.shared_tab, l, l.label()).changed() {
                    tab_changed = true;
                }
            }
        });
        if tab_changed {
            self.shared_results.clear();
            self.shared_msg.clear();
        }
        let loader = self.shared_tab;

        // the set of this loader
        let mine: Vec<(usize, SharedMod)> = self
            .cfg
            .settings
            .shared_mods
            .iter()
            .cloned()
            .enumerate()
            .filter(|(_, m)| m.loader == loader)
            .collect();
        ui.add_space(6.0);
        ui.label(RichText::new(tr_dyn(&format!("In this set: {}", mine.len()))).strong());
        if mine.is_empty() {
            ui.label(muted(tr("The set is empty. Find a mod below and press \"Add\".")));
        }
        let mut remove: Option<usize> = None;
        for (idx, m) in &mine {
            card_frame(false, accent).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&m.title).strong());
                    ui.label(muted(m.source.label()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr("Delete")).clicked() {
                            remove = Some(*idx);
                        }
                    });
                });
            });
        }
        if let Some(i) = remove {
            if i < self.cfg.settings.shared_mods.len() {
                self.cfg.settings.shared_mods.remove(i);
                self.dirty = true;
            }
        }

        ui.add_space(10.0);
        ui.separator();
        ui.label(RichText::new(tr("Find mods")).strong());
        ui.horizontal(|ui| {
            ui.label(tr("Source:"));
            for src in [ModSource::Modrinth, ModSource::CurseForge] {
                if ui
                    .selectable_value(&mut self.cfg.settings.mod_source, src, src.label())
                    .changed()
                {
                    self.dirty = true;
                    self.shared_results.clear();
                    self.shared_msg.clear();
                }
            }
        });
        let cf_missing = self.cfg.settings.mod_source == ModSource::CurseForge
            && mods::curseforge_key(&self.cfg.settings.curseforge_key).is_empty();
        if cf_missing {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr("CurseForge needs an API key (free, console.curseforge.com)."))
                        .color(theme::WARN),
                );
                if ui.button(tr("Open settings")).clicked() {
                    self.tab = Tab::Settings;
                }
            });
        }
        let mut go = false;
        ui.horizontal(|ui| {
            let te = ui.add(
                TextEdit::singleline(&mut self.shared_query)
                    .hint_text(tr("Mod name: sodium, jei, create…"))
                    .desired_width(380.0),
            );
            if accent_btn(ui, tr("Search"), accent).clicked() {
                go = true;
            }
            if te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
        });
        if go && !self.shared_busy && !cf_missing {
            self.start_shared_search();
        }
        if !self.shared_msg.is_empty() {
            ui.label(muted(tr_dyn(&self.shared_msg)));
        }

        let in_set: std::collections::HashSet<(ModSource, String)> = mine
            .iter()
            .map(|(_, m)| (m.source, m.id.clone()))
            .collect();
        let mut add: Option<ModHit> = None;
        for hit in self.shared_results.clone() {
            let icon = hit
                .icon_url
                .as_ref()
                .and_then(|u| self.mod_icons.get(u))
                .map(|t| t.id());
            let added = in_set.contains(&(hit.source, hit.id.clone()));
            card_frame(false, accent).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    mod_icon(ui, &hit.title, icon, 48.0, false);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&hit.title).size(16.0).strong());
                            ui.label(muted(tr_dyn(&format!(
                                "{}  •  {} downloads",
                                hit.author,
                                fmt_num(hit.downloads)
                            ))));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if added {
                                    ui.add_enabled(false, egui::Button::new(tr("Added")));
                                } else {
                                    let b = egui::Button::new(
                                        RichText::new(tr("Add")).color(theme::on_accent(accent)),
                                    )
                                    .fill(accent);
                                    if ui.add(b).clicked() {
                                        add = Some(hit.clone());
                                    }
                                }
                            });
                        });
                        let d: String = hit.description.chars().take(180).collect();
                        ui.label(muted(d));
                    });
                });
            });
        }
        if let Some(h) = add {
            let m = SharedMod {
                loader,
                source: h.source,
                id: h.id,
                title: h.title,
            };
            if !self.cfg.settings.shared_mods.contains(&m) {
                self.cfg.settings.shared_mods.push(m);
                self.dirty = true;
            }
        }
    }

    // ---------- “Screenshots” page ----------

    /// The gallery of the selected instance: thumbnails, pages and a big view on click.
    fn page_screenshots(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent();
        ui.heading(tr("Screenshots"));
        let Some(inst) = self.selected_instance().cloned() else {
            ui.label(muted(tr("First select an instance on the \"Instances\" tab.")));
            return;
        };
        let dir = shots::dir_of(&inst);

        let mut refresh = false;
        ui.horizontal(|ui| {
            if ui.button(tr("Open folder")).clicked() {
                open_path(&dir);
            }
            if ui.button(tr("Refresh")).clicked() {
                refresh = true;
            }
        });
        if refresh || self.shots_for.as_deref() != Some(inst.id.as_str()) {
            self.shots = shots::list(&dir);
            self.shots_for = Some(inst.id.clone());
            self.shot_page = 0;
            self.shot_open = None;
            self.shot_confirm = None;
            self.shot_msg.clear();
            self.shot_tex.clear();
            self.shot_requested.clear();
        }
        ui.label(muted(tr_dyn(&format!(
            "{}  •  screenshots: {}",
            inst.name,
            self.shots.len()
        ))));
        if !self.shot_msg.is_empty() {
            ui.label(muted(tr_dyn(&self.shot_msg)));
        }
        if self.shots.is_empty() {
            ui.add_space(8.0);
            ui.label(muted(tr("No screenshots yet. Press F2 in the game to take one.")));
            return;
        }

        let total = self.shots.len();
        let pages = ((total + SHOTS_PER_PAGE - 1) / SHOTS_PER_PAGE).max(1);
        self.shot_page = self.shot_page.min(pages - 1);
        if pages > 1 {
            ui.horizontal(|ui| {
                if ui.add_enabled(self.shot_page > 0, egui::Button::new(tr("Previous"))).clicked() {
                    self.shot_page -= 1;
                }
                ui.label(tr_dyn(&format!("Page {} of {}", self.shot_page + 1, pages)));
                if ui
                    .add_enabled(self.shot_page + 1 < pages, egui::Button::new(tr("Next")))
                    .clicked()
                {
                    self.shot_page += 1;
                }
            });
        }
        let from = self.shot_page * SHOTS_PER_PAGE;
        let to = (from + SHOTS_PER_PAGE).min(total);

        // only the pictures of this page are loaded
        if self.shot_tex.len() > 400 {
            self.shot_tex.clear();
            self.shot_requested.clear();
        }
        let wanted: Vec<std::path::PathBuf> = self.shots[from..to]
            .iter()
            .filter(|s| self.shot_requested.insert(icons::shot_key(&s.path, SHOT_THUMB)))
            .map(|s| s.path.clone())
            .collect();
        icons::fetch_shots(wanted, SHOT_THUMB, self.icon_inbox.clone(), ui.ctx().clone());

        ui.add_space(6.0);
        let cols = (((ui.available_width() + 10.0) / (SHOT_CELL.x + 10.0)).floor() as usize).max(1);
        let mut open: Option<String> = None;
        egui::Grid::new("shots_grid").spacing([10.0, 10.0]).show(ui, |ui| {
            for (n, s) in self.shots[from..to].iter().enumerate() {
                let tex = self
                    .shot_tex
                    .get(&icons::shot_key(&s.path, SHOT_THUMB))
                    .map(|t| (t.id(), t.size_vec2()));
                let (rect, resp) = ui.allocate_exact_size(SHOT_CELL, Sense::click());
                let p = ui.painter();
                p.rect_filled(rect, theme::round(8.0), theme::surface());
                match tex {
                    Some((id, size)) => {
                        let k = (SHOT_CELL.x / size.x).min(SHOT_CELL.y / size.y);
                        let r = egui::Rect::from_center_size(rect.center(), size * k);
                        p.image(
                            id,
                            r,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    None => {
                        p.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            "…",
                            FontId::proportional(22.0),
                            theme::muted(),
                        );
                    }
                }
                if resp.hovered() {
                    p.rect_stroke(rect, theme::round(8.0), Stroke::new(2.0, accent));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    open = Some(s.name.clone());
                }
                resp.on_hover_text(&s.name);
                if (n + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
        if open.is_some() {
            self.shot_open = open;
            self.shot_confirm = None;
        }
    }

    /// The big view of one screenshot with “previous / next / delete”.
    fn shot_viewer(&mut self, ctx: &egui::Context) {
        let Some(name) = self.shot_open.clone() else {
            return;
        };
        let Some(idx) = self.shots.iter().position(|s| s.name == name) else {
            self.shot_open = None;
            return;
        };
        let shot = self.shots[idx].clone();
        let key = icons::shot_key(&shot.path, SHOT_BIG);
        if self.shot_requested.insert(key.clone()) {
            icons::fetch_shots(vec![shot.path.clone()], SHOT_BIG, self.icon_inbox.clone(), ctx.clone());
        }
        let tex = self.shot_tex.get(&key).map(|t| (t.id(), t.size_vec2()));
        let accent = self.accent();
        let confirming = self.shot_confirm.as_deref() == Some(name.as_str());
        let (mut close, mut step, mut ask, mut delete, mut cancel, mut folder) =
            (false, 0i32, false, false, false, false);
        let screen = ctx.screen_rect();
        let max_w = (screen.width() - 140.0).clamp(300.0, 1100.0);
        let max_h = (screen.height() - 230.0).clamp(200.0, 700.0);
        egui::Window::new(tr("Screenshot"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                match tex {
                    Some((id, size)) => {
                        let k = (max_w / size.x).min(max_h / size.y).min(1.0);
                        ui.add(egui::Image::new((id, size * k)));
                    }
                    None => {
                        ui.allocate_space(vec2(max_w.min(640.0), 240.0));
                        ui.label(muted(tr("Loading…")));
                    }
                }
                ui.label(muted(&shot.name));
                ui.horizontal(|ui| {
                    if ui.add_enabled(idx > 0, egui::Button::new(tr("Next"))).clicked() {
                        step = -1; // the list is newest first: “next” is the newer one
                    }
                    if ui
                        .add_enabled(idx + 1 < self.shots.len(), egui::Button::new(tr("Previous")))
                        .clicked()
                    {
                        step = 1;
                    }
                    if ui.button(tr("Open folder")).clicked() {
                        folder = true;
                    }
                    if confirming {
                        ui.label(RichText::new(tr("Delete this screenshot?")).color(theme::DANGER));
                        if ui.button(tr("Delete")).clicked() {
                            delete = true;
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            cancel = true;
                        }
                    } else if ui.button(tr("Delete")).clicked() {
                        ask = true;
                    }
                    if accent_btn(ui, tr("Close"), accent).clicked() {
                        close = true;
                    }
                });
            });
        if folder {
            if let Some(d) = shot.path.parent() {
                open_path(d);
            }
        }
        if ask {
            self.shot_confirm = Some(name.clone());
        }
        if cancel {
            self.shot_confirm = None;
        }
        let mut next: Option<String> = Some(name.clone());
        if step != 0 {
            let to = (idx as i32 + step).clamp(0, self.shots.len() as i32 - 1) as usize;
            next = Some(self.shots[to].name.clone());
        }
        if delete {
            let dir = shot.path.parent().map(|d| d.to_path_buf()).unwrap_or_default();
            match shots::delete(&dir, &name) {
                Ok(()) => {
                    self.shots.remove(idx);
                    self.shot_tex.remove(&icons::shot_key(&shot.path, SHOT_THUMB));
                    self.shot_requested.remove(&icons::shot_key(&shot.path, SHOT_THUMB));
                    // show the neighbour, or close the view when it was the last picture
                    next = if self.shots.is_empty() {
                        None
                    } else {
                        Some(self.shots[idx.min(self.shots.len() - 1)].name.clone())
                    };
                    self.shot_confirm = None;
                    self.shot_msg.clear();
                }
                Err(e) => {
                    self.shot_msg = tr_dyn(&format!("The file could not be deleted: {e}"));
                    self.shot_confirm = None;
                }
            }
        }
        if close {
            next = None;
        }
        if next.as_deref() != Some(name.as_str()) {
            // the big picture is not needed any more
            self.shot_tex.remove(&key);
            self.shot_requested.remove(&key);
            self.shot_confirm = None;
            self.shot_open = next;
        }
    }

    // ---------- “Accounts” page ----------

    /// Starts downloading the icons of the search results that are not loaded yet.
    fn fetch_icons(&mut self, ctx: &egui::Context) {
        let urls: Vec<String> = self.mod_results.iter().filter_map(|h| h.icon_url.clone()).collect();
        self.request_icons(ctx, urls);
    }

    /// Starts loading the icons that were not requested yet (only trusted hosts are contacted).
    fn request_icons(&mut self, ctx: &egui::Context, candidates: Vec<String>) {
        if self.mod_icons.len() > 300 {
            self.mod_icons.clear();
            self.mod_icon_requested.clear();
        }
        let mut urls = Vec::new();
        for u in candidates {
            if icons::allowed_url(&u) && self.mod_icon_requested.insert(u.clone()) {
                urls.push(u);
            }
        }
        icons::fetch(self.http.clone(), urls, self.icon_inbox.clone(), ctx.clone());
    }

    /// Turns the icons that arrived from the background threads into textures.
    fn poll_icons(&mut self, ctx: &egui::Context) {
        for (key, img) in self.icon_inbox.drain() {
            let t = ctx.load_texture(format!("mod-icon-{key}"), img, egui::TextureOptions::LINEAR);
            // screenshots have their own keys (`shot320:…`), everything else is an icon
            if key.starts_with("shot") {
                self.shot_tex.insert(key, t);
            } else {
                self.mod_icons.insert(key, t);
            }
        }
    }

    fn start_ms_login(&mut self) {
        let cid = msauth::client_id(&self.cfg.settings.ms_client_id);
        if !msauth::valid_client_id(&cid) {
            self.ms_msg = Some((false, tr("Enter a valid application (client) ID first.").to_string()));
            return;
        }
        self.ms_msg = None;
        self.ms_login = Some(msauth::start_login(self.http.clone(), cid));
    }

    /// The “Microsoft account” block: sign in with a licensed Minecraft account (device code flow).
    fn ms_block(&mut self, ui: &mut egui::Ui, accent: Color32) {
        let cid = msauth::client_id(&self.cfg.settings.ms_client_id);
        let cid_ok = msauth::valid_client_id(&cid);
        let builtin = self.cfg.settings.ms_client_id.trim().is_empty() && cid_ok;
        let state = self.ms_login.as_ref().map(|h| h.state());
        let (mut start, mut cancel) = (false, false);
        card_frame(false, accent).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr("Microsoft account")).size(17.0).strong().color(theme::text()));
            ui.label(muted(
                tr("Sign in with your licensed Minecraft account to play on online-mode servers. You sign in on Microsoft's own page: the launcher never sees your password."),
            ));
            ui.add_space(6.0);
            match &state {
                None => {
                    egui::CollapsingHeader::new(tr("Application (client) ID"))
                        .default_open(!cid_ok)
                        .show(ui, |ui| {
                            ui.label(muted(
                                tr("One-time setup: the ID of an Azure application that Mojang has approved. See README → Microsoft sign-in."),
                            ));
                            let changed = ui
                                .add(
                                    TextEdit::singleline(&mut self.cfg.settings.ms_client_id)
                                        .hint_text("00000000-0000-0000-0000-000000000000")
                                        .desired_width(380.0),
                                )
                                .changed();
                            if changed {
                                self.dirty = true;
                            }
                            if builtin {
                                ui.label(muted(tr("Using the application ID built into this build.")));
                            } else if !cid.is_empty() && !cid_ok {
                                ui.label(
                                    RichText::new(tr("This does not look like an application ID (a GUID like 00000000-0000-0000-0000-000000000000)."))
                                        .color(theme::WARN),
                                );
                            }
                        });
                    ui.add_space(4.0);
                    let r = ui
                        .add_enabled_ui(cid_ok, |ui| accent_btn(ui, tr("Sign in with Microsoft"), accent))
                        .inner;
                    if r.clicked() {
                        start = true;
                    }
                    if let Some((ok, m)) = &self.ms_msg {
                        ui.label(RichText::new(tr_dyn(m)).color(if *ok { accent } else { theme::DANGER }));
                    }
                }
                Some(msauth::LoginState::Waiting { user_code, url, expires_at }) => {
                    ui.label(tr("1. Open this page in your browser:"));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(url).color(accent));
                        if ui.button(tr("Open page")).clicked() {
                            open_url(url);
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(tr("2. Enter this code and finish the sign-in:"));
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(user_code)
                                .size(30.0)
                                .strong()
                                .monospace()
                                .color(theme::text()),
                        );
                        if ui.button(tr("Copy code")).clicked() {
                            let code = user_code.clone();
                            ui.ctx().output_mut(|o| o.copied_text = code);
                        }
                    });
                    let left = expires_at.saturating_sub(now());
                    ui.label(muted(tr_dyn(&format!(
                        "Waiting for you to finish… the code expires in {}:{:02}",
                        left / 60,
                        left % 60
                    ))));
                }
                Some(msauth::LoginState::Finishing) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("Signing in to Minecraft…"));
                    });
                }
                Some(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("Contacting Microsoft…"));
                    });
                }
            }
            if state.is_some() {
                ui.add_space(4.0);
                if ui.button(tr("Cancel")).clicked() {
                    cancel = true;
                }
            }
        });
        if start {
            self.start_ms_login();
        }
        if cancel {
            if let Some(h) = &self.ms_login {
                h.cancel();
            }
        }
    }

    fn page_accounts(&mut self, ui: &mut egui::Ui) {
        let accent = self.accent();
        let ctx = ui.ctx().clone();
        ui.heading(tr("Accounts"));
        self.ms_block(ui, accent);
        ui.add_space(12.0);
        ui.label(RichText::new(tr("Offline account")).size(17.0).strong().color(theme::text()));
        ui.label(muted(
            tr("Offline accounts work in singleplayer and on servers with online-mode=false. Licensed servers don't let them in."),
        ));
        let (mut add, mut add_temp) = (false, false);
        ui.horizontal(|ui| {
            let te = ui.add(
                TextEdit::singleline(&mut self.nick)
                    .hint_text(tr("Nickname: Latin letters, digits, _"))
                    .desired_width(260.0),
            );
            if accent_btn(ui, tr("Add"), accent).clicked()
                || (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                add = true;
            }
            if ui.button(tr("Temporary (24 hours)")).clicked() {
                add_temp = true;
            }
        });
        if add {
            self.add_account(false);
        }
        if add_temp {
            self.add_account(true);
        }
        if !self.msg.is_empty() && self.tab == Tab::Accounts {
            ui.label(RichText::new(tr_dyn(&self.msg)).color(theme::WARN));
        }
        ui.add_space(6.0);

        let accounts = self.cfg.accounts.clone();
        let (mut sel, mut del, mut toggle_skin): (Option<String>, Option<String>, Option<String>) =
            (None, None, None);
        let mut toggle_avatar: Option<String> = None;
        let mut avatar_pick: Option<(String, Option<String>)> = None; // (account, preset id; None = auto)
        let mut skin_action: Option<(String, bool)> = None; // (account, true = remove)
        let mut avatar_action: Option<(String, bool)> = None; // (account, true = remove the picture)
        let mut toggle_title: Option<String> = None;
        let mut title_action: Option<(String, Option<String>)> = None; // (account, Some(new name) = save, None = cancel)
        for a in &accounts {
            let selected = self.cfg.selected_account.as_deref() == Some(a.uuid.as_str());
            let face = self.face_of(a);
            card_frame(selected, accent).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    avatar(ui, &a.name, accent, 40.0, face);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(a.display_name()).size(17.0).color(theme::text()));
                        let kind = match a.expires_at {
                            Some(e) => {
                                let s = e.saturating_sub(now());
                                tr_dyn(&format!("temporary, {}h {}m left", s / 3600, (s % 3600) / 60))
                            }
                            None => account_kind(a),
                        };
                        // with a name of its own, the nickname is shown on the small line
                        ui.label(muted(if a.title.is_empty() { kind } else { format!("{}  •  {}", a.name, kind) }));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(tr("Delete")).clicked() {
                            del = Some(a.uuid.clone());
                        }
                        // the skin of a Microsoft account is changed on minecraft.net, not here
                        if !a.microsoft && ui.button(tr("Skin")).clicked() {
                            toggle_skin = Some(a.uuid.clone());
                        }
                        if ui.button(tr("Avatar")).clicked() {
                            toggle_avatar = Some(a.uuid.clone());
                        }
                        if ui.button(tr("Rename")).clicked() {
                            toggle_title = Some(a.uuid.clone());
                        }
                        if !selected && ui.button(tr("Select")).clicked() {
                            sel = Some(a.uuid.clone());
                        }
                    });
                });
            });
            if self.title_edit.as_deref() == Some(a.uuid.as_str()) {
                card_frame(false, accent).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(tr("Account name")).size(16.0).color(theme::text()));
                    ui.label(muted(
                        tr("The name is shown in the launcher only. The nickname in the game does not change."),
                    ));
                    let te = ui.add(
                        TextEdit::singleline(&mut self.title_input)
                            .hint_text(tr("Name, for example: main account"))
                            .char_limit(TITLE_MAX)
                            .desired_width(320.0),
                    );
                    ui.horizontal(|ui| {
                        let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if accent_btn(ui, tr("Save"), accent).clicked() || enter {
                            title_action = Some((a.uuid.clone(), Some(self.title_input.clone())));
                        }
                        if !a.title.is_empty() && ui.button(tr("Clear name")).clicked() {
                            title_action = Some((a.uuid.clone(), Some(String::new())));
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            title_action = Some((a.uuid.clone(), None));
                        }
                    });
                });
            }
            if self.avatar_edit.as_deref() == Some(a.uuid.as_str()) {
                card_frame(false, accent).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(tr("Account avatar")).size(16.0).color(theme::text()));
                    ui.label(muted(
                        tr("Pick a head for this account. It is shown in the launcher only. \"Auto\" uses the face of the account's skin, or the first letter of the nickname."),
                    ));
                    ui.add_space(4.0);
                    // an id that is not in the list (e.g. from another version) counts as "Auto"
                    let current = a
                        .avatar
                        .as_deref()
                        .filter(|id| avatar::PRESETS.iter().any(|p| p.id == *id));
                    let own_chosen = a.avatar.as_deref() == Some(avatar::CUSTOM_ID);
                    let own_tex = self.own_avatars.get(&a.uuid).map(|t| t.id());
                    ui.horizontal_wrapped(|ui| {
                        let auto_face = self.faces.get(&a.uuid).map(|t| t.id());
                        if avatar_tile(ui, auto_face, &a.name, tr("Auto"), current.is_none() && !own_chosen, accent).clicked() {
                            avatar_pick = Some((a.uuid.clone(), None));
                        }
                        if own_tex.is_some()
                            && avatar_tile(ui, own_tex, &a.name, tr("My picture"), own_chosen, accent).clicked()
                        {
                            avatar_pick = Some((a.uuid.clone(), Some(avatar::CUSTOM_ID.to_string())));
                        }
                        for p in avatar::PRESETS {
                            let tex = self.avatar_tex.get(p.id).map(|t| t.id());
                            let chosen = current == Some(p.id);
                            if avatar_tile(ui, tex, p.name, p.name, chosen, accent).clicked() {
                                avatar_pick = Some((a.uuid.clone(), Some(p.id.to_string())));
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label(muted(tr(avatar::CUSTOM_RULES)));
                    ui.horizontal(|ui| {
                        ui.add(
                            TextEdit::singleline(&mut self.avatar_path_input)
                                .hint_text(tr("Path to a picture or drag the file into the window"))
                                .desired_width(420.0),
                        );
                        if ui.button(tr("Apply")).clicked() {
                            avatar_action = Some((a.uuid.clone(), false));
                        }
                        if own_tex.is_some() && ui.button(tr("Remove picture")).clicked() {
                            avatar_action = Some((a.uuid.clone(), true));
                        }
                    });
                    if let Some((ok, m)) = &self.avatar_msg {
                        ui.label(RichText::new(tr_dyn(m)).color(if *ok { accent } else { theme::DANGER }));
                    }
                });
            }
            if !a.microsoft && self.skin_edit.as_deref() == Some(a.uuid.as_str()) {
                card_frame(false, accent).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(tr("Account skin")).size(16.0).color(theme::text()));
                    ui.label(muted(tr(skin::SKIN_RULES)));
                    ui.label(muted(
                        tr("In the game the skin is shown by the CustomSkinLoader mod; the launcher installs it itself. Requires an instance with Fabric, Quilt, Forge or NeoForge."),
                    ));
                    ui.horizontal(|ui| {
                        ui.add(
                            TextEdit::singleline(&mut self.skin_path_input)
                                .hint_text(tr("Path to a PNG or drag the file into the window"))
                                .desired_width(420.0),
                        );
                        if ui.button(tr("Apply")).clicked() {
                            skin_action = Some((a.uuid.clone(), false));
                        }
                        if skin::has(&a.uuid) && ui.button(tr("Remove skin")).clicked() {
                            skin_action = Some((a.uuid.clone(), true));
                        }
                    });
                    if let Some((ok, m)) = &self.skin_msg {
                        ui.label(RichText::new(tr_dyn(m)).color(if *ok { accent } else { theme::DANGER }));
                    }
                });
            }
        }
        if let Some(u) = sel {
            self.cfg.selected_account = Some(u);
            self.dirty = true;
        }
        if let Some(u) = toggle_avatar {
            self.avatar_edit = if self.avatar_edit.as_deref() == Some(u.as_str()) { None } else { Some(u) };
            self.avatar_msg = None;
        }
        if let Some(u) = toggle_title {
            if self.title_edit.as_deref() == Some(u.as_str()) {
                self.title_edit = None;
            } else {
                self.title_input = self
                    .cfg
                    .accounts
                    .iter()
                    .find(|a| a.uuid == u)
                    .map(|a| a.title.clone())
                    .unwrap_or_default();
                self.title_edit = Some(u);
            }
        }
        if let Some((u, text)) = title_action {
            if let Some(t) = text {
                if let Some(acc) = self.cfg.accounts.iter_mut().find(|a| a.uuid == u) {
                    acc.title = clean_title(&t);
                    self.dirty = true;
                }
            }
            self.title_edit = None;
        }
        if let Some((u, remove)) = avatar_action {
            self.apply_avatar(&ctx, &u, remove);
        }
        if let Some((u, id)) = avatar_pick {
            if let Some(acc) = self.cfg.accounts.iter_mut().find(|a| a.uuid == u) {
                acc.avatar = id;
                self.dirty = true;
            }
        }
        if let Some(u) = toggle_skin {
            self.skin_edit = if self.skin_edit.as_deref() == Some(u.as_str()) { None } else { Some(u) };
            self.skin_msg = None;
        }
        if let Some((u, remove)) = skin_action {
            self.apply_skin(&ctx, &u, remove);
        }
        if let Some(u) = del {
            avatar::remove_custom(&u);
            self.own_avatars.remove(&u);
            self.avatar_players.remove(&u);
            skin::remove(&u);
            msauth::forget(&u);
            self.faces.remove(&u);
            self.cfg.accounts.retain(|a| a.uuid != u);
            if self.cfg.selected_account.as_deref() == Some(u.as_str()) {
                self.cfg.selected_account = self.cfg.accounts.first().map(|a| a.uuid.clone());
            }
            self.dirty = true;
        }
        if accounts.is_empty() {
            ui.label(muted(tr("No accounts yet. Enter a nickname or create a temporary one with one click.")));
        }
    }

    // ---------- “Settings” page ----------

    fn page_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr("Settings"));
        let max_ram = self.sys_ram_mb.max(4096);
        let sys = self.sys_ram_mb;
        let mut ch = false;
        let accent_now = self.accent();
        let ctx = ui.ctx().clone();

        section(ui, tr("Game"), |ui| {
            let s = &mut self.cfg.settings;
            ui.label(tr("Default memory"));
            ch |= ui
                .add(egui::Slider::new(&mut s.ram_mb, 1024..=max_ram).step_by(256.0).suffix(tr(" MB")))
                .changed();
            ui.label(muted(tr_dyn(&format!("System: {:.1} GB", sys as f32 / 1024.0))));
            if s.ram_mb as f32 > sys as f32 * 0.75 {
                ui.label(
                    RichText::new(tr("That is more than 75% of the computer's memory — the system may run short."))
                        .color(theme::WARN),
                );
            }
            ui.label(tr("JVM arguments"));
            ch |= ui
                .add(TextEdit::singleline(&mut s.jvm_args).desired_width(f32::INFINITY))
                .changed();
            ui.horizontal(|ui| {
                ui.label(tr("Game window"));
                ch |= ui
                    .add(egui::Slider::new(&mut s.win_w, 640..=3840).text(tr("width")))
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.add_space(70.0);
                ch |= ui
                    .add(egui::Slider::new(&mut s.win_h, 480..=2160).text(tr("height")))
                    .changed();
            });
            ch |= ui.checkbox(&mut s.fullscreen, tr("Launch in fullscreen mode")).changed();
            ch |= ui
                .checkbox(&mut s.hide_launcher, tr("Minimize the launcher while the game is running"))
                .changed();
        });

        section(ui, "Java", |ui| {
            let s = &mut self.cfg.settings;
            ch |= ui
                .checkbox(&mut s.auto_java, tr("Pick and download Java automatically"))
                .changed();
            ui.label(muted(
                tr("For each game version the launcher will use the right Java (8, 17 or 21) from the system or download it itself."),
            ));
            ui.add_enabled_ui(!s.auto_java, |ui| {
                ch |= ui
                    .add(
                        TextEdit::singleline(&mut s.java_path)
                            .hint_text(tr("Path to java / javaw, for example C:\\Java\\bin\\java.exe"))
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
            });
        });

        section(ui, tr("Mods"), |ui| {
            let s = &mut self.cfg.settings;
            ui.horizontal(|ui| {
                ui.label(tr("Default source"));
                for src in [ModSource::Modrinth, ModSource::CurseForge] {
                    ch |= ui
                        .selectable_value(&mut s.mod_source, src, src.label())
                        .changed();
                }
            });
            ui.label(tr("CurseForge API key"));
            ch |= ui
                .add(
                    TextEdit::singleline(&mut s.curseforge_key)
                        .password(true)
                        .hint_text(tr("Free key: console.curseforge.com"))
                        .desired_width(f32::INFINITY),
                )
                .changed();
            ui.label(muted(tr("Modrinth works without a key.")));
        });

        section(ui, tr("Appearance"), |ui| {
            let s = &mut self.cfg.settings;
            ui.label(tr("Interface color"));
            ui.horizontal_wrapped(|ui| {
                for (i, (name, col)) in theme::ACCENTS.iter().enumerate() {
                    let sel = !s.use_custom_accent && s.accent == i;
                    if swatch(ui, *col, sel, tr(*name)).clicked() {
                        s.accent = i;
                        s.use_custom_accent = false;
                        ch = true;
                    }
                }
                ui.add_space(8.0);
                ui.label(tr("Custom color:"));
                let mut rgb = s.custom_accent;
                if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
                    s.custom_accent = rgb;
                    s.use_custom_accent = true;
                    ch = true;
                }
                ui.label(muted(format!(
                    "#{:02X}{:02X}{:02X}",
                    s.custom_accent[0], s.custom_accent[1], s.custom_accent[2]
                )));
            });

            ui.add_space(4.0);
            ui.label(tr("Background"));
            ui.horizontal_wrapped(|ui| {
                for (i, p) in theme::PALETTES.iter().enumerate() {
                    if palette_card(ui, p, s.palette == i, accent_now).clicked() {
                        s.palette = i;
                        ch = true;
                    }
                }
            });

            ui.add_space(4.0);
            ui.label(tr("Corner style"));
            ui.horizontal(|ui| {
                for (label, v) in [(tr("Sharp"), 0u32), (tr("Soft"), 1), (tr("Round"), 2)] {
                    if ui.selectable_label(s.radius == v, label).clicked() {
                        s.radius = v;
                        ch = true;
                    }
                }
            });
            ch |= ui
                .checkbox(&mut s.glow, tr("Accent color glow at the top of the page"))
                .changed();

            ui.add_space(4.0);
            ui.label(tr("Interface scale"));
            ui.horizontal(|ui| {
                for (label, v) in [("90%", 0.9_f32), ("100%", 1.0), ("110%", 1.1), ("125%", 1.25), ("150%", 1.5)] {
                    if ui.selectable_label((s.ui_scale - v).abs() < 0.01, label).clicked() {
                        s.ui_scale = v;
                        ch = true;
                    }
                }
            });
            ui.add_space(4.0);
            let font_label = match fonts::find(&s.font) {
                Some(f) => format!("{} ({})", f.label, f.style),
                None => tr("Standard").to_string(),
            };
            egui::ComboBox::from_label(tr("Font"))
                .selected_text(font_label)
                .width(260.0)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(fonts::find(&s.font).is_none(), tr("Standard")).clicked() {
                        s.font = String::new();
                        ch = true;
                    }
                    for f in fonts::FONTS.iter() {
                        let name = format!("{} ({})", f.label, f.style);
                        if ui.selectable_label(s.font == f.id, name).clicked() {
                            s.font = f.id.to_string();
                            ch = true;
                        }
                    }
                });
            ui.label(muted("The quick brown fox jumps over the lazy dog 0123456789  •  Съешь ещё этих мягких французских булок  •  Їжак, ґанок, є"));
            if ui.button(tr("Reset appearance")).clicked() {
                s.font = String::new();
                s.use_custom_accent = false;
                s.accent = 0;
                s.palette = 0;
                s.ui_scale = 1.0;
                s.radius = 1;
                s.glow = true;
                ch = true;
            }
        });

        let mut act: Option<(CustomKind, bool)> = None; // (what, true = remove)
        let (has_bg, has_icon) = (self.cfg.settings.has_bg, self.cfg.settings.has_icon);
        section(ui, tr("Custom images"), |ui| {
            ui.label(tr("Interface background"));
            ui.label(muted(tr(custom::BG_RULES)));
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.bg_path_input)
                        .hint_text(tr("Path to a file or drag an image into the window"))
                        .desired_width(420.0),
                );
                if ui.button(tr("Apply")).clicked() {
                    act = Some((CustomKind::Background, false));
                }
                if has_bg && ui.button(tr("Remove background")).clicked() {
                    act = Some((CustomKind::Background, true));
                }
            });
            if has_bg {
                ch |= ui
                    .add(egui::Slider::new(&mut self.cfg.settings.bg_dim, 0..=95).text(tr("dimming")).suffix("%"))
                    .changed();
            }
            ui.separator();
            ui.label(tr("Launcher icon"));
            ui.label(muted(tr(custom::ICON_RULES)));
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.icon_path_input)
                        .hint_text(tr("Path to a file or drag an image into the window"))
                        .desired_width(420.0),
                );
                if ui.button(tr("Apply")).clicked() {
                    act = Some((CustomKind::Icon, false));
                }
                if has_icon && ui.button(tr("Restore default")).clicked() {
                    act = Some((CustomKind::Icon, true));
                }
            });
            if let Some((ok, msg)) = &self.custom_msg {
                ui.label(RichText::new(tr_dyn(msg)).color(if *ok { accent_now } else { theme::DANGER }));
            }
        });
        if let Some((kind, remove)) = act {
            if remove {
                self.clear_custom(&ctx, kind);
            } else {
                let path = match kind {
                    CustomKind::Background => self.bg_path_input.clone(),
                    CustomKind::Icon => self.icon_path_input.clone(),
                    CustomKind::Skin | CustomKind::Avatar => String::new(),
                };
                self.set_custom(&ctx, kind, &path);
            }
        }

        section(ui, tr("Language"), |ui| {
            ui.horizontal(|ui| {
                for l in i18n::Lang::all() {
                    if ui
                        .selectable_value(&mut self.cfg.settings.language, l, l.label())
                        .changed()
                    {
                        i18n::set(l);
                        ch = true;
                    }
                }
            });
        });

        let mut check_now = false;
        section(ui, tr("Updates"), |ui| {
            if ui
                .checkbox(
                    &mut self.cfg.settings.check_updates,
                    tr("Check for a new launcher version when it starts"),
                )
                .changed()
            {
                ch = true;
            }
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!self.update_checking, |ui| {
                    if ui.button(tr("Check now")).clicked() {
                        check_now = true;
                    }
                });
                if self.update_checking {
                    ui.spinner();
                }
            });
            if let Some((ok, m)) = &self.update_msg {
                ui.label(RichText::new(tr_dyn(m)).color(if *ok { accent_now } else { theme::DANGER }));
            }
            if let Some(rel) = self.update_info.clone() {
                if ui.button(tr("Open the release page")).clicked() {
                    open_url(&rel.url);
                }
            }
            ui.label(muted(
                tr("Only a notice with a link is shown. Nothing is downloaded or installed automatically."),
            ));
        });
        if check_now {
            self.start_launcher_update_check(true);
        }

        section(ui, tr("Data"), |ui| {
            ui.label(muted(data_dir().display().to_string()));
            ui.horizontal(|ui| {
                if ui.button(tr("Open data folder")).clicked() {
                    open_path(&data_dir());
                }
                if ui.button(tr("Open logs folder")).clicked() {
                    open_path(&logs_dir());
                }
            });
            ui.label(muted(tr("Launch logs: logs/launches. When the game crashes, everything needed is copied to logs/crashes.")));
        });

        ui.label(muted(tr_dyn(&format!("Ferrum Launcher v{VERSION}  •  MIT license"))));
        if ch {
            self.dirty = true;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let key = (self.accent(), self.cfg.settings.palette, self.cfg.settings.radius);
        if key != self.applied {
            theme::set_palette(self.cfg.settings.palette);
            theme::set_radius(self.cfg.settings.radius);
            theme::apply(ctx, key.0);
            self.applied = key;
        }
        if self.cfg.settings.font != self.applied_font {
            fonts::apply(ctx, &self.cfg.settings.font);
            self.applied_font = self.cfg.settings.font.clone();
        }
        if (self.cfg.settings.ui_scale - self.applied_zoom).abs() > 0.001 {
            ctx.set_zoom_factor(self.cfg.settings.ui_scale);
            self.applied_zoom = self.cfg.settings.ui_scale;
        }
        if self.cfg.settings.accepted_terms != terms::TERMS_VERSION {
            self.terms_screen(ctx);
            return;
        }
        // dragging files into the window
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if let Some(p) = dropped.into_iter().next() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if ext == "mrpack" || ext == "zip" {
                self.open_import(p.to_string_lossy().to_string());
            } else {
                self.pending_drop = Some(p);
                self.tab = Tab::Settings;
            }
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            let r = ctx.screen_rect();
            painter.rect_filled(r, 0.0, Color32::from_black_alpha(170));
            painter.rect_stroke(r.shrink(14.0), 18.0, Stroke::new(3.0, self.accent()));
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                tr("Drop the file: an image (background, icon, skin) or a modpack (.mrpack, .zip)"),
                FontId::proportional(22.0),
                Color32::WHITE,
            );
        }
        self.poll_icons(ctx);
        self.poll(ctx);
        self.tick_animations(ctx);

        let snap = self.progress.as_ref().map(|p| p.snapshot());
        if let Some(s) = &snap {
            if s.running && !self.prev_running && self.cfg.settings.hide_launcher {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            self.prev_running = s.running;
        }

        // play time: while the game runs we add it every 30 s, on exit we reconcile the exact value
        if let Some(sn) = &snap {
            if let (Some(start), Some(id)) = (sn.play_started, self.running_inst.clone()) {
                if sn.running {
                    let elapsed = now().saturating_sub(start);
                    if elapsed >= self.counted_secs + 30 {
                        self.add_playtime(&id, elapsed - self.counted_secs);
                        self.counted_secs = elapsed;
                    }
                } else {
                    self.add_playtime(&id, sn.played_secs.saturating_sub(self.counted_secs));
                    self.running_inst = None;
                    self.counted_secs = 0;
                }
            }
        }

        self.sidebar(ctx);
        self.bottom_bar(ctx, snap.as_ref());
        self.central(ctx);
        self.form_window(ctx);
        self.confirm_window(ctx);
        self.error_window(ctx, snap.as_ref());
        self.drop_window(ctx);
        self.import_window(ctx);
        self.export_window(ctx);
        self.shot_viewer(ctx);

        if self.dirty {
            self.cfg.save();
            self.dirty = false;
        }
        let busy = snap.as_ref().map_or(false, |s| s.busy || s.running)
            || self.mod_busy
            || self.import_progress.is_some()
            || self.export_progress.is_some()
            || self.ms_login.is_some()
            || self.versions_loading;
        if busy {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}

// ---------- small UI helpers ----------

fn accent_btn(ui: &mut egui::Ui, text: &str, accent: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .strong()
                .color(theme::on_accent(accent)),
        )
        .fill(accent)
        .rounding(theme::round(10.0))
        .min_size(vec2(0.0, 34.0)),
    )
}

/// What kind of account this is, for the labels.
fn account_kind(a: &Account) -> String {
    if a.microsoft {
        tr("Microsoft account").to_string()
    } else if a.expires_at.is_some() {
        tr("temporary account").to_string()
    } else {
        tr("offline account").to_string()
    }
}

fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(theme::muted())
}

fn card_frame(selected: bool, accent: Color32) -> Frame {
    Frame::none()
        .fill(theme::card())
        .rounding(theme::round(14.0))
        .inner_margin(Margin::same(16.0))
        .stroke(Stroke::new(
            if selected { 2.0 } else { 1.0 },
            if selected { accent } else { theme::border() },
        ))
}

fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    Frame::none()
        .fill(theme::card())
        .rounding(theme::round(14.0))
        .inner_margin(Margin::same(18.0))
        .stroke(Stroke::new(1.0, theme::border()))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).size(18.0).strong());
            ui.add_space(2.0);
            add(ui);
        });
    ui.add_space(4.0);
}

fn avatar(ui: &mut egui::Ui, name: &str, color: Color32, size: f32, face: Option<egui::TextureId>) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_avatar(ui.painter(), rect, name, color, face);
}

/// The icon of a mod (in the search results or in the list of installed files); a letter on a plain
/// square until the picture arrives or if the mod has none. `dim` is for disabled files.
fn mod_icon(ui: &mut egui::Ui, title: &str, tex: Option<egui::TextureId>, size: f32, dim: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let painter = ui.painter();
    match tex {
        Some(tid) => {
            let tint = if dim { Color32::from_white_alpha(90) } else { Color32::WHITE };
            painter.image(
                tid,
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                tint,
            );
        }
        None => {
            painter.rect_filled(rect, theme::round(6.0), theme::surface());
            let letter = title
                .chars()
                .next()
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "?".to_string());
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                letter,
                FontId::proportional(size * 0.45),
                theme::muted(),
            );
        }
    }
}

/// A clickable tile of the avatar picker: the picture, a name under it and a frame when chosen.
fn avatar_tile(
    ui: &mut egui::Ui,
    face: Option<egui::TextureId>,
    name: &str,
    label: &str,
    chosen: bool,
    accent: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(76.0, 92.0), Sense::click());
    let painter = ui.painter();
    if chosen {
        painter.rect_filled(rect, theme::round(10.0), accent.gamma_multiply(0.2));
    } else if resp.hovered() {
        painter.rect_filled(rect, theme::round(10.0), theme::hover());
    }
    painter.rect_stroke(
        rect,
        theme::round(10.0),
        Stroke::new(if chosen { 2.0 } else { 1.0 }, if chosen { accent } else { theme::border() }),
    );
    let pic = egui::Rect::from_min_size(rect.min + vec2(10.0, 8.0), vec2(56.0, 56.0));
    paint_avatar(painter, pic, name, accent, face);
    painter.text(
        egui::pos2(rect.center().x, rect.max.y - 14.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.0),
        theme::text(),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn paint_avatar(
    painter: &egui::Painter,
    rect: egui::Rect,
    name: &str,
    color: Color32,
    face: Option<egui::TextureId>,
) {
    let size = rect.width();
    if let Some(tid) = face {
        painter.image(
            tid,
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, theme::border()));
        return;
    }
    painter.circle_filled(rect.center(), size / 2.0, color);
    let letter = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string());
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        letter,
        FontId::proportional(size * 0.5),
        theme::on_accent(color),
    );
}


// ---------- custom-drawn UI elements ----------

fn accent_of(s: &Settings) -> Color32 {
    if s.use_custom_accent {
        Color32::from_rgb(s.custom_accent[0], s.custom_accent[1], s.custom_accent[2])
    } else {
        theme::accent(s.accent)
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Grid,
    Download,
    User,
    Sliders,
    Layers,
    Image,
}

fn paint_icon(p: &egui::Painter, icon: Icon, c: egui::Pos2, col: Color32) {
    let st = Stroke::new(1.8, col);
    match icon {
        Icon::Grid => {
            for (dx, dy) in [(-6.0, -6.0), (1.0, -6.0), (-6.0, 1.0), (1.0, 1.0)] {
                p.rect_filled(egui::Rect::from_min_size(c + vec2(dx, dy), vec2(5.5, 5.5)), 1.6, col);
            }
        }
        Icon::Download => {
            p.line_segment([c + vec2(0.0, -7.0), c + vec2(0.0, 3.0)], st);
            p.line_segment([c + vec2(-4.5, -1.5), c + vec2(0.0, 3.0)], st);
            p.line_segment([c + vec2(4.5, -1.5), c + vec2(0.0, 3.0)], st);
            p.line_segment([c + vec2(-7.0, 7.0), c + vec2(7.0, 7.0)], st);
        }
        Icon::User => {
            p.circle_filled(c + vec2(0.0, -4.0), 4.0, col);
            p.rect_filled(
                egui::Rect::from_min_size(c + vec2(-7.0, 2.0), vec2(14.0, 6.0)),
                egui::Rounding { nw: 7.0, ne: 7.0, sw: 1.5, se: 1.5 },
                col,
            );
        }
        Icon::Sliders => {
            for (y, x) in [(-5.0, -3.0), (0.0, 3.0), (5.0, -1.0)] {
                p.line_segment([c + vec2(-7.0, y), c + vec2(7.0, y)], st);
                p.circle_filled(c + vec2(x, y), 2.6, col);
            }
        }
        Icon::Layers => {
            for dy in [-6.5, -1.5, 3.5] {
                p.rect_filled(egui::Rect::from_min_size(c + vec2(-7.0, dy), vec2(14.0, 3.2)), 1.5, col);
            }
        }
        Icon::Image => {
            p.rect_stroke(egui::Rect::from_center_size(c, vec2(16.0, 13.0)), 2.5, st);
            p.circle_filled(c + vec2(-3.0, -2.0), 1.8, col);
            p.line_segment([c + vec2(-7.0, 4.0), c + vec2(-2.0, 0.0)], st);
            p.line_segment([c + vec2(-2.0, 0.0), c + vec2(2.0, 3.0)], st);
            p.line_segment([c + vec2(2.0, 3.0), c + vec2(4.0, 1.5)], st);
        }
    }
}

fn nav_item(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool, accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let t = ui.ctx().animate_bool(resp.id, resp.hovered());
    let fg = if selected { theme::on_accent(accent) } else { theme::text() };
    {
        let p = ui.painter();
        if selected {
            p.rect_filled(rect.expand(2.0), theme::round(14.0), accent.linear_multiply(0.18));
            p.rect_filled(rect, theme::round(12.0), accent);
        } else if t > 0.01 {
            p.rect_filled(rect, theme::round(12.0), theme::hover().linear_multiply(t));
        }
        paint_icon(p, icon, egui::pos2(rect.left() + 26.0, rect.center().y), fg);
        p.text(
            egui::pos2(rect.left() + 50.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(16.0),
            fg,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn loader_color(l: Loader) -> Color32 {
    match l {
        Loader::Vanilla => Color32::from_rgb(96, 190, 110),
        Loader::Fabric => Color32::from_rgb(214, 186, 134),
        Loader::Quilt => Color32::from_rgb(167, 123, 216),
        Loader::Forge => Color32::from_rgb(120, 150, 205),
        Loader::NeoForge => Color32::from_rgb(240, 150, 60),
    }
}

fn paint_chip(p: &egui::Painter, pos: egui::Pos2, text: &str, fg: Color32, bg: Color32) -> f32 {
    let g = p.layout_no_wrap(text.to_string(), FontId::proportional(12.5), fg);
    let size = g.size() + vec2(16.0, 8.0);
    p.rect_filled(egui::Rect::from_min_size(pos, size), theme::round(8.0), bg);
    p.galley(pos + vec2(8.0, 4.0), g, fg);
    size.x
}

fn ago(ts: u64) -> String {
    if ts == 0 {
        return tr("never launched").to_string();
    }
    let d = now().saturating_sub(ts);
    if d < 60 {
        tr("just now").to_string()
    } else if d < 3600 {
        tr_dyn(&format!("{} min ago", d / 60))
    } else if d < 86400 {
        tr_dyn(&format!("{}h ago", d / 3600))
    } else {
        tr_dyn(&format!("{}d ago", d / 86400))
    }
}

fn instance_card(
    ui: &mut egui::Ui,
    inst: &Instance,
    ram_mb: u32,
    selected: bool,
    accent: Color32,
) -> egui::Response {
    let (rect0, resp) = ui.allocate_exact_size(vec2(268.0, 142.0), Sense::click());
    let t = ui.ctx().animate_bool(resp.id, resp.hovered());
    let st = ui.ctx().animate_bool(resp.id.with("sel"), selected);
    let rect = rect0.translate(vec2(0.0, -2.0 * t));
    {
        let p = ui.painter();
        p.rect_filled(
            rect.translate(vec2(0.0, 4.0)),
            theme::round(16.0),
            Color32::from_black_alpha((34.0 + 36.0 * t) as u8),
        );
        p.rect_filled(rect, theme::round(16.0), theme::card().lerp_to_gamma(theme::hover(), t * 0.6));
        let border = theme::border().lerp_to_gamma(accent, st.max(t * 0.5));
        p.rect_stroke(rect, theme::round(16.0), Stroke::new(1.0 + st, border));

        // emblem with the first letter
        let em = egui::Rect::from_min_size(rect.min + vec2(16.0, 16.0), vec2(48.0, 48.0));
        p.rect_filled(em, theme::round(13.0), accent.linear_multiply(0.22));
        let letter = inst
            .name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string());
        p.text(em.center(), Align2::CENTER_CENTER, letter, FontId::proportional(24.0), accent);

        let mut name: String = inst.name.chars().take(20).collect();
        if inst.name.chars().count() > 20 {
            name.push('…');
        }
        p.text(
            rect.min + vec2(76.0, 16.0),
            Align2::LEFT_TOP,
            name,
            FontId::proportional(17.0),
            theme::text(),
        );
        // on light palettes the loader tags are darker, otherwise they can't be read
        let lc = {
            let c = loader_color(inst.loader);
            if theme::is_light() {
                Color32::from_rgb((c.r() as f32 * 0.62) as u8, (c.g() as f32 * 0.62) as u8, (c.b() as f32 * 0.62) as u8)
            } else {
                c
            }
        };
        let w = paint_chip(
            p,
            rect.min + vec2(76.0, 42.0),
            &inst.mc_version,
            theme::muted(),
            theme::surface(),
        );
        paint_chip(
            p,
            rect.min + vec2(76.0 + w + 6.0, 42.0),
            inst.loader.label(),
            lc,
            Color32::from_rgba_unmultiplied(lc.r(), lc.g(), lc.b(), 46),
        );
        p.text(
            rect.min + vec2(16.0, 88.0),
            Align2::LEFT_TOP,
            tr_dyn(&format!("Played: {}", fmt_playtime(inst.playtime_secs))),
            FontId::proportional(13.0),
            theme::text(),
        );
        p.text(
            rect.min + vec2(16.0, 110.0),
            Align2::LEFT_TOP,
            tr_dyn(&format!("Memory {:.1} GB  •  {}", ram_mb as f32 / 1024.0, ago(inst.last_played))),
            FontId::proportional(12.5),
            theme::muted(),
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn add_card(ui: &mut egui::Ui, accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(268.0, 142.0), Sense::click());
    let t = ui.ctx().animate_bool(resp.id, resp.hovered());
    {
        let p = ui.painter();
        p.rect_filled(rect, theme::round(16.0), accent.linear_multiply(0.05 + 0.07 * t));
        p.rect_stroke(rect, theme::round(16.0), Stroke::new(1.5, theme::border().lerp_to_gamma(accent, t)));
        let c = rect.center() - vec2(0.0, 10.0);
        let st = Stroke::new(2.5, accent);
        p.line_segment([c + vec2(-10.0, 0.0), c + vec2(10.0, 0.0)], st);
        p.line_segment([c + vec2(0.0, -10.0), c + vec2(0.0, 10.0)], st);
        p.text(
            rect.center() + vec2(0.0, 28.0),
            Align2::CENTER_CENTER,
            tr("New instance"),
            FontId::proportional(15.0),
            theme::muted().lerp_to_gamma(accent, t),
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn play_button(ui: &mut egui::Ui, text: &str, enabled: bool, accent: Color32) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(224.0, 58.0), sense);
    let t = ui.ctx().animate_bool(resp.id, enabled && resp.hovered());
    {
        let p = ui.painter();
        let fill = if enabled {
            accent.lerp_to_gamma(Color32::WHITE, t * 0.14)
        } else {
            theme::surface()
        };
        let fg = if enabled { theme::on_accent(accent) } else { theme::muted() };
        if enabled {
            p.rect_filled(rect.expand(3.0 + 3.0 * t), theme::round(19.0), accent.linear_multiply(0.16 + 0.12 * t));
        }
        p.rect_filled(rect, theme::round(15.0), fill);
        let mut cx = rect.center().x;
        if enabled {
            let c = egui::pos2(rect.left() + 54.0, rect.center().y);
            p.add(egui::Shape::convex_polygon(
                vec![c + vec2(-6.0, -10.0), c + vec2(-6.0, 10.0), c + vec2(10.0, 0.0)],
                fg,
                Stroke::NONE,
            ));
            cx += 12.0;
        }
        p.text(
            egui::pos2(cx, rect.center().y),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(20.0),
            fg,
        );
    }
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn swatch(ui: &mut egui::Ui, col: Color32, selected: bool, name: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
    {
        let p = ui.painter();
        p.circle_filled(rect.center(), 13.0, col);
        if selected {
            p.circle_stroke(rect.center(), 16.5, Stroke::new(2.0, theme::text()));
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(name)
}

fn palette_card(ui: &mut egui::Ui, pal: &theme::Palette, selected: bool, accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(116.0, 98.0), Sense::click());
    {
        let p = ui.painter();
        let prev = egui::Rect::from_min_size(rect.min, vec2(116.0, 74.0));
        p.rect_filled(prev, 12.0, pal.bg);
        p.rect_filled(
            egui::Rect::from_min_size(prev.min, vec2(30.0, 74.0)),
            egui::Rounding { nw: 12.0, sw: 12.0, ne: 0.0, se: 0.0 },
            pal.sidebar,
        );
        p.rect_filled(egui::Rect::from_min_size(prev.min + vec2(40.0, 12.0), vec2(64.0, 24.0)), 7.0, pal.card);
        p.rect_filled(egui::Rect::from_min_size(prev.min + vec2(40.0, 46.0), vec2(38.0, 10.0)), 5.0, accent);
        p.rect_stroke(
            prev,
            12.0,
            Stroke::new(if selected { 2.5 } else { 1.0 }, if selected { accent } else { theme::border() }),
        );
        p.text(
            egui::pos2(rect.center().x, rect.bottom() - 10.0),
            Align2::CENTER_CENTER,
            tr(pal.name),
            FontId::proportional(13.5),
            if selected { theme::text() } else { theme::muted() },
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// The sooner of two waiting times.
fn earliest(a: Option<std::time::Duration>, b: Option<std::time::Duration>) -> Option<std::time::Duration> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, None) => x,
        (None, y) => y,
    }
}
