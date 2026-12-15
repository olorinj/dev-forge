//! Main `egui` application implementing Adaptive Context Toolbars, Persistent Bottom Dock,
//! WCAG 2.1 AA/AAA dual-theme typography, external `.box` archive management, and custom storage meters.

use crate::i18n::Language;
use crate::state::{
    build_ide_args, is_safe_path_arg, load_preferences, load_recent_projects, open_in_file_manager,
    probe_environment_snapshot, reset_preferences, resolve_active_language, save_preferences,
    save_recent_project, scan_box_archives, BoundedLog, DetectedProject, EnvironmentSnapshot,
    GuiPreferences, HostHardwareLimits, LocalBoxArchive, RunningTask, TaskEvent, VmResourceConfig,
    VmState, IDE_PROFILES, MAX_LOG_LINES,
};
use crate::theme::{apply_theme, configure_fonts, ThemeTokens};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Key, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, Vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub const ICON_PNG_BYTES: &[u8] = include_bytes!("../assets/icon.png");

// Uniform button geometry tokens (orthogonal by action group)
const BTN_ICON: Vec2 = Vec2::new(30.0, 28.0);
const BTN_TOOLBAR: Vec2 = Vec2::new(112.0, 28.0);
const BTN_CTA_TOOLBAR: Vec2 = Vec2::new(136.0, 28.0);
const BTN_DOCK: Vec2 = Vec2::new(92.0, 26.0);
const BTN_CARD_ACTION: Vec2 = Vec2::new(124.0, 32.0);
const BTN_SETTINGS_ACTION: Vec2 = Vec2::new(168.0, 32.0);
const BTN_ARCHIVE_INSTALL: Vec2 = Vec2::new(152.0, 28.0);
const BTN_DELETE_ROW: Vec2 = Vec2::new(96.0, 28.0);
const BTN_MODAL: Vec2 = Vec2::new(124.0, 30.0);

#[derive(Clone, Copy)]
enum BtnIntent {
    Primary,
    Secondary,
    DangerOutline,
    DangerSolid,
}

fn format_ram_gb(ram_mb: u64) -> String {
    if ram_mb.is_multiple_of(1024) {
        format!("{} GB", ram_mb / 1024)
    } else {
        format!("{:.1} GB", ram_mb as f64 / 1024.0)
    }
}

fn styled_button(
    label: impl Into<String>,
    intent: BtnIntent,
    size: Vec2,
    tokens: ThemeTokens,
) -> egui::Button<'static> {
    let text = label.into();
    match intent {
        BtnIntent::Primary => egui::Button::new(
            RichText::new(text)
                .color(tokens.cta_text)
                .strong()
                .size(12.5),
        )
        .fill(tokens.cta_fill)
        .stroke(Stroke::new(1.0_f32, tokens.accent_fg))
        .corner_radius(CornerRadius::same(6))
        .min_size(size),
        BtnIntent::Secondary => {
            egui::Button::new(RichText::new(text).color(tokens.text_primary).size(12.5))
                .corner_radius(CornerRadius::same(6))
                .min_size(size)
        }
        BtnIntent::DangerOutline => {
            let tint = Color32::from_rgba_unmultiplied(
                tokens.error_fg.r(),
                tokens.error_fg.g(),
                tokens.error_fg.b(),
                20,
            );
            egui::Button::new(RichText::new(text).color(tokens.error_fg).size(12.5))
                .fill(tint)
                .stroke(Stroke::new(1.0_f32, tokens.error_fg))
                .corner_radius(CornerRadius::same(6))
                .min_size(size)
        }
        BtnIntent::DangerSolid => egui::Button::new(
            RichText::new(text)
                .color(Color32::WHITE)
                .strong()
                .size(12.5),
        )
        .fill(tokens.danger_fill)
        .stroke(Stroke::new(1.0_f32, tokens.error_fg))
        .corner_radius(CornerRadius::same(6))
        .min_size(size),
    }
}

fn status_pill(ui: &mut egui::Ui, text: impl Into<String>, fg: Color32, bg: Color32) {
    egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, fg))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text.into()).color(fg).size(12.0).strong());
        });
}

fn tinted_bg(col: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha)
}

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

/// Optional automated visual self-inspection state (`--dump-screenshots <dir>`).
struct ScreenshotHarness {
    out_dir: PathBuf,
    step: usize,
    frames_in_step: u32,
    waiting_capture: bool,
}

#[derive(Debug, Clone)]
enum PendingDeleteAction {
    DestroyVm(String),
    RemoveVagrantBox(String),
    DeleteBoxFile(PathBuf),
}

pub struct ForgeGuiApp {
    prefs: GuiPreferences,
    active_lang: Language,
    active_tab: ActiveTab,
    help_open: bool,
    clamped_window_once: bool,

    // Build controls
    recent_projects: Vec<PathBuf>,
    project: DetectedProject,
    target: String,
    component: String,
    package: String,
    profile: String,
    keep_vm: bool,
    clean_before_build: bool,

    // VMs & Boxes context
    selected_vm: String,
    env_snapshot: EnvironmentSnapshot,
    vm_resources_saved: VmResourceConfig,
    vm_resources_draft: VmResourceConfig,
    vm_resources_synced: bool,
    box_archives: Vec<LocalBoxArchive>,
    snapshot_rx: Option<Receiver<EnvironmentSnapshot>>,

    // Async execution & bounded 500-line FIFO log
    running_task: Option<RunningTask>,
    last_outcome: LastOutcome,
    logs: BoundedLog,
    dock_log_maximized: bool,

    // Assets & modals
    anvil_texture: Option<TextureHandle>,
    folder_picker: Option<FolderPickerState>,
    pending_box_source_vm: Option<String>,
    pending_delete: Option<PendingDeleteAction>,
    screenshot_harness: Option<ScreenshotHarness>,
}

impl ForgeGuiApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        reset_cfg: bool,
        screenshot_dir: Option<PathBuf>,
    ) -> Self {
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
        let box_archives = scan_box_archives(Path::new(&prefs.box_out_dir));
        let anvil_texture = load_anvil_texture(&cc.egui_ctx);

        let screenshot_harness = screenshot_dir.map(|out_dir| {
            let _ = std::fs::create_dir_all(&out_dir);
            ScreenshotHarness {
                out_dir,
                step: 0,
                frames_in_step: 0,
                waiting_capture: false,
            }
        });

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
            help_open: false,
            clamped_window_once: false,
            recent_projects,
            project,
            selected_vm: "forge-linux".to_string(),
            env_snapshot: EnvironmentSnapshot::default(),
            vm_resources_saved: VmResourceConfig::from_recommended(&HostHardwareLimits::default()),
            vm_resources_draft: VmResourceConfig::from_recommended(&HostHardwareLimits::default()),
            vm_resources_synced: false,
            box_archives,
            snapshot_rx: None,
            running_task: None,
            last_outcome: LastOutcome::Idle,
            logs: BoundedLog::new(),
            dock_log_maximized: false,
            anvil_texture,
            folder_picker: None,
            pending_box_source_vm: None,
            pending_delete: None,
            screenshot_harness,
        };

        app.logs.push(format!(
            "[dev-forge-gui v{}] {}",
            env!("CARGO_PKG_VERSION"),
            app.active_lang.tr().status_ready
        ));
        app.trigger_env_refresh(cc.egui_ctx.clone());
        app
    }

    fn refresh_box_archives(&mut self) {
        self.box_archives = scan_box_archives(Path::new(&self.prefs.box_out_dir));
    }

    fn trigger_env_refresh(&mut self, ctx: egui::Context) {
        self.refresh_box_archives();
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

    fn request_vm_up(&mut self, vm: &str, ctx: &egui::Context) {
        let canonical = match vm {
            "forge-linux" | "linux" => Some("olorinj/dev-forge-linux"),
            "forge-windows" | "windows" => Some("olorinj/dev-forge-windows"),
            "forge-runner" | "runner" => Some("olorinj/dev-forge-runner"),
            _ => None,
        };
        let is_installed = canonical
            .map(|tag| {
                self.env_snapshot
                    .boxes
                    .iter()
                    .any(|b| b.split_whitespace().next() == Some(tag))
            })
            .unwrap_or(true);

        if is_installed {
            self.start_cli_task("up", vec!["up".into(), vm.into()], ctx);
        } else {
            self.pending_box_source_vm = Some(vm.to_string());
        }
    }

    fn start_cli_task(&mut self, label: &str, args: Vec<String>, ctx: &egui::Context) {
        if self.running_task.is_some() {
            return;
        }
        self.prefs.dock_log_open = true;
        self.logs
            .push(format!("$ dev-forge-cli {}", args.join(" ")));
        match RunningTask::spawn(
            label.to_string(),
            args,
            self.active_lang.code(),
            ctx.clone(),
        ) {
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
                // If current box_out_dir has no .box files, switch automatically to first discovered dir with boxes
                if self.box_archives.is_empty() {
                    if let Some(best) = snap.detected_box_dirs.first() {
                        self.prefs.box_out_dir = best.to_string_lossy().to_string();
                        self.refresh_box_archives();
                    }
                }
                if let Some(ref res) = snap.vm_resources {
                    if !self.vm_resources_synced
                        || self.vm_resources_draft == self.vm_resources_saved
                    {
                        self.vm_resources_draft = res.clone();
                    }
                    self.vm_resources_saved = res.clone();
                    self.vm_resources_synced = true;
                }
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
            self.vm_resources_synced = false;
            self.trigger_env_refresh(ctx.clone());
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(Key::F5)) && self.running_task.is_none() {
            self.start_build(ctx);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::L)) {
            self.logs.clear();
        }
        if ctx.input(|i| i.key_pressed(Key::F1)) {
            self.help_open = !self.help_open;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.help_open = false;
            self.folder_picker = None;
            self.pending_delete = None;
            self.pending_box_source_vm = None;
        }
    }

    fn drive_screenshot_harness(&mut self, ctx: &egui::Context) {
        let Some(ref mut h) = self.screenshot_harness else {
            return;
        };

        // Wait until initial environment snapshot finishes so disks & boxes are populated
        if self.snapshot_rx.is_some() && h.step == 0 && h.frames_in_step < 30 {
            h.frames_in_step += 1;
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }

        // Check if screenshot arrived in events
        let mut captured_img: Option<std::sync::Arc<egui::ColorImage>> = None;
        ctx.input(|i| {
            for ev in &i.events {
                if let egui::Event::Screenshot { image, .. } = ev {
                    captured_img = Some(std::sync::Arc::clone(image));
                }
            }
        });

        if let Some(img) = captured_img {
            let filename = match h.step {
                0 => "01_build_dark.png",
                1 => "02_build_light.png",
                2 => "03_boxes_dark.png",
                _ => "04_boxes_light.png",
            };
            let path = h.out_dir.join(filename);
            save_color_image_png(&img, &path);
            h.step += 1;
            h.frames_in_step = 0;
            h.waiting_capture = false;
            if h.step >= 4 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }

        // Configure state for current step
        match h.step {
            0 => {
                self.active_tab = ActiveTab::Build;
                self.prefs.dark_mode = true;
            }
            1 => {
                self.active_tab = ActiveTab::Build;
                self.prefs.dark_mode = false;
            }
            2 => {
                self.active_tab = ActiveTab::Boxes;
                self.prefs.dark_mode = true;
            }
            _ => {
                self.active_tab = ActiveTab::Boxes;
                self.prefs.dark_mode = false;
            }
        }

        h.frames_in_step += 1;
        if h.frames_in_step >= 4 && !h.waiting_capture {
            h.waiting_capture = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(40));
    }

    fn render_tier1_toolbar(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        egui::TopBottomPanel::top("tier1_universal_toolbar")
            .exact_height(44.0)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.bg_surface)
                    .inner_margin(Margin::symmetric(14, 6))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if let Some(ref tex) = self.anvil_texture {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(egui::vec2(24.0, 24.0))
                                .corner_radius(CornerRadius::same(5)),
                        );
                    }
                    ui.label(
                        RichText::new("dev-forge")
                            .strong()
                            .size(15.5)
                            .color(tokens.text_strong),
                    );
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(11.5)
                            .color(tokens.accent_fg)
                            .monospace()
                            .strong(),
                    );
                    ui.separator();

                    ui.label(RichText::new(tr.project_label).color(tokens.text_secondary));
                    let mut chosen_proj: Option<PathBuf> = None;
                    egui::ComboBox::from_id_salt("tier1_project_combo")
                        .width(210.0)
                        .selected_text(
                            RichText::new(&self.project.name)
                                .color(tokens.text_strong)
                                .strong(),
                        )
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

                    if ui
                        .add(styled_button(
                            tr.browse_btn,
                            BtnIntent::Secondary,
                            BTN_TOOLBAR,
                            tokens,
                        ))
                        .clicked()
                    {
                        self.folder_picker = Some(FolderPickerState::open(
                            PickerTarget::Project,
                            &self.project.path,
                        ));
                    }

                    let can_build = self.running_task.is_none();
                    if ui
                        .add_enabled(
                            can_build,
                            styled_button(
                                tr.build_shortcut_btn,
                                BtnIntent::Primary,
                                BTN_CTA_TOOLBAR,
                                tokens,
                            ),
                        )
                        .clicked()
                    {
                        self.start_build(ctx);
                    }

                    // Right-aligned controls: [❔ Help] at far-right, preceded by Theme and Language
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(styled_button("❔", BtnIntent::Secondary, BTN_ICON, tokens))
                            .on_hover_text(tr.help_tip)
                            .clicked()
                        {
                            self.help_open = !self.help_open;
                        }

                        let theme_icon = if self.prefs.dark_mode { "☀" } else { "🌙" };
                        let theme_tip = if self.prefs.dark_mode {
                            tr.theme_light_tip
                        } else {
                            tr.theme_dark_tip
                        };
                        if ui
                            .add(styled_button(
                                theme_icon,
                                BtnIntent::Secondary,
                                BTN_ICON,
                                tokens,
                            ))
                            .on_hover_text(theme_tip)
                            .clicked()
                        {
                            self.prefs.dark_mode = !self.prefs.dark_mode;
                            let _ = save_preferences(&self.prefs);
                        }

                        let mut new_lang: Option<Language> = None;
                        egui::ComboBox::from_id_salt("tier1_lang_combo")
                            .width(68.0)
                            .selected_text(
                                RichText::new(format!("🌐 {}", self.active_lang.short_badge()))
                                    .color(tokens.text_primary),
                            )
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
        // Settings view hosts all its actions directly inside its cards; skip duplicate Tier 2 bar.
        if self.active_tab == ActiveTab::Settings {
            return;
        }
        let tr = self.active_lang.tr();
        let busy = self.running_task.is_some();

        egui::TopBottomPanel::top("tier2_adaptive_context_toolbar")
            .exact_height(36.0)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.bg_elevated)
                    .inner_margin(Margin::symmetric(14, 4))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| match self.active_tab {
                    ActiveTab::Build => {
                        ui.label(
                            RichText::new(tr.ctx_target)
                                .size(12.5)
                                .color(tokens.text_secondary)
                                .strong(),
                        );
                        for (val, lbl) in [
                            ("all", tr.opt_all),
                            ("linux", "Linux"),
                            ("windows", "Windows"),
                            ("macos", "macOS"),
                            ("linux-macos", "Linux + macOS"),
                        ] {
                            if ui.selectable_label(self.target == val, lbl).clicked() {
                                self.target = val.to_string();
                            }
                        }
                        ui.separator();

                        ui.label(
                            RichText::new(tr.ctx_component)
                                .size(12.5)
                                .color(tokens.text_secondary)
                                .strong(),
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
                                .size(12.5)
                                .color(tokens.text_secondary)
                                .strong(),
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
                                .size(12.5)
                                .color(tokens.text_secondary)
                                .strong(),
                        );
                        for (val, lbl) in [("release", "Release"), ("debug", "Debug")] {
                            if ui.selectable_label(self.profile == val, lbl).clicked() {
                                self.profile = val.to_string();
                            }
                        }
                    }

                    ActiveTab::Vms => {
                        if ui
                            .add_enabled(
                                !busy,
                                styled_button(
                                    tr.vm_halt_all_btn,
                                    BtnIntent::Secondary,
                                    BTN_TOOLBAR,
                                    tokens,
                                ),
                            )
                            .clicked()
                        {
                            self.start_cli_task("halt", vec!["halt".into()], ctx);
                        }
                        if ui
                            .add(styled_button(
                                tr.refresh_btn,
                                BtnIntent::Secondary,
                                BTN_TOOLBAR,
                                tokens,
                            ))
                            .clicked()
                        {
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
                            .add_enabled(
                                !busy,
                                styled_button(
                                    tr.box_package_btn,
                                    BtnIntent::Secondary,
                                    BTN_TOOLBAR,
                                    tokens,
                                ),
                            )
                            .on_hover_text(tr.box_package_tip)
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
                            .add_enabled(
                                !busy,
                                styled_button(
                                    tr.box_install_btn,
                                    BtnIntent::Secondary,
                                    BTN_TOOLBAR,
                                    tokens,
                                ),
                            )
                            .on_hover_text(tr.box_install_tip)
                            .clicked()
                        {
                            let matched = self
                                .box_archives
                                .iter()
                                .find(|b| b.inferred_machine.as_deref() == Some(vm.as_str()))
                                .map(|b| b.full_path.clone())
                                .unwrap_or_else(|| {
                                    Path::new(&out_dir).join(format!("dev-forge-{vm}-v1.0.0.box"))
                                });
                            let mut args = vec!["box".into(), "install".into(), vm.clone()];
                            let cand_str = matched.to_string_lossy().to_string();
                            if matched.is_file() && is_safe_path_arg(&cand_str) {
                                args.push("-b".into());
                                args.push(cand_str);
                            }
                            self.start_cli_task("box install", args, ctx);
                        }
                        if ui
                            .add_enabled(
                                !busy,
                                styled_button(
                                    tr.box_rebuild_btn,
                                    BtnIntent::Secondary,
                                    BTN_TOOLBAR,
                                    tokens,
                                ),
                            )
                            .on_hover_text(tr.box_rebuild_tip)
                            .clicked()
                        {
                            let mut args = vec!["box".into(), "rebuild".into(), vm.clone()];
                            if is_safe_path_arg(&out_dir) {
                                args.push("-o".into());
                                args.push(out_dir.clone());
                            }
                            self.start_cli_task("box rebuild", args, ctx);
                        }
                        if ui
                            .add_enabled(
                                !busy,
                                styled_button(
                                    tr.box_publish_btn,
                                    BtnIntent::Secondary,
                                    BTN_TOOLBAR,
                                    tokens,
                                ),
                            )
                            .on_hover_text(tr.box_publish_tip)
                            .clicked()
                        {
                            let mut args = vec!["box".into(), "publish".into(), vm, "--yes".into()];
                            if is_safe_path_arg(&out_dir) {
                                args.push("--box-dir".into());
                                args.push(out_dir);
                            }
                            self.start_cli_task("box publish", args, ctx);
                        }
                        if ui
                            .add(styled_button(
                                tr.refresh_btn,
                                BtnIntent::Secondary,
                                BTN_TOOLBAR,
                                tokens,
                            ))
                            .clicked()
                        {
                            self.trigger_env_refresh(ctx.clone());
                        }
                    }

                    ActiveTab::Settings => {}
                });
            });
    }

    fn render_persistent_bottom_dock(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        let frame = egui::Frame::NONE
            .fill(tokens.bg_surface)
            .inner_margin(Margin::symmetric(14, 6))
            .stroke(Stroke::new(1.0_f32, tokens.border_subtle));

        let panel = if !self.prefs.dock_log_open {
            egui::TopBottomPanel::bottom("persistent_bottom_dock")
                .exact_height(44.0)
                .resizable(false)
                .frame(frame)
        } else if self.dock_log_maximized {
            let max_h = (ctx.available_rect().height() - 44.0).max(240.0);
            egui::TopBottomPanel::bottom("persistent_bottom_dock")
                .exact_height(max_h)
                .resizable(false)
                .frame(frame)
        } else {
            egui::TopBottomPanel::bottom("persistent_bottom_dock")
                .default_height(200.0)
                .height_range(120.0..=600.0)
                .resizable(true)
                .frame(frame)
        };

        panel.show(ctx, |ui| {
            let header_resp = ui.horizontal(|ui| {
                if let Some(ref task) = self.running_task {
                    ui.spinner();
                    ui.label(
                        RichText::new(format!("{} ({})", tr.status_running, task.label))
                            .color(tokens.warning_fg)
                            .strong(),
                    );
                } else {
                    let (dot_color, text) = match self.last_outcome {
                        LastOutcome::Idle => (tokens.success_fg, tr.status_ready),
                        LastOutcome::Success => (tokens.success_fg, tr.status_ok),
                        LastOutcome::Failed => (tokens.error_fg, tr.status_failed),
                    };
                    ui.label(RichText::new("●").color(dot_color).size(14.0));
                    ui.label(RichText::new(text).color(tokens.text_strong).strong());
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
                    if !self.prefs.dock_log_open {
                        self.dock_log_maximized = false;
                    }
                    let _ = save_preferences(&self.prefs);
                }

                if self.prefs.dock_log_open {
                    let max_label = if self.dock_log_maximized {
                        tr.restore_logs_btn
                    } else {
                        tr.maximize_logs_btn
                    };
                    if ui
                        .add(styled_button(
                            max_label,
                            BtnIntent::Secondary,
                            BTN_DOCK,
                            tokens,
                        ))
                        .clicked()
                    {
                        self.dock_log_maximized = !self.dock_log_maximized;
                    }
                }

                if ui
                    .add(styled_button(
                        tr.copy_logs_btn,
                        BtnIntent::Secondary,
                        BTN_DOCK,
                        tokens,
                    ))
                    .clicked()
                {
                    let all_text: String = self
                        .logs
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    ctx.copy_text(all_text);
                }

                if ui
                    .add(styled_button(
                        tr.clear_logs_btn,
                        BtnIntent::Secondary,
                        BTN_DOCK,
                        tokens,
                    ))
                    .clicked()
                {
                    self.logs.clear();
                }

                if let Some(log_path) = self.logs.log_file_path().cloned() {
                    if ui
                        .add(styled_button(
                            tr.open_log_btn,
                            BtnIntent::Secondary,
                            BTN_DOCK,
                            tokens,
                        ))
                        .clicked()
                    {
                        open_in_file_manager(&log_path);
                    }
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.running_task.is_some() {
                        if ui
                            .add(styled_button(
                                tr.cancel_btn,
                                BtnIntent::DangerSolid,
                                BTN_CTA_TOOLBAR,
                                tokens,
                            ))
                            .clicked()
                        {
                            if let Some(ref task) = self.running_task {
                                task.cancel();
                            }
                        }
                    } else if ui
                        .add(styled_button(
                            tr.build_now_btn,
                            BtnIntent::Primary,
                            BTN_CTA_TOOLBAR,
                            tokens,
                        ))
                        .clicked()
                    {
                        self.start_build(ctx);
                    }
                });
            });

            if self.prefs.dock_log_open && header_resp.response.double_clicked() {
                self.dock_log_maximized = !self.dock_log_maximized;
            }

            if self.prefs.dock_log_open {
                ui.add_space(4.0);
                egui::Frame::NONE
                    .fill(tokens.bg_subtle)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.set_min_height(ui.available_height());
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                for line in self.logs.iter() {
                                    let col = if line.contains("ERROR") || line.contains("FAIL") {
                                        tokens.error_fg
                                    } else if line.contains("OK") || line.contains("PASS") {
                                        tokens.success_fg
                                    } else if line.starts_with('$') {
                                        tokens.accent_fg
                                    } else {
                                        tokens.text_secondary
                                    };
                                    ui.label(RichText::new(line).monospace().size(12.0).color(col));
                                }
                            });
                    });
            }
        });
    }

    fn render_side_nav(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        egui::SidePanel::left("left_navigation_rail")
            .exact_width(176.0)
            .resizable(false)
            .frame(
                egui::Frame::NONE
                    .fill(tokens.bg_surface)
                    .inner_margin(Margin::symmetric(10, 14))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle)),
            )
            .show(ctx, |ui| {
                let running_vm_count = self
                    .env_snapshot
                    .vms
                    .iter()
                    .filter(|v| v.state == VmState::Running)
                    .count();
                let nav_w = ui.available_width();
                for (tab, icon, label) in [
                    (ActiveTab::Build, "🚀", tr.nav_build),
                    (ActiveTab::Vms, "🖥", tr.nav_vms),
                    (ActiveTab::Boxes, "📦", tr.nav_boxes),
                    (ActiveTab::Settings, "⚙", tr.nav_settings),
                ] {
                    let active = self.active_tab == tab;
                    let display = if tab == ActiveTab::Vms && running_vm_count > 0 {
                        format!("{icon}  {label}  ● {running_vm_count}")
                    } else {
                        format!("{icon}  {label}")
                    };
                    let fill = if active {
                        tinted_bg(tokens.accent_fg, 34)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let stroke = if active {
                        Stroke::new(1.0_f32, tinted_bg(tokens.accent_fg, 120))
                    } else {
                        Stroke::NONE
                    };
                    let text_col = if active {
                        tokens.text_strong
                    } else {
                        tokens.text_secondary
                    };
                    let text = RichText::new(display).size(13.5).color(text_col);
                    let text = if active { text.strong() } else { text };
                    let resp = ui.add(
                        egui::Button::new(text)
                            .fill(fill)
                            .stroke(stroke)
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(nav_w, 36.0)),
                    );
                    if active {
                        let bar = Rect::from_min_size(
                            egui::pos2(resp.rect.min.x + 2.0, resp.rect.min.y + 6.0),
                            Vec2::new(3.5, resp.rect.height() - 12.0),
                        );
                        ui.painter()
                            .rect_filled(bar, CornerRadius::same(2), tokens.accent_fg);
                    }
                    if resp.clicked() {
                        self.active_tab = tab;
                        if tab == ActiveTab::Boxes {
                            self.refresh_box_archives();
                        }
                    }
                    ui.add_space(5.0);
                }
            });
    }

    fn render_build_view(&mut self, ui: &mut egui::Ui, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        ui.label(
            RichText::new(tr.build_heading)
                .size(20.0)
                .strong()
                .color(tokens.text_strong),
        );
        ui.label(
            RichText::new(tr.app_subtitle)
                .size(13.5)
                .color(tokens.text_secondary),
        );
        ui.add_space(10.0);

        // Card 1: Detected Project Summary
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr.detected_project_card)
                        .strong()
                        .size(15.0)
                        .color(tokens.text_strong),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(styled_button(
                            tr.refresh_btn,
                            BtnIntent::Secondary,
                            BTN_TOOLBAR,
                            tokens,
                        ))
                        .clicked()
                    {
                        self.project = DetectedProject::inspect(&self.project.path);
                    }
                });
            });
            ui.add_space(8.0);

            // Visual summary badges (stack, version, artifacts count, multi-GUI targets)
            ui.horizontal_wrapped(|ui| {
                status_pill(
                    ui,
                    format!("{} {}", tr.field_stack, self.project.stack),
                    tokens.accent_fg,
                    tinted_bg(tokens.accent_fg, 26),
                );
                status_pill(
                    ui,
                    format!("{} v{}", tr.field_version, self.project.version),
                    tokens.text_strong,
                    tokens.bg_elevated,
                );
                status_pill(
                    ui,
                    format!("📦 {}", self.project.artifacts.len()),
                    tokens.text_secondary,
                    tokens.bg_subtle,
                );
                for gui in &self.project.gui_targets {
                    status_pill(
                        ui,
                        format!("GUI: {gui}"),
                        tokens.warning_fg,
                        tinted_bg(tokens.warning_fg, 24),
                    );
                }
            });

            ui.add_space(8.0);
            egui::Frame::NONE
                .fill(tokens.bg_subtle)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 6))
                .stroke(Stroke::new(1.0_f32, tokens.border_subtle))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr.field_path)
                                .size(12.5)
                                .color(tokens.text_muted)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(self.project.path.display().to_string())
                                .monospace()
                                .size(12.5)
                                .color(tokens.text_primary),
                        );
                    });
                });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.keep_vm, tr.opt_keep_vm);
                ui.add_space(16.0);
                ui.checkbox(&mut self.clean_before_build, tr.opt_clean_cache);
            });
        });

        ui.add_space(12.0);

        // Card 2: dist/ Generated Artifacts
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr.dist_heading)
                        .strong()
                        .size(15.0)
                        .color(tokens.text_strong),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let dist_dir = self.project.path.join("dist");
                    if ui
                        .add_enabled(
                            dist_dir.is_dir(),
                            styled_button(
                                tr.open_dist_btn,
                                BtnIntent::Secondary,
                                BTN_TOOLBAR,
                                tokens,
                            ),
                        )
                        .clicked()
                    {
                        open_in_file_manager(&dist_dir);
                    }
                });
            });
            ui.add_space(6.0);

            if self.project.artifacts.is_empty() {
                ui.label(RichText::new(tr.dist_empty).color(tokens.text_secondary));
            } else {
                egui::Grid::new("dist_artifacts_grid")
                    .num_columns(2)
                    .striped(true)
                    .min_col_width(180.0)
                    .spacing([24.0, 6.0])
                    .show(ui, |ui| {
                        for art in &self.project.artifacts {
                            ui.label(
                                RichText::new(&art.name)
                                    .monospace()
                                    .size(12.5)
                                    .color(tokens.text_primary),
                            );
                            ui.label(
                                RichText::new(&art.size_human)
                                    .monospace()
                                    .size(12.5)
                                    .color(tokens.accent_fg)
                                    .strong(),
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

        ui.label(
            RichText::new(tr.vms_heading)
                .size(20.0)
                .strong()
                .color(tokens.text_strong),
        );
        ui.label(
            RichText::new(tr.vms_desc)
                .size(13.5)
                .color(tokens.text_secondary),
        );
        ui.add_space(10.0);

        let vms = self.env_snapshot.vms.clone();
        let limits = self.env_snapshot.host_limits.clone();
        for vm in vms {
            let is_running = vm.state == VmState::Running;
            let is_created = vm.state != VmState::NotCreated;
            let saved_spec = self.vm_resources_saved.get(vm.slug);
            let (badge_col, badge_bg, badge_icon, badge_txt) = match vm.state {
                VmState::Running => (
                    tokens.success_fg,
                    Color32::from_rgba_unmultiplied(
                        tokens.success_fg.r(),
                        tokens.success_fg.g(),
                        tokens.success_fg.b(),
                        28,
                    ),
                    "●",
                    tr.vm_running,
                ),
                VmState::Stopped => (
                    tokens.warning_fg,
                    Color32::from_rgba_unmultiplied(
                        tokens.warning_fg.r(),
                        tokens.warning_fg.g(),
                        tokens.warning_fg.b(),
                        26,
                    ),
                    "○",
                    tr.vm_stopped,
                ),
                VmState::NotCreated => {
                    (tokens.text_muted, tokens.bg_subtle, "◌", tr.vm_not_created)
                }
            };

            let card_resp = card_frame(tokens).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(RichText::new(badge_icon).color(badge_col).size(15.0));
                    ui.label(
                        RichText::new(vm.display_name)
                            .strong()
                            .size(15.0)
                            .color(tokens.text_strong),
                    );
                    ui.label(
                        RichText::new(format!("({})", vm.slug))
                            .monospace()
                            .color(tokens.text_secondary),
                    );
                    status_pill(
                        ui,
                        format!("⚡ {} vCPU", saved_spec.cpus),
                        tokens.accent_fg,
                        tinted_bg(tokens.accent_fg, 22),
                    );
                    status_pill(
                        ui,
                        format!("🧠 {}", format_ram_gb(saved_spec.ram_mb)),
                        tokens.text_strong,
                        tokens.bg_elevated,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        status_pill(ui, format!("{badge_icon} {badge_txt}"), badge_col, badge_bg);
                    });
                });
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(vm.role)
                            .size(13.0)
                            .color(tokens.text_secondary),
                    );
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    let start_intent = if !is_running {
                        BtnIntent::Primary
                    } else {
                        BtnIntent::Secondary
                    };
                    if ui
                        .add_enabled(
                            !busy && !is_running,
                            styled_button(tr.vm_up_btn, start_intent, BTN_CARD_ACTION, tokens),
                        )
                        .clicked()
                    {
                        self.selected_vm = vm.slug.to_string();
                        self.request_vm_up(vm.slug, ctx);
                    }
                    if ui
                        .add_enabled(
                            !busy && is_running,
                            styled_button(
                                tr.vm_halt_btn,
                                BtnIntent::Secondary,
                                BTN_CARD_ACTION,
                                tokens,
                            ),
                        )
                        .clicked()
                    {
                        self.selected_vm = vm.slug.to_string();
                        self.start_cli_task("halt", vec!["halt".into(), vm.slug.into()], ctx);
                    }
                    if ui
                        .add_enabled(
                            !busy && is_created,
                            styled_button(
                                tr.vm_compact_btn,
                                BtnIntent::Secondary,
                                BTN_CARD_ACTION,
                                tokens,
                            ),
                        )
                        .clicked()
                    {
                        self.selected_vm = vm.slug.to_string();
                        self.start_cli_task("compact", vec!["compact".into(), vm.slug.into()], ctx);
                    }
                    if ui
                        .add_enabled(
                            !busy && is_created,
                            styled_button(
                                tr.vm_destroy_btn,
                                BtnIntent::DangerOutline,
                                BTN_CARD_ACTION,
                                tokens,
                            ),
                        )
                        .clicked()
                    {
                        self.selected_vm = vm.slug.to_string();
                        self.pending_delete =
                            Some(PendingDeleteAction::DestroyVm(vm.slug.to_string()));
                    }
                });

                // Per-VM CPU & RAM resource controls + Auto-tune rationale
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    egui::CollapsingHeader::new(
                        RichText::new(tr.vm_resources_toggle)
                            .size(12.5)
                            .color(tokens.accent_fg)
                            .strong(),
                    )
                    .id_salt(format!("vm_res_{}", vm.slug))
                    .default_open(false)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        // Clear explanation of why auto-tune chose these defaults
                        egui::Frame::NONE
                            .fill(tokens.bg_subtle)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(10, 6))
                            .stroke(Stroke::new(1.0_f32, tokens.border_subtle))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(
                                    RichText::new(format!(
                                        "ℹ Auto-tune: {} vCPU / {} (Host: {} físicos / {} lógicos, {} GB RAM) — {}",
                                        limits.rec_cpus,
                                        format_ram_gb(limits.rec_ram_mb),
                                        limits.physical_cores,
                                        limits.logical_cores,
                                        limits.total_ram_gb,
                                        tr.vm_autotune_why_body
                                    ))
                                    .size(12.0)
                                    .color(tokens.text_secondary),
                                );
                            });

                        ui.add_space(6.0);
                        if let Some(draft) = self.vm_resources_draft.get_mut(vm.slug) {
                            let max_cpus = limits.logical_cores.max(2);
                            let max_ram = limits.max_ram_mb.max(2048);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(tr.vm_cpus_label)
                                        .color(tokens.text_strong)
                                        .strong(),
                                );
                                ui.add(
                                    egui::Slider::new(&mut draft.cpus, 1..=max_cpus)
                                        .suffix(" vCPU"),
                                );
                                ui.add_space(16.0);
                                ui.label(
                                    RichText::new(tr.vm_ram_label)
                                        .color(tokens.text_strong)
                                        .strong(),
                                );
                                ui.add(
                                    egui::Slider::new(&mut draft.ram_mb, 1024..=max_ram)
                                        .step_by(512.0)
                                        .suffix(" MB"),
                                );
                                ui.label(
                                    RichText::new(format!("({})", format_ram_gb(draft.ram_mb)))
                                        .monospace()
                                        .size(12.0)
                                        .color(tokens.text_secondary),
                                );
                            });

                            let draft_val = *draft;
                            let is_dirty = draft_val != saved_spec;
                            let exceeds_rec = draft_val.cpus > limits.rec_cpus
                                || draft_val.ram_mb > limits.rec_ram_mb;

                            if exceeds_rec {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(tr.vm_resources_over_warn)
                                        .size(12.0)
                                        .color(tokens.warning_fg),
                                );
                            }
                            if is_running && is_dirty {
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(tr.vm_resources_running_hint)
                                        .size(12.0)
                                        .color(tokens.text_secondary),
                                );
                            }

                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                let save_intent = if is_dirty && !is_running {
                                    BtnIntent::Primary
                                } else {
                                    BtnIntent::Secondary
                                };
                                if ui
                                    .add_enabled(
                                        !busy && is_dirty,
                                        styled_button(
                                            tr.vm_save_resources_btn,
                                            save_intent,
                                            BTN_CARD_ACTION,
                                            tokens,
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.start_cli_task(
                                        "resources",
                                        vec![
                                            "resources".into(),
                                            vm.slug.into(),
                                            "--cpus".into(),
                                            draft_val.cpus.to_string(),
                                            "--ram".into(),
                                            draft_val.ram_mb.to_string(),
                                        ],
                                        ctx,
                                    );
                                }

                                if is_running {
                                    let restart_intent = if is_dirty {
                                        BtnIntent::Primary
                                    } else {
                                        BtnIntent::Secondary
                                    };
                                    if ui
                                        .add_enabled(
                                            !busy && is_dirty,
                                            styled_button(
                                                tr.vm_apply_restart_btn,
                                                restart_intent,
                                                BTN_SETTINGS_ACTION,
                                                tokens,
                                            ),
                                        )
                                        .clicked()
                                    {
                                        self.start_cli_task(
                                            "resources-restart",
                                            vec![
                                                "resources".into(),
                                                vm.slug.into(),
                                                "--cpus".into(),
                                                draft_val.cpus.to_string(),
                                                "--ram".into(),
                                                draft_val.ram_mb.to_string(),
                                                "--apply-restart".into(),
                                            ],
                                            ctx,
                                        );
                                    }
                                }

                                if ui
                                    .add_enabled(
                                        !busy,
                                        styled_button(
                                            tr.vm_reset_autotune_btn,
                                            BtnIntent::Secondary,
                                            BTN_CARD_ACTION,
                                            tokens,
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.start_cli_task(
                                        "resources-reset",
                                        vec!["resources".into(), vm.slug.into(), "--reset".into()],
                                        ctx,
                                    );
                                }
                            });
                        }
                    });
                });
            });
            // Left vertical status accent stripe on each VM card
            let stripe = Rect::from_min_size(
                egui::pos2(
                    card_resp.response.rect.min.x + 1.0,
                    card_resp.response.rect.min.y + 6.0,
                ),
                Vec2::new(4.0, card_resp.response.rect.height() - 12.0),
            );
            ui.painter()
                .rect_filled(stripe, CornerRadius::same(2), badge_col);
            ui.add_space(10.0);
        }

        // Dedicated Remote IDE (VS Code Remote-SSH) card
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr.ide_card_title)
                    .strong()
                    .size(15.5)
                    .color(tokens.text_strong),
            );
            ui.label(
                RichText::new(tr.ide_card_desc)
                    .size(13.0)
                    .color(tokens.text_secondary),
            );
            ui.add_space(8.0);

            // Highlighted synced local workspace path + direct actions
            egui::Frame::NONE
                .fill(tokens.bg_subtle)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(10, 8))
                .stroke(Stroke::new(1.0_f32, tokens.border_subtle))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new(format!("📁 {}", tr.ide_workspace_title))
                            .size(12.5)
                            .color(tokens.text_strong)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(self.project.path.display().to_string())
                                .monospace()
                                .size(12.5)
                                .color(tokens.text_primary),
                        );
                        status_pill(
                            ui,
                            "⇄ /workspace",
                            tokens.accent_fg,
                            tinted_bg(tokens.accent_fg, 24),
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                self.project.path.is_dir(),
                                styled_button(
                                    tr.ide_open_workspace_btn,
                                    BtnIntent::Secondary,
                                    BTN_CARD_ACTION,
                                    tokens,
                                ),
                            )
                            .clicked()
                        {
                            open_in_file_manager(&self.project.path);
                        }
                        if ui
                            .add(styled_button(
                                tr.ide_change_workspace_btn,
                                BtnIntent::Secondary,
                                BTN_CARD_ACTION,
                                tokens,
                            ))
                            .clicked()
                        {
                            self.folder_picker = Some(FolderPickerState::open(
                                PickerTarget::Project,
                                &self.project.path,
                            ));
                        }
                        if ui
                            .add(styled_button(
                                tr.ide_copy_path_btn,
                                BtnIntent::Secondary,
                                BTN_CARD_ACTION,
                                tokens,
                            ))
                            .clicked()
                        {
                            ctx.copy_text(self.project.path.display().to_string());
                        }
                    });
                });
            ui.add_space(8.0);

            let mut prefs_changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr.ide_machine_label).color(tokens.text_secondary));
                egui::ComboBox::from_id_salt("ide_machine_combo")
                    .selected_text(&self.selected_vm)
                    .show_ui(ui, |ui| {
                        for vm in ["forge-linux", "forge-windows", "forge-runner"] {
                            ui.selectable_value(&mut self.selected_vm, vm.to_string(), vm);
                        }
                    });

                ui.add_space(8.0);
                ui.label(RichText::new(tr.ide_profile_label).color(tokens.text_secondary));
                egui::ComboBox::from_id_salt("ide_profile_combo")
                    .selected_text(&self.prefs.ide_profile)
                    .show_ui(ui, |ui| {
                        for prof in IDE_PROFILES {
                            if ui
                                .selectable_value(
                                    &mut self.prefs.ide_profile,
                                    prof.to_string(),
                                    prof,
                                )
                                .changed()
                            {
                                prefs_changed = true;
                            }
                        }
                    });

                ui.add_space(8.0);
                if ui
                    .checkbox(&mut self.prefs.ide_no_launch, tr.ide_no_launch_label)
                    .changed()
                {
                    prefs_changed = true;
                }
            });

            if prefs_changed {
                let _ = save_preferences(&self.prefs);
            }

            ui.add_space(6.0);
            let preview_args = build_ide_args(
                &self.selected_vm,
                &self.prefs.ide_profile,
                &self.project.path,
                self.prefs.ide_no_launch,
            );
            let cmd_preview = format!("dev-forge-cli {}", preview_args.join(" "));

            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        styled_button(
                            tr.vm_ide_btn,
                            BtnIntent::Primary,
                            BTN_SETTINGS_ACTION,
                            tokens,
                        ),
                    )
                    .clicked()
                {
                    self.start_cli_task("ide", preview_args.clone(), ctx);
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(tr.ide_cmd_preview_label)
                        .size(12.5)
                        .color(tokens.text_muted),
                );
                ui.label(
                    RichText::new(&cmd_preview)
                        .monospace()
                        .size(12.0)
                        .color(tokens.text_strong),
                );
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(tr.ide_quick_help)
                    .size(12.5)
                    .color(tokens.text_secondary),
            );
            ui.add_space(4.0);
            egui::CollapsingHeader::new(
                RichText::new(tr.ide_detailed_guide_toggle)
                    .size(12.5)
                    .color(tokens.accent_fg),
            )
            .id_salt("ide_detailed_guide_header")
            .default_open(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr.ide_detailed_guide_body)
                        .size(12.5)
                        .color(tokens.text_secondary),
                );
            });
        });
    }

    fn render_boxes_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, tokens: ThemeTokens) {
        let tr = self.active_lang.tr();
        let busy = self.running_task.is_some();

        ui.label(
            RichText::new(tr.boxes_heading)
                .size(20.0)
                .strong()
                .color(tokens.text_strong),
        );
        ui.label(
            RichText::new(tr.boxes_desc)
                .size(13.5)
                .color(tokens.text_secondary),
        );
        ui.add_space(10.0);

        // Card 1: Box Directory Selector + Auto-discovered locations
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr.box_dir_label)
                    .strong()
                    .size(14.5)
                    .color(tokens.text_strong),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.prefs.box_out_dir)
                        .desired_width(460.0)
                        .font(egui::TextStyle::Monospace),
                );
                if resp.changed() {
                    self.refresh_box_archives();
                }
                if ui
                    .add(styled_button(
                        tr.browse_btn,
                        BtnIntent::Secondary,
                        BTN_TOOLBAR,
                        tokens,
                    ))
                    .clicked()
                {
                    let start = PathBuf::from(&self.prefs.box_out_dir);
                    self.folder_picker =
                        Some(FolderPickerState::open(PickerTarget::BoxOut, &start));
                }
                let dir_path = PathBuf::from(&self.prefs.box_out_dir);
                if ui
                    .add_enabled(
                        dir_path.is_dir(),
                        styled_button("📂", BtnIntent::Secondary, BTN_ICON, tokens),
                    )
                    .clicked()
                {
                    open_in_file_manager(&dir_path);
                }
            });

            if !self.env_snapshot.detected_box_dirs.is_empty() {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(tr.box_detected_dirs)
                            .size(12.5)
                            .color(tokens.text_secondary),
                    );
                    let detected = self.env_snapshot.detected_box_dirs.clone();
                    for dir in detected {
                        let dir_str = dir.to_string_lossy().to_string();
                        let active = self.prefs.box_out_dir == dir_str;
                        if ui
                            .selectable_label(
                                active,
                                RichText::new(&dir_str).monospace().size(12.0),
                            )
                            .clicked()
                        {
                            self.prefs.box_out_dir = dir_str;
                            let _ = save_preferences(&self.prefs);
                            self.refresh_box_archives();
                        }
                    }
                });
            }
        });

        ui.add_space(10.0);

        // Card 2: Discovered .box files inside the selected folder (e.g. WD Elements AE/DEV-FORGE.box)
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} ({})",
                        tr.box_archives_card,
                        self.box_archives.len()
                    ))
                    .strong()
                    .size(15.0)
                    .color(tokens.text_strong),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(styled_button(
                            tr.refresh_btn,
                            BtnIntent::Secondary,
                            BTN_TOOLBAR,
                            tokens,
                        ))
                        .clicked()
                    {
                        self.refresh_box_archives();
                    }
                });
            });
            ui.add_space(6.0);

            if self.box_archives.is_empty() {
                ui.label(RichText::new(tr.box_archives_empty).color(tokens.text_secondary));
            } else {
                let archives = self.box_archives.clone();
                for arch in archives {
                    egui::Frame::NONE
                        .fill(tokens.bg_subtle)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 8))
                        .stroke(Stroke::new(1.0_f32, tokens.border_subtle))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("📦 {}", arch.file_name))
                                        .monospace()
                                        .size(13.0)
                                        .color(tokens.text_strong)
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new(&arch.size_human)
                                        .monospace()
                                        .size(12.5)
                                        .color(tokens.accent_fg)
                                        .strong(),
                                );
                                if arch.has_sha256 {
                                    ui.label(
                                        RichText::new("✔ SHA-256")
                                            .size(12.0)
                                            .color(tokens.success_fg)
                                            .strong(),
                                    );
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add_enabled(
                                            !busy,
                                            styled_button(
                                                tr.delete_btn,
                                                BtnIntent::DangerOutline,
                                                BTN_DELETE_ROW,
                                                tokens,
                                            ),
                                        )
                                        .clicked()
                                    {
                                        self.pending_delete =
                                            Some(PendingDeleteAction::DeleteBoxFile(
                                                arch.full_path.clone(),
                                            ));
                                    }
                                    let vm_target = arch
                                        .inferred_machine
                                        .clone()
                                        .unwrap_or_else(|| self.selected_vm.clone());
                                    if ui
                                        .add_enabled(
                                            !busy,
                                            styled_button(
                                                format!("{} → {}", tr.box_install_btn, vm_target),
                                                BtnIntent::Primary,
                                                BTN_ARCHIVE_INSTALL,
                                                tokens,
                                            ),
                                        )
                                        .clicked()
                                    {
                                        let p_str = arch.full_path.to_string_lossy().to_string();
                                        if is_safe_path_arg(&p_str) {
                                            self.start_cli_task(
                                                "box install",
                                                vec![
                                                    "box".into(),
                                                    "install".into(),
                                                    vm_target,
                                                    "-b".into(),
                                                    p_str,
                                                ],
                                                ctx,
                                            );
                                        }
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }
            }
        });

        ui.add_space(10.0);

        // Card 3: Vagrant Registered Boxes
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr.boxes_installed_card)
                    .strong()
                    .size(15.0)
                    .color(tokens.text_strong),
            );
            ui.add_space(6.0);
            if self.env_snapshot.boxes.is_empty() {
                ui.label(RichText::new(tr.boxes_none).color(tokens.text_secondary));
            } else {
                let boxes_clone = self.env_snapshot.boxes.clone();
                for b in &boxes_clone {
                    let box_name = b.split_whitespace().next().unwrap_or("").to_string();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("• {b}"))
                                .monospace()
                                .size(12.5)
                                .color(tokens.text_primary),
                        );
                        if !box_name.is_empty() {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add_enabled(
                                        !busy,
                                        styled_button(
                                            tr.delete_btn,
                                            BtnIntent::DangerOutline,
                                            BTN_DELETE_ROW,
                                            tokens,
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.pending_delete =
                                        Some(PendingDeleteAction::RemoveVagrantBox(box_name));
                                }
                            });
                        }
                    });
                }
            }
        });

        ui.add_space(10.0);

        // Card 4: Mounted Storage Capacity Bars (High-Contrast Custom Painter)
        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr.storage_card)
                    .strong()
                    .size(15.0)
                    .color(tokens.text_strong),
            );
            ui.add_space(8.0);
            for d in &self.env_snapshot.disks {
                let used_ratio = if d.total_gb > 0.0 {
                    ((d.total_gb - d.free_gb) / d.total_gb).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                let pct = (used_ratio * 100.0).round() as u32;
                let bar_color = if used_ratio >= 0.90 {
                    tokens.error_fg
                } else if used_ratio >= 0.78 {
                    tokens.warning_fg
                } else {
                    tokens.accent_fg
                };
                let icon = if d.is_network { "🌐" } else { "💾" };

                egui::Frame::NONE
                    .fill(tokens.bg_subtle)
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 8))
                    .stroke(Stroke::new(1.0_f32, tokens.border_subtle))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{icon} {}", d.mount))
                                    .monospace()
                                    .size(13.0)
                                    .color(tokens.text_strong)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(format!("[{}]", d.fs))
                                    .monospace()
                                    .size(12.0)
                                    .color(tokens.text_secondary),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{:.1} GB {} {:.1} GB  ({pct}% {})",
                                        d.free_gb, tr.free_of, d.total_gb, tr.disk_used
                                    ))
                                    .monospace()
                                    .size(12.5)
                                    .color(tokens.text_primary)
                                    .strong(),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        draw_capacity_bar(ui, used_ratio, bar_color, tokens);
                    });
                ui.add_space(6.0);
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

        ui.label(
            RichText::new(tr.settings_heading)
                .size(20.0)
                .strong()
                .color(tokens.text_strong),
        );
        ui.add_space(10.0);

        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr.defaults_card)
                    .strong()
                    .size(15.0)
                    .color(tokens.text_strong),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr.lang_label)
                        .color(tokens.text_secondary)
                        .strong(),
                );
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

            ui.add_space(8.0);
            ui.label(
                RichText::new(tr.staging_dir_label)
                    .color(tokens.text_secondary)
                    .strong(),
            );
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.prefs.staging_dir)
                        .desired_width(420.0)
                        .font(egui::TextStyle::Monospace),
                );
                if ui
                    .add(styled_button(
                        tr.browse_btn,
                        BtnIntent::Secondary,
                        BTN_TOOLBAR,
                        tokens,
                    ))
                    .clicked()
                {
                    let start = PathBuf::from(&self.prefs.staging_dir);
                    self.folder_picker =
                        Some(FolderPickerState::open(PickerTarget::Staging, &start));
                }
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add(styled_button(
                        tr.save_defaults_btn,
                        BtnIntent::Primary,
                        BTN_SETTINGS_ACTION,
                        tokens,
                    ))
                    .clicked()
                {
                    self.sync_build_options_to_prefs();
                    if let Err(e) = save_preferences(&self.prefs) {
                        self.logs.push(format!("[ERROR] {e}"));
                    } else {
                        self.logs.push("[OK] ~/.dev-forge/config.toml actualizado.");
                    }
                }
                if ui
                    .add(styled_button(
                        tr.reset_defaults_btn,
                        BtnIntent::Secondary,
                        BTN_SETTINGS_ACTION,
                        tokens,
                    ))
                    .clicked()
                {
                    self.prefs = reset_preferences();
                    self.active_lang = resolve_active_language(&self.prefs);
                    self.refresh_box_archives();
                }
            });
        });

        ui.add_space(12.0);

        card_frame(tokens).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr.diag_card)
                    .strong()
                    .size(15.0)
                    .color(tokens.text_strong),
            );
            ui.label(RichText::new(tr.diag_desc).color(tokens.text_secondary));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !busy,
                        styled_button(
                            tr.run_doctor_btn,
                            BtnIntent::Secondary,
                            BTN_SETTINGS_ACTION,
                            tokens,
                        ),
                    )
                    .clicked()
                {
                    self.start_cli_task("doctor", vec!["doctor".into()], ctx);
                }
                if ui
                    .add_enabled(
                        !busy,
                        styled_button(
                            tr.tune_host_btn,
                            BtnIntent::Secondary,
                            BTN_SETTINGS_ACTION,
                            tokens,
                        ),
                    )
                    .clicked()
                {
                    self.start_cli_task("tune", vec!["tune".into()], ctx);
                }
                if ui
                    .add_enabled(
                        !busy,
                        styled_button(
                            tr.clean_compiler_cache_btn,
                            BtnIntent::Secondary,
                            BTN_SETTINGS_ACTION,
                            tokens,
                        ),
                    )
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
            .default_width(510.0)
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
                        ui.label(
                            RichText::new(format!("dev-forge v{}", env!("CARGO_PKG_VERSION")))
                                .strong()
                                .size(16.0)
                                .color(tokens.text_strong),
                        );
                        ui.label(RichText::new(tr.app_subtitle).color(tokens.text_secondary));
                        ui.label(RichText::new(sec_title).color(tokens.accent_fg).strong());
                    });
                });
                ui.separator();
                ui.label(RichText::new(sec_body).color(tokens.text_primary));
                ui.add_space(8.0);
                ui.separator();
                ui.label(
                    RichText::new(tr.help_shortcuts_title)
                        .strong()
                        .color(tokens.text_strong),
                );
                ui.label(RichText::new(tr.help_shortcuts_body).color(tokens.text_secondary));
            });
        self.help_open = open;
    }

    fn render_box_source_modal(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let Some(vm) = self.pending_box_source_vm.clone() else {
            return;
        };
        let tr = self.active_lang.tr();
        let mut close_modal = false;
        let mut chosen_source: Option<&'static str> = None;

        egui::Window::new(format!("{} ({})", tr.box_missing_title, vm))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(460.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(tr.box_missing_desc)
                        .size(13.0)
                        .color(tokens.text_secondary),
                );
                ui.add_space(12.0);
                ui.vertical_centered_justified(|ui| {
                    if ui
                        .button(
                            RichText::new(tr.box_source_github_btn)
                                .strong()
                                .color(tokens.accent_fg),
                        )
                        .clicked()
                    {
                        chosen_source = Some("github");
                        close_modal = true;
                    }
                    ui.add_space(4.0);
                    if ui.button(tr.box_source_build_btn).clicked() {
                        chosen_source = Some("build");
                        close_modal = true;
                    }
                    ui.add_space(4.0);
                    if ui.button(tr.cancel_btn).clicked() {
                        close_modal = true;
                    }
                });
            });

        if close_modal {
            self.pending_box_source_vm = None;
        }
        if let Some(src) = chosen_source {
            self.start_cli_task(
                "up",
                vec!["up".into(), vm, "--box-source".into(), src.into()],
                ctx,
            );
        }
    }

    fn render_delete_confirm_modal(&mut self, ctx: &egui::Context, tokens: ThemeTokens) {
        let Some(action) = self.pending_delete.clone() else {
            return;
        };
        let tr = self.active_lang.tr();
        let target_label = match &action {
            PendingDeleteAction::DestroyVm(vm) => format!("VM: {vm}"),
            PendingDeleteAction::RemoveVagrantBox(name) => format!("Vagrant box: {name}"),
            PendingDeleteAction::DeleteBoxFile(path) => format!("File: {}", path.display()),
        };

        let mut close_modal = false;
        let mut confirmed = false;

        egui::Window::new(tr.confirm_delete_title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(440.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(&target_label)
                        .monospace()
                        .size(13.0)
                        .color(tokens.text_strong),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(styled_button(
                            tr.confirm_delete_btn,
                            BtnIntent::DangerSolid,
                            BTN_MODAL,
                            tokens,
                        ))
                        .clicked()
                    {
                        confirmed = true;
                        close_modal = true;
                    }
                    if ui
                        .add(styled_button(
                            tr.cancel_btn,
                            BtnIntent::Secondary,
                            BTN_MODAL,
                            tokens,
                        ))
                        .clicked()
                    {
                        close_modal = true;
                    }
                });
            });

        if close_modal {
            self.pending_delete = None;
        }
        if confirmed {
            match action {
                PendingDeleteAction::DestroyVm(vm) => {
                    self.start_cli_task("destroy", vec!["destroy".into(), vm, "--yes".into()], ctx);
                }
                PendingDeleteAction::RemoveVagrantBox(name) => {
                    self.start_cli_task(
                        "box remove",
                        vec!["box".into(), "remove".into(), name],
                        ctx,
                    );
                }
                PendingDeleteAction::DeleteBoxFile(path) => match std::fs::remove_file(&path) {
                    Ok(_) => {
                        let sha = PathBuf::from(format!("{}.sha256", path.display()));
                        let _ = std::fs::remove_file(&sha);
                        self.logs
                            .push(format!("[OK] Archivo eliminado: {}", path.display()));
                        self.box_archives = scan_box_archives(Path::new(&self.prefs.box_out_dir));
                    }
                    Err(e) => {
                        self.logs.push(format!(
                            "[ERROR] No se pudo eliminar {}: {e}",
                            path.display()
                        ));
                    }
                },
            }
        }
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
            .default_size([540.0, 360.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr.picker_current).color(tokens.text_secondary));
                    ui.label(
                        RichText::new(picker.current_dir.display().to_string())
                            .monospace()
                            .color(tokens.text_strong)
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
                                    .color(tokens.cta_text)
                                    .strong(),
                            )
                            .fill(tokens.cta_fill),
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
                    self.refresh_box_archives();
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
        if !self.clamped_window_once {
            if let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) {
                let clamped_h = (monitor.y - 100.0).clamp(540.0, 780.0);
                let clamped_w = (monitor.x - 120.0).clamp(860.0, 1120.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                    clamped_w, clamped_h,
                )));
                self.clamped_window_once = true;
            }
        }

        self.poll_background_channels(ctx);
        self.drive_screenshot_harness(ctx);
        self.handle_shortcuts(ctx);
        let tokens = apply_theme(ctx, self.prefs.dark_mode);

        self.render_tier1_toolbar(ctx, tokens);
        self.render_tier2_context_toolbar(ctx, tokens);
        self.render_persistent_bottom_dock(ctx, tokens);
        self.render_side_nav(ctx, tokens);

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
                        ActiveTab::Boxes => self.render_boxes_view(ui, ctx, tokens),
                        ActiveTab::Settings => self.render_settings_view(ui, ctx, tokens),
                    });
            });

        self.render_contextual_help_modal(ctx, tokens);
        self.render_folder_picker_modal(ctx, tokens);
        self.render_box_source_modal(ctx, tokens);
        self.render_delete_confirm_modal(ctx, tokens);
    }
}

/// Paints a crisp, high-contrast rounded capacity bar visible in both Dark and Light modes.
fn draw_capacity_bar(ui: &mut egui::Ui, ratio: f32, fill_color: Color32, tokens: ThemeTokens) {
    let desired = Vec2::new(ui.available_width(), 9.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(4);
        ui.painter().rect(
            rect,
            radius,
            tokens.bar_track,
            Stroke::new(1.0_f32, tokens.border_subtle),
            StrokeKind::Inside,
        );
        let fill_w =
            (rect.width() * ratio.clamp(0.0, 1.0)).max(if ratio > 0.0 { 4.0 } else { 0.0 });
        if fill_w > 0.0 {
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w, rect.height()));
            ui.painter().rect_filled(fill_rect, radius, fill_color);
        }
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

fn save_color_image_png(img: &egui::ColorImage, path: &Path) {
    let w = img.width() as u32;
    let h = img.height() as u32;
    let mut raw = Vec::with_capacity((w * h * 4) as usize);
    for px in &img.pixels {
        raw.extend_from_slice(&px.to_srgba_unmultiplied());
    }
    if let Some(buf) = image::RgbaImage::from_raw(w, h, raw) {
        let _ = buf.save(path);
    }
}
