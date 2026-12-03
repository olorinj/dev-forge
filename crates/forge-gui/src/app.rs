//! Main `egui` application implementing Adaptive Context Toolbars, Persistent Bottom Dock,
//! Contextual Help with Anvil illustration, and 4 operational views.

use crate::i18n::Language;
use crate::state::{
    is_safe_path_arg, load_preferences, load_recent_projects, open_in_file_manager,
    probe_environment_snapshot, reset_preferences, resolve_active_language, save_preferences,
    save_recent_project, BoundedLog, DetectedProject, EnvironmentSnapshot, GuiPreferences,
    RunningTask, TaskEvent, VmState, MAX_LOG_LINES,
};
use crate::theme::{apply_theme, configure_fonts, ThemeTokens};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Key, Layout, Margin, RichText, Stroke, TextureHandle,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub const ICON_PNG_BYTES: &[u8] = include_bytes!("../assets/icon.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Build,
    Vms,
    Boxes,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PickerTarget {
    Project,
    BoxOut,
    Staging,
}

struct FolderPickerState {
    target: PickerTarget,
    current_dir: PathBuf,
    entries: Vec<PathBuf>,
}

impl FolderPickerState {
    fn open(target: PickerTarget, start: &Path) -> Self {
        let dir = if start.is_dir() {
            start.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
        };
        let mut s = Self {
            target,
            current_dir: dir,
            entries: Vec::new(),
        };
        s.refresh();
        s
    }

    fn refresh(&mut self) {
        let mut dirs = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&self.current_dir) {
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if p.is_dir() && !name.starts_with('.') {
                    dirs.push(p);
                }
            }
        }
        dirs.sort();
        self.entries = dirs;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastOutcome {
    Idle,
    Success,
    Failed,
}

pub struct ForgeGuiApp {
    prefs: GuiPreferences,
    active_lang: Language,
    active_tab: ActiveTab,
    clean_canvas: bool,
    help_open: bool,
    clamped_window_once: bool,

    // Build controls (initialized from prefs)
    recent_projects: Vec<PathBuf>,
    project: DetectedProject,
    target: String,
    component: String,
    package: String,
    profile: String,
    keep_vm: bool,
    clean_before_build: bool,

    // VMs & Boxes context selection
    selected_vm: String,
    env_snapshot: EnvironmentSnapshot,
    snapshot_rx: Option<Receiver<EnvironmentSnapshot>>,

    // Async execution & bounded 500-line FIFO log
    running_task: Option<RunningTask>,
    last_outcome: LastOutcome,
    logs: BoundedLog,

    // Assets & modals
    anvil_texture: Option<TextureHandle>,
    folder_picker: Option<FolderPickerState>,
}

impl ForgeGuiApp {
    pub fn new(cc: &eframe::CreationContext<'_>, reset_cfg: bool) -> Self {
        configure_fonts(&cc.egui_ctx);

        let prefs = if reset_cfg {
            reset_preferences()
        } else {
            load_preferences()
        };
        let active_lang = resolve_active_language(&prefs);
        apply_theme(&cc.egui_ctx, prefs.dark_mode);

        let recent_projects = load_recent_projects();
        let initial_path = recent_projects
            .first()
            .cloned()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let project = DetectedProject::inspect(&initial_path);

        let anvil_texture = load_anvil_texture(&cc.egui_ctx);

        let mut app = Self {
            target: prefs.default_target.clone(),
            component: prefs.default_component.clone(),
            package: prefs.default_package.clone(),
            profile: prefs.default_profile.clone(),
            keep_vm: prefs.keep_vm,
            clean_before_build: prefs.clean_before_build,
            prefs,
            active_lang,
            active_tab: ActiveTab::Build,
            clean_canvas: false,
            help_open: false,
            clamped_window_once: false,
            recent_projects,
            project,
            selected_vm: "forge-linux".to_string(),
            env_snapshot: EnvironmentSnapshot::default(),
            snapshot_rx: None,
            running_task: None,
            last_outcome: LastOutcome::Idle,
            logs: BoundedLog::new(),
            anvil_texture,
            folder_picker: None,
        };

        app.logs.push(format!(
            "[dev-forge-gui v1.0.0] {}",
            app.active_lang.tr().status_ready
        ));
        app.trigger_env_refresh(cc.egui_ctx.clone());
        app
    }

    fn trigger_env_refresh(&mut self, ctx: egui::Context) {
        if self.snapshot_rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.snapshot_rx = Some(rx);
        std::thread::spawn(move || {
            let snap = probe_environment_snapshot();
            let _ = tx.send(snap);
            ctx.request_repaint();
        });
    }

    fn set_project(&mut self, path: PathBuf) {
        self.recent_projects = save_recent_project(&path);
        self.project = DetectedProject::inspect(&path);
    }

    fn start_cli_task(&mut self, label: &str, args: Vec<String>, ctx: &egui::Context) {
        if self.running_task.is_some() {
            return;
        }
        self.prefs.dock_log_open = true;
        self.logs
            .push(format!("$ dev-forge-cli {}", args.join(" ")));
        match RunningTask::spawn(label.to_string(), args, ctx.clone()) {
            Ok(task) => {
                self.running_task = Some(task);
                self.last_outcome = LastOutcome::Idle;
            }
            Err(err) => {
                self.logs.push(format!("[ERROR] {err}"));
                self.last_outcome = LastOutcome::Failed;
            }
        }
    }

    fn start_build(&mut self, ctx: &egui::Context) {
        let proj_str = self.project.path.to_string_lossy().to_string();
        if !is_safe_path_arg(&proj_str) {
            self.logs.push("[ERROR] Ruta de proyecto no válida.");
            self.last_outcome = LastOutcome::Failed;
            return;
        }
        let mut args = vec![
            "build".to_string(),
            "-p".to_string(),
            proj_str,
            "-t".to_string(),
            self.target.clone(),
            "--component".to_string(),
            self.component.clone(),
            "--package".to_string(),
            self.package.clone(),
            "--profile".to_string(),
            self.profile.clone(),
        ];
        if self.keep_vm {
            args.push("--keep-vm".to_string());
        }
        if self.clean_before_build {
            args.push("--clean".to_string());
        }
        let label = format!("build {}", self.project.name);
        self.start_cli_task(&label, args, ctx);
    }

    fn poll_background_channels(&mut self, ctx: &egui::Context) {
        if let Some(ref rx) = self.snapshot_rx {
            if let Ok(snap) = rx.try_recv() {
                self.env_snapshot = snap;
                self.snapshot_rx = None;
            }
        }

        let mut finished: Option<bool> = None;
        if let Some(ref task) = self.running_task {
            while let Ok(ev) = task.rx.try_recv() {
                match ev {
                    TaskEvent::Line(line) => self.logs.push(line),
                    TaskEvent::Finished(ok) => finished = Some(ok),
                }
            }
        }

        if let Some(ok) = finished {
            self.running_task = None;
            self.last_outcome = if ok {
                LastOutcome::Success
            } else {
                LastOutcome::Failed
            };
            self.project = DetectedProject::inspect(&self.project.path);
            self.trigger_env_refresh(ctx.clone());
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(Key::F5)) && self.running_task.is_none() {
            self.start_build(ctx);
        }
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.clean_canvas = !self.clean_canvas;
        }
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help_open = !self.help_open;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.help_open = false;
            self.folder_picker = None;
        }
    }

    fn render_tier1_toolbar(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        egui::TopBottomPanel::top("tier1_universal_toolbar")
            .exact_height(42.0)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.bg_surface)
                    .inner_margin(Margin::symmetric(12, 6))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Left: Anvil emblem + Brand + Project selector + Quick Build
                    if let Some(ref tex) = self.anvil_texture {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(24.0, 24.0))
                                .corner_radius(CornerRadius::same(5)),
                        );
                    }
                    ui.label(RichText::new("dev-forge").strong().size(15.5));
                    ui.label(
                        RichText::new("v1.0.0")
                            .size(11.0)
                            .color(tokens.accent)
                            .monospace(),
                    );
                    ui.separator();

                    ui.label(RichText::new(tr.project_label).color(tokens.text_muted));
                    let mut chosen_proj: Option<PathBuf> = None;
                    egui::ComboBox::from_id_salt("tier1_project_combo")
                        .width(210.0)
                        .selected_text(RichText::new(&self.project.name).strong())
                        .show_ui(ui, |ui| {
                            for p in &self.recent_projects {
                                let label = p.display().to_string();
                                if ui
                                    .selectable_label(p == &self.project.path, label)
                                    .clicked()
                                {
                                    chosen_proj = Some(p.clone());
                                }
                            }
                        });
                    if let Some(p) = chosen_proj {
                        self.set_project(p);
                    }

                    if ui.button(tr.browse_btn).clicked() {
                        self.folder_picker = Some(FolderPickerState::open(
                            PickerTarget::Project,
                            &self.project.path,
                        ));
                    }

                    let can_build = self.running_task.is_none();
                    if ui
                        .add_enabled(
                            can_build,
                            egui::Button::new(
                                RichText::new(tr.build_shortcut_btn)
                                    .color(tokens.accent_text)
                                    .strong(),
                            )
                            .fill(tokens.accent),
                        )
                        .clicked()
                    {
                        self.start_build(ctx);
                    }

                    // Right-aligned controls: [❔ Help] at far-right, preceded by Theme, Clean Canvas, Language
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Far-right invariant: single persistent contextual Help button (`❔`)
                        if ui
                            .button(RichText::new("❔").strong())
                            .on_hover_text(tr.help_tip)
                            .clicked()
                        {
                            self.help_open = !self.help_open;
                        }

                        // Theme toggle immediately preceding Help
                        let theme_icon = if self.prefs.dark_mode { "☀" } else { "🌙" };
                        let theme_tip = if self.prefs.dark_mode {
                            tr.theme_light_tip
                        } else {
                            tr.theme_dark_tip
                        };
                        if ui.button(theme_icon).on_hover_text(theme_tip).clicked() {
                            self.prefs.dark_mode = !self.prefs.dark_mode;
                            let _ = save_preferences(&self.prefs);
                        }

                        // Clean Canvas toggle (F11)
                        if ui.button("⛶").on_hover_text(tr.clean_canvas_tip).clicked() {
                            self.clean_canvas = true;
                        }

                        // Quick Language selector
                        let mut new_lang: Option<Language> = None;
                        egui::ComboBox::from_id_salt("tier1_lang_combo")
                            .width(64.0)
                            .selected_text(format!("🌐 {}", self.active_lang.short_badge()))
                            .show_ui(ui, |ui| {
                                for lang in Language::ALL {
                                    if ui
                                        .selectable_label(
                                            self.active_lang == lang,
                                            format!("{} ({})", lang.display_name(), lang.code()),
                                        )
                                        .clicked()
                                    {
                                        new_lang = Some(lang);
                                    }
                                }
                            });
                        if let Some(l) = new_lang {
                            self.active_lang = l;
                            self.prefs.language = Some(l.code().to_string());
                            let _ = save_preferences(&self.prefs);
                        }
                    });
                });
            });
    }

    fn render_tier2_context_toolbar(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        let busy = self.running_task.is_some();

        egui::TopBottomPanel::top("tier2_adaptive_context_toolbar")
            .exact_height(36.0)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.bg_elevated)
                    .inner_margin(Margin::symmetric(12, 4))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| match self.active_tab {
                    ActiveTab::Build => {
                        ui.label(
                            RichText::new(tr.ctx_target)
                                .size(12.0)
                                .color(tokens.text_muted),
                        );
                        for (val, lbl) in [
                            ("all", tr.opt_all),
                            ("linux", "Linux"),
                            ("windows", "Windows"),
                            ("macos", "macOS"),
                        ] {
                            if ui.selectable_label(self.target == val, lbl).clicked() {
                                self.target = val.to_string();
                            }
                        }
                        ui.separator();

                        ui.label(
                            RichText::new(tr.ctx_component)
                                .size(12.0)
                                .color(tokens.text_muted),
                        );
                        for (val, lbl) in [
                            ("all", tr.opt_all),
                            ("cli", "CLI"),
                            ("gui", "GUI"),
                            ("test", "Test"),
                        ] {
                            if ui.selectable_label(self.component == val, lbl).clicked() {
                                self.component = val.to_string();
                            }
                        }
                        ui.separator();

                        ui.label(
                            RichText::new(tr.ctx_package)
                                .size(12.0)
                                .color(tokens.text_muted),
                        );
                        for (val, lbl) in [
                            ("all", tr.opt_all),
                            ("bin", "Bin"),
                            ("bundle", "Bundle"),
                            ("single", tr.opt_single),
                        ] {
                            if ui.selectable_label(self.package == val, lbl).clicked() {
                                self.package = val.to_string();
                            }
                        }
                        ui.separator();

                        ui.label(
                            RichText::new(tr.ctx_profile)
                                .size(12.0)
                                .color(tokens.text_muted),
                        );
                        for (val, lbl) in [("release", "Release"), ("debug", "Debug")] {
                            if ui.selectable_label(self.profile == val, lbl).clicked() {
                                self.profile = val.to_string();
                            }
                        }
                    }

                    ActiveTab::Vms => {
                        for vm in ["forge-linux", "forge-windows", "forge-runner"] {
                            if ui.selectable_label(self.selected_vm == vm, vm).clicked() {
                                self.selected_vm = vm.to_string();
                            }
                        }
                        ui.separator();
                        let vm = self.selected_vm.clone();
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr.vm_up_btn))
                            .clicked()
                        {
                            self.start_cli_task("up", vec!["up".into(), vm.clone()], ctx);
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr.vm_halt_btn))
                            .clicked()
                        {
                            self.start_cli_task("halt", vec!["halt".into(), vm.clone()], ctx);
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr.vm_compact_btn))
                            .clicked()
                        {
                            self.start_cli_task("compact", vec!["compact".into(), vm.clone()], ctx);
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr.vm_ide_btn))
                            .clicked()
                        {
                            let proj = self.project.path.to_string_lossy().to_string();
                            self.start_cli_task(
                                "ide",
                                vec!["ide".into(), "--machine".into(), vm, "-p".into(), proj],
                                ctx,
                            );
                        }
                        if ui.button(tr.refresh_btn).clicked() {
                            self.trigger_env_refresh(ctx.clone());
                        }
                    }

                    ActiveTab::Boxes => {
                        for vm in ["forge-linux", "forge-windows", "forge-runner"] {
                            if ui.selectable_label(self.selected_vm == vm, vm).clicked() {
                                self.selected_vm = vm.to_string();
                            }
                        }
                        ui.separator();
                        let vm = self.selected_vm.clone();
                        let out_dir = self.prefs.box_out_dir.clone();
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr.box_package_btn))
                            .clicked()
                        {
                            let mut args = vec!["box".into(), "package".into(), vm.clone()];
                            if is_safe_path_arg(&out_dir) {
                                args.push("-o".into());
                                args.push(out_dir.clone());
                            }
                            self.start_cli_task("box package", args, ctx);
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr.box_install_btn))
                            .clicked()
                        {
                            let candidate =
                                Path::new(&out_dir).join(format!("dev-forge-{vm}-v1.0.0.box"));
                            let mut args = vec!["box".into(), "install".into(), vm.clone()];
                            let cand_str = candidate.to_string_lossy().to_string();
                            if candidate.is_file() && is_safe_path_arg(&cand_str) {
                                args.push("-b".into());
                                args.push(cand_str);
                            }
                            self.start_cli_task("box install", args, ctx);
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr.box_rebuild_btn))
                            .clicked()
                        {
                            let mut args = vec!["box".into(), "rebuild".into(), vm];
                            if is_safe_path_arg(&out_dir) {
                                args.push("-o".into());
                                args.push(out_dir);
                            }
                            self.start_cli_task("box rebuild", args, ctx);
                        }
                        if ui.button(tr.refresh_btn).clicked() {
                            self.trigger_env_refresh(ctx.clone());
                        }
                    }

                    ActiveTab::Settings => {
                        if ui
                            .add_enabled(!busy, egui::Button::new(tr.tune_host_btn))
                            .clicked()
                        {
                            self.start_cli_task("tune", vec!["tune".into()], ctx);
                        }
                        if ui.button(tr.save_defaults_btn).clicked() {
                            self.sync_build_options_to_prefs();
                            if let Err(e) = save_preferences(&self.prefs) {
                                self.logs.push(format!("[ERROR] {e}"));
                            } else {
                                self.logs.push("[OK] ~/.dev-forge/config.toml actualizado.");
                            }
                        }
                        if ui.button(tr.reset_defaults_btn).clicked() {
                            self.prefs = reset_preferences();
                            self.active_lang = resolve_active_language(&self.prefs);
                            self.target = self.prefs.default_target.clone();
                            self.component = self.prefs.default_component.clone();
                            self.package = self.prefs.default_package.clone();
                            self.profile = self.prefs.default_profile.clone();
                            self.keep_vm = self.prefs.keep_vm;
                            self.clean_before_build = self.prefs.clean_before_build;
                        }
                    }
                });
            });
    }

    fn render_persistent_bottom_dock(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        let log_height = if self.prefs.dock_log_open { 145.0 } else { 0.0 };

        egui::TopBottomPanel::bottom("persistent_bottom_dock")
            .exact_height(42.0 + log_height)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.bg_surface)
                    .inner_margin(Margin::symmetric(12, 6))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // Status indicator + spinner
                    if let Some(ref task) = self.running_task {
                        ui.spinner();
                        ui.label(
                            RichText::new(format!("{} ({})", tr.status_running, task.label))
                                .color(tokens.warning)
                                .strong(),
                        );
                    } else {
                        let (dot_color, text) = match self.last_outcome {
                            LastOutcome::Idle => (tokens.accent, tr.status_ready),
                            LastOutcome::Success => (tokens.success, tr.status_ok),
                            LastOutcome::Failed => (tokens.error, tr.status_failed),
                        };
                        ui.label(RichText::new("●").color(dot_color).size(14.0));
                        ui.label(RichText::new(text).strong());
                    }

                    ui.separator();
                    let log_btn_label = format!(
                        "{} ({}/{})",
                        tr.toggle_logs_btn,
                        self.logs.len(),
                        MAX_LOG_LINES
                    );
                    if ui
                        .selectable_label(self.prefs.dock_log_open, log_btn_label)
                        .clicked()
                    {
                        self.prefs.dock_log_open = !self.prefs.dock_log_open;
                        let _ = save_preferences(&self.prefs);
                    }

                    if ui.button(tr.clear_logs_btn).clicked() {
                        self.logs.clear();
                    }

                    if self.clean_canvas && ui.button(tr.exit_clean_canvas).clicked() {
                        self.clean_canvas = false;
                    }

                    // Right-anchored Primary Action CTA (Always visible!)
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.running_task.is_some() {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(tr.cancel_btn).color(Color32::WHITE).strong(),
                                    )
                                    .fill(tokens.error),
                                )
                                .clicked()
                            {
                                if let Some(ref task) = self.running_task {
                                    task.cancel();
                                }
                            }
                        } else if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(tr.build_now_btn)
                                        .color(tokens.accent_text)
                                        .strong(),
                                )
                                .fill(tokens.accent),
                            )
                            .clicked()
                        {
                            self.start_build(ctx);
                        }
                    });
                });

                if self.prefs.dock_log_open {
                    ui.add_space(4.0);
                    egui::Frame::NONE
                        .fill(tokens.bg_canvas)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 6))
                        .stroke(Stroke::new(1.0_f32, tokens.border_subtle))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            egui::ScrollArea::vertical()
                                .max_height(118.0)
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    for line in self.logs.iter() {
                                        let col = if line.contains("ERROR") || line.contains("FAIL")
                                        {
                                            tokens.error
                                        } else if line.contains("OK") || line.contains("PASS") {
                                            tokens.success
                                        } else if line.starts_with('$') {
                                            tokens.accent
                                        } else {
                                            tokens.text_muted
                                        };
                                        ui.label(
                                            RichText::new(line).monospace().size(12.0).color(col),
                                        );
                                    }
                                });
                        });
                }
            });
    }

    fn render_side_nav(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        egui::SidePanel::left("left_navigation_rail")
            .exact_width(168.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.bg_surface)
                    .inner_margin(Margin::symmetric(10, 12))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered_justified(|ui| {
                    for (tab, icon, label) in [
                        (ActiveTab::Build, "🚀", tr.nav_build),
                        (ActiveTab::Vms, "🖥", tr.nav_vms),
                        (ActiveTab::Boxes, "📦", tr.nav_boxes),
                        (ActiveTab::Settings, "⚙", tr.nav_settings),
                    ] {
                        let active = self.active_tab == tab;
                        let text = RichText::new(format!("{icon}  {label}")).size(13.5);
                        let text = if active { text.strong() } else { text };
                        if ui.selectable_label(active, text).clicked() {
                            self.active_tab = tab;
                        }
                        ui.add_space(2.0);
                    }
                });
            });
    }

    fn render_build_view(&mut self, ui: &mut egui::Ui, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        ui.heading(RichText::new(tr.build_heading).size(19.0).strong());
        ui.label(RichText::new(tr.app_subtitle).color(tokens.text_muted));
        ui.add_space(8.0);

        // Card 1: Detected Project Summary
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr.detected_project_card).strong().size(15.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button(tr.refresh_btn).clicked() {
                        self.project = DetectedProject::inspect(&self.project.path);
                    }
                });
            });
            ui.add_space(4.0);
            egui::Grid::new("project_summary_grid")
                .num_columns(2)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    ui.label(RichText::new(tr.field_path).color(tokens.text_muted));
                    ui.label(
                        RichText::new(self.project.path.display().to_string())
                            .monospace()
                            .size(12.5),
                    );
                    ui.end_row();

                    ui.label(RichText::new(tr.field_stack).color(tokens.text_muted));
                    ui.label(
                        RichText::new(&self.project.stack)
                            .color(tokens.accent)
                            .strong(),
                    );
                    ui.end_row();

                    ui.label(RichText::new(tr.field_version).color(tokens.text_muted));
                    ui.label(RichText::new(&self.project.version).monospace().strong());
                    ui.end_row();
                });

            ui.add_space(6.0);
            ui.checkbox(&mut self.keep_vm, tr.opt_keep_vm);
            ui.checkbox(&mut self.clean_before_build, tr.opt_clean_cache);
        });

        ui.add_space(10.0);

        // Card 2: dist/ Generated Artifacts
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr.dist_heading).strong().size(15.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let dist_dir = self.project.path.join("dist");
                    if ui
                        .add_enabled(dist_dir.is_dir(), egui::Button::new(tr.open_dist_btn))
                        .clicked()
                    {
                        open_in_file_manager(&dist_dir);
                    }
                });
            });
            ui.add_space(6.0);

            if self.project.artifacts.is_empty() {
                ui.label(RichText::new(tr.dist_empty).color(tokens.text_muted));
            } else {
                egui::Grid::new("dist_artifacts_grid")
                    .num_columns(2)
                    .striped(true)
                    .min_col_width(140.0)
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
                        for art in &self.project.artifacts {
                            ui.label(RichText::new(&art.name).monospace().size(12.5));
                            ui.label(
                                RichText::new(&art.size_human)
                                    .monospace()
                                    .size(12.0)
                                    .color(tokens.accent),
                            );
                            ui.end_row();
                        }
                    });
            }
        });
    }

    fn render_vms_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        let busy = self.running_task.is_some();

        ui.heading(RichText::new(tr.vms_heading).size(19.0).strong());
        ui.label(RichText::new(tr.vms_desc).color(tokens.text_muted));
        ui.add_space(8.0);

        let vms = self.env_snapshot.vms.clone();
        for vm in vms {
            card_frame(tokens).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (badge_col, badge_txt) = match vm.state {
                        VmState::Running => (tokens.success, tr.vm_running),
                        VmState::Stopped => (tokens.warning, tr.vm_stopped),
                        VmState::NotCreated => (tokens.text_muted, tr.vm_not_created),
                    };
                    ui.label(RichText::new("●").color(badge_col).size(14.0));
                    ui.label(RichText::new(vm.display_name).strong().size(15.0));
                    ui.label(
                        RichText::new(format!("({})", vm.slug))
                            .monospace()
                            .color(tokens.text_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(badge_txt).color(badge_col).strong());
                    });
                });
                ui.label(RichText::new(vm.role).size(12.5).color(tokens.text_muted));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!busy, egui::Button::new(tr.vm_up_btn))
                        .clicked()
                    {
                        self.selected_vm = vm.slug.to_string();
                        self.start_cli_task("up", vec!["up".into(), vm.slug.into()], ctx);
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new(tr.vm_halt_btn))
                        .clicked()
                    {
                        self.selected_vm = vm.slug.to_string();
                        self.start_cli_task("halt", vec!["halt".into(), vm.slug.into()], ctx);
                    }
                    if ui
                        .add_enabled(!busy, egui::Button::new(tr.vm_compact_btn))
                        .clicked()
                    {
                        self.selected_vm = vm.slug.to_string();
                        self.start_cli_task("compact", vec!["compact".into(), vm.slug.into()], ctx);
                    }
                });
            });
            ui.add_space(8.0);
        }
    }

    fn render_boxes_view(&mut self, ui: &mut egui::Ui, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        ui.heading(RichText::new(tr.boxes_heading).size(19.0).strong());
        ui.label(RichText::new(tr.boxes_desc).color(tokens.text_muted));
        ui.add_space(8.0);

        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(tr.box_dir_label).strong());
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.prefs.box_out_dir)
                        .desired_width(420.0)
                        .font(egui::TextStyle::Monospace),
                );
                if ui.button(tr.browse_btn).clicked() {
                    let start = PathBuf::from(&self.prefs.box_out_dir);
                    self.folder_picker =
                        Some(FolderPickerState::open(PickerTarget::BoxOut, &start));
                }
            });
        });

        ui.add_space(10.0);

        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(tr.boxes_installed_card).strong().size(15.0));
            ui.add_space(4.0);
            if self.env_snapshot.boxes.is_empty() {
                ui.label(RichText::new(tr.boxes_none).color(tokens.text_muted));
            } else {
                for b in &self.env_snapshot.boxes {
                    ui.label(RichText::new(format!("• {b}")).monospace().size(12.5));
                }
            }
        });

        ui.add_space(10.0);

        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(tr.storage_card).strong().size(15.0));
            ui.add_space(6.0);
            for d in &self.env_snapshot.disks {
                let ratio = if d.total_gb > 0.0 {
                    ((d.total_gb - d.free_gb) / d.total_gb).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&d.mount).monospace().strong());
                    ui.label(
                        RichText::new(format!("({})", d.fs))
                            .color(tokens.text_muted)
                            .size(12.0),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{:.1} GB {} {:.1} GB",
                                d.free_gb, tr.free_of, d.total_gb
                            ))
                            .monospace()
                            .size(12.0),
                        );
                    });
                });
                ui.add(egui::ProgressBar::new(ratio).desired_height(6.0));
                ui.add_space(4.0);
            }
        });
    }

    fn render_settings_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        tokens: ThemeTokens,
    ) {
        let tr = self.active_lang.tr();
        let busy = self.running_task.is_some();

        ui.heading(RichText::new(tr.settings_heading).size(19.0).strong());
        ui.add_space(8.0);

        // Card 1: Default Preferences (~/.dev-forge/config.toml)
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(tr.defaults_card).strong().size(15.0));
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(tr.lang_label);
                let current_txt = match self.prefs.language {
                    None => tr.lang_auto.to_string(),
                    Some(_) => format!(
                        "{} ({})",
                        self.active_lang.display_name(),
                        self.active_lang.code()
                    ),
                };
                let mut selected_opt: Option<Option<Language>> = None;
                egui::ComboBox::from_id_salt("settings_lang_combo")
                    .selected_text(current_txt)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.prefs.language.is_none(), tr.lang_auto)
                            .clicked()
                        {
                            selected_opt = Some(None);
                        }
                        for l in Language::ALL {
                            let is_sel = self.prefs.language.as_deref() == Some(l.code());
                            if ui
                                .selectable_label(
                                    is_sel,
                                    format!("{} ({})", l.display_name(), l.code()),
                                )
                                .clicked()
                            {
                                selected_opt = Some(Some(l));
                            }
                        }
                    });
                if let Some(choice) = selected_opt {
                    match choice {
                        None => {
                            self.prefs.language = None;
                            self.active_lang = Language::detect_os_language();
                        }
                        Some(l) => {
                            self.prefs.language = Some(l.code().to_string());
                            self.active_lang = l;
                        }
                    }
                    let _ = save_preferences(&self.prefs);
                }
            });

            ui.add_space(6.0);
            ui.label(tr.staging_dir_label);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.prefs.staging_dir)
                        .desired_width(400.0)
                        .font(egui::TextStyle::Monospace),
                );
                if ui.button(tr.browse_btn).clicked() {
                    let start = PathBuf::from(&self.prefs.staging_dir);
                    self.folder_picker =
                        Some(FolderPickerState::open(PickerTarget::Staging, &start));
                }
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr.save_defaults_btn).clicked() {
                    self.sync_build_options_to_prefs();
                    if let Err(e) = save_preferences(&self.prefs) {
                        self.logs.push(format!("[ERROR] {e}"));
                    } else {
                        self.logs.push("[OK] ~/.dev-forge/config.toml actualizado.");
                    }
                }
                if ui.button(tr.reset_defaults_btn).clicked() {
                    self.prefs = reset_preferences();
                    self.active_lang = resolve_active_language(&self.prefs);
                }
            });
        });

        ui.add_space(10.0);

        // Card 2: Isolated Diagnostic & Debugging Surface (`ui-ux.md` Invariant)
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(tr.diag_card).strong().size(15.0));
            ui.label(RichText::new(tr.diag_desc).color(tokens.text_muted));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!busy, egui::Button::new(tr.run_doctor_btn))
                    .clicked()
                {
                    self.start_cli_task("doctor", vec!["doctor".into()], ctx);
                }
                if ui
                    .add_enabled(!busy, egui::Button::new(tr.tune_host_btn))
                    .clicked()
                {
                    self.start_cli_task("tune", vec!["tune".into()], ctx);
                }
                if ui
                    .add_enabled(!busy, egui::Button::new(tr.clean_compiler_cache_btn))
                    .clicked()
                {
                    self.start_cli_task("clean-cache", vec!["clean-cache".into()], ctx);
                }
            });
        });
    }

    fn render_contextual_help_modal(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        if !self.help_open {
            return;
        }
        let tr = self.active_lang.tr();
        let (sec_title, sec_body) = match self.active_tab {
            ActiveTab::Build => (tr.help_build_title, tr.help_build_body),
            ActiveTab::Vms => (tr.help_vms_title, tr.help_vms_body),
            ActiveTab::Boxes => (tr.help_boxes_title, tr.help_boxes_body),
            ActiveTab::Settings => (tr.help_settings_title, tr.help_settings_body),
        };

        let mut open = self.help_open;
        egui::Window::new(tr.help_modal_title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(500.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(ref tex) = self.anvil_texture {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(64.0, 64.0))
                                .corner_radius(CornerRadius::same(12)),
                        );
                        ui.add_space(8.0);
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new("dev-forge v1.0.0").strong().size(16.0));
                        ui.label(RichText::new(tr.app_subtitle).color(tokens.text_muted));
                        ui.label(RichText::new(sec_title).color(tokens.accent).strong());
                    });
                });
                ui.separator();
                ui.label(sec_body);
                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new(tr.help_shortcuts_title).strong());
                ui.label(RichText::new(tr.help_shortcuts_body).color(tokens.text_muted));
            });
        self.help_open = open;
    }

    fn render_folder_picker_modal(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let Some(mut picker) = self.folder_picker.take() else {
            return;
        };
        let tr = self.active_lang.tr();
        let mut keep_open = true;
        let mut cancel_clicked = false;
        let mut confirmed_dir: Option<(PickerTarget, PathBuf)> = None;

        egui::Window::new(tr.picker_title)
            .open(&mut keep_open)
            .collapsible(false)
            .resizable(true)
            .default_size([520.0, 360.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr.picker_current).color(tokens.text_muted));
                    ui.label(
                        RichText::new(picker.current_dir.display().to_string())
                            .monospace()
                            .strong(),
                    );
                });
                ui.horizontal(|ui| {
                    if ui.button(tr.picker_up).clicked() {
                        if let Some(parent) = picker.current_dir.parent() {
                            picker.current_dir = parent.to_path_buf();
                            picker.refresh();
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(tr.picker_select)
                                    .color(tokens.accent_text)
                                    .strong(),
                            )
                            .fill(tokens.accent),
                        )
                        .clicked()
                    {
                        confirmed_dir = Some((picker.target, picker.current_dir.clone()));
                    }
                    if ui.button(tr.picker_close).clicked() {
                        cancel_clicked = true;
                    }
                });
                ui.separator();

                let mut step_into: Option<PathBuf> = None;
                egui::ScrollArea::vertical()
                    .max_height(250.0)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        for sub in &picker.entries {
                            let name = sub
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_default();
                            if ui.selectable_label(false, format!("📁  {name}")).clicked() {
                                step_into = Some(sub.clone());
                            }
                        }
                    });
                if let Some(next) = step_into {
                    picker.current_dir = next;
                    picker.refresh();
                }
            });

        if let Some((target, chosen)) = confirmed_dir {
            match target {
                PickerTarget::Project => self.set_project(chosen),
                PickerTarget::BoxOut => {
                    self.prefs.box_out_dir = chosen.to_string_lossy().to_string();
                    let _ = save_preferences(&self.prefs);
                }
                PickerTarget::Staging => {
                    self.prefs.staging_dir = chosen.to_string_lossy().to_string();
                    let _ = save_preferences(&self.prefs);
                }
            }
        } else if keep_open && !cancel_clicked {
            self.folder_picker = Some(picker);
        }
    }

    fn sync_build_options_to_prefs(&mut self) {
        self.prefs.default_target = self.target.clone();
        self.prefs.default_component = self.component.clone();
        self.prefs.default_package = self.package.clone();
        self.prefs.default_profile = self.profile.clone();
        self.prefs.keep_vm = self.keep_vm;
        self.prefs.clean_before_build = self.clean_before_build;
    }
}

impl eframe::App for ForgeGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Dynamic Screen Height Clamping (`ui-ux.md`: min(MAX_HEIGHT, screen_height - 100px))
        if !self.clamped_window_once {
            if let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) {
                let clamped_h = (monitor.y - 100.0).clamp(520.0, 780.0);
                let clamped_w = (monitor.x - 120.0).clamp(840.0, 1100.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                    clamped_w, clamped_h,
                )));
                self.clamped_window_once = true;
            }
        }

        self.poll_background_channels(ctx);
        self.handle_shortcuts(ctx);
        let tokens = apply_theme(ctx, self.prefs.dark_mode);

        if !self.clean_canvas {
            self.render_tier1_toolbar(ctx, tokens);
            self.render_tier2_context_toolbar(ctx, tokens);
        }

        // Persistent Bottom Dock MUST be declared before CentralPanel so it never scrolls off-screen
        self.render_persistent_bottom_dock(ctx, tokens);

        if !self.clean_canvas {
            self.render_side_nav(ctx, tokens);
        }

        // Dedicated Vertical Scroll Container for central content (`ui-ux.md`)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(tokens.bg_canvas)
                    .inner_margin(Margin::symmetric(18, 14)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.active_tab {
                        ActiveTab::Build => self.render_build_view(ui, tokens),
                        ActiveTab::Vms => self.render_vms_view(ui, ctx, tokens),
                        ActiveTab::Boxes => self.render_boxes_view(ui, tokens),
                        ActiveTab::Settings => self.render_settings_view(ui, ctx, tokens),
                    });
            });

        self.render_contextual_help_modal(ctx, tokens);
        self.render_folder_picker_modal(ctx, tokens);
    }
}

fn card_frame(tokens: ThemeTokens) -> egui::Frame {
    egui::Frame::NONE
        .fill(tokens.bg_surface)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .stroke(Stroke::new(1.0_f32, tokens.border_subtle))
}

fn load_anvil_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let img = image::load_from_memory(ICON_PNG_BYTES).ok()?.into_rgba8();
    let dims = [img.width() as usize, img.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(dims, img.as_raw());
    Some(ctx.load_texture(
        "dev_forge_anvil_icon",
        color_img,
        egui::TextureOptions::LINEAR,
    ))
}

pub fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(ICON_PNG_BYTES).ok()?.into_rgba8();
    let width = img.width();
    let height = img.height();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}
