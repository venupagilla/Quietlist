use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate, NaiveDateTime};
use eframe::egui::{
    self, pos2, Align, Color32, CornerRadius, FontId, Key, Layout, Margin, Rect, RichText, Sense,
    Stroke, TextEdit, ViewportCommand,
};

use crate::core::{
    parse_quick_add, today_iso, AppSettings, Priority, Progress, Task, TaskStore, ThemeMode,
    WidgetSize,
};
use crate::platform::{
    apply_dwm_appearance, apply_widget_window_style, default_top_right_position, ensure_on_screen,
    is_autostart_enabled, is_system_dark_mode, set_autostart_enabled, set_dwm_dark_flag,
    set_window_visible_and_focus, style_popup_window_by_title, take_hotkey_pressed,
    window::extract_hwnd, TrayAction, TrayController, TrayInitialState, ZOrderManager,
};

use super::theme::{load_system_fonts, Palette, CARD_RADIUS, ROW_RADIUS};
use super::widgets::{
    add_circle_button_at, circular_checkbox, delete_icon_button, drag_handle_at, page_dots,
    progress_list_badge, submit_arrow_button,
};

const QUICK_ADD_ID: &str = "quick_add_input";
const INLINE_EDIT_ID: &str = "inline_edit_input";
const POSITION_SAVE_DEBOUNCE: Duration = Duration::from_millis(450);
const UNDO_TIMEOUT: Duration = Duration::from_secs(4);
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ViewFilter {
    #[default]
    Today,
    Pending,
    Done,
}

impl ViewFilter {
    fn next(self) -> Self {
        match self {
            Self::Today => Self::Pending,
            Self::Pending => Self::Done,
            Self::Done => Self::Today,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Today => "Today's Tasks",
            Self::Pending => "Pending Tasks",
            Self::Done => "Completed Tasks",
        }
    }

    fn matches(self, task: &Task) -> bool {
        match self {
            Self::Today => true,
            Self::Pending => !task.completed,
            Self::Done => task.completed,
        }
    }
}

pub struct TodoWidgetApp {
    store: TaskStore,
    settings: AppSettings,
    palette: Palette,

    tasks: Vec<Task>,
    progress: Progress,
    displayed_ratio: f32,
    check_anims: HashMap<i64, f32>,
    current_date: NaiveDate,
    view_filter: ViewFilter,
    current_page: usize,
    page_fade: f32,

    // On-demand floating quick-add state
    adding: bool,
    draft_title: String,
    draft_priority: Priority,
    focus_quick_add: bool,
    popup_had_focus: bool,

    // Inline edit state
    editing_task_id: Option<i64>,
    editing_title: String,
    focus_inline_edit: bool,

    // Drag-to-reorder state
    dragging_task_id: Option<i64>,

    // Undo delete toast / transient status message
    deleted_toast: Option<(Task, Instant)>,
    status_toast: Option<(String, Instant)>,

    // Platform integration
    hwnd: Option<isize>,
    zorder: Option<ZOrderManager>,
    tray: Option<TrayController>,
    visible: bool,
    last_pos: Option<egui::Pos2>,
    pending_pos_save: Option<(egui::Pos2, Instant)>,

    hovered_task_id: Option<i64>,
    card_hovered: bool,
    last_frame_instant: Option<Instant>,
}

impl TodoWidgetApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        store: TaskStore,
        settings: AppSettings,
    ) -> Self {
        load_system_fonts(&cc.egui_ctx);

        let is_dark = Self::resolve_is_dark(settings.theme);
        let palette = Palette::resolve(is_dark, settings.opacity);
        palette.apply(&cc.egui_ctx);

        let today = Local::now().date_naive();
        if settings.rollover {
            let _ = store.rollover_overdue_tasks(today);
        }

        let hwnd = extract_hwnd(cc);
        let zorder = hwnd.map(|raw| {
            apply_widget_window_style(raw, is_dark);
            ZOrderManager::install(raw, cc.egui_ctx.clone(), is_dark)
        });

        let tray = TrayController::new(
            TrayInitialState {
                hwnd,
                locked: settings.locked,
                rollover: settings.rollover,
                autostart: is_autostart_enabled(),
                theme: settings.theme,
                opacity: settings.opacity,
                size: settings.size,
            },
            cc.egui_ctx.clone(),
        )
        .ok();

        let mut app = Self {
            store,
            settings,
            palette,
            tasks: Vec::new(),
            progress: Progress::default(),
            displayed_ratio: 0.0,
            check_anims: HashMap::new(),
            current_date: today,
            view_filter: ViewFilter::Today,
            current_page: 0,
            page_fade: 1.0,
            adding: false,
            draft_title: String::new(),
            draft_priority: Priority::Low,
            focus_quick_add: false,
            popup_had_focus: false,
            editing_task_id: None,
            editing_title: String::new(),
            focus_inline_edit: false,
            dragging_task_id: None,
            deleted_toast: None,
            status_toast: None,
            hwnd,
            zorder,
            tray,
            visible: true,
            last_pos: None,
            pending_pos_save: None,
            hovered_task_id: None,
            card_hovered: false,
            last_frame_instant: None,
        };
        app.reload_data();
        app.displayed_ratio = app.target_ratio();
        for task in &app.tasks {
            app.check_anims
                .insert(task.id, if task.completed { 1.0 } else { 0.0 });
        }
        app
    }

    fn target_ratio(&self) -> f32 {
        if self.progress.total == 0 {
            0.0
        } else {
            (self.progress.completed as f32 / self.progress.total as f32).clamp(0.0, 1.0)
        }
    }

    fn rows_per_page(&self) -> usize {
        match self.settings.size {
            WidgetSize::Compact | WidgetSize::Regular => 4,
            WidgetSize::Tall => 6,
        }
    }

    fn visible_tasks(&self) -> Vec<Task> {
        self.tasks
            .iter()
            .filter(|t| self.view_filter.matches(t))
            .cloned()
            .collect()
    }

    fn total_pages(&self) -> usize {
        let rpp = self.rows_per_page();
        let len = self
            .tasks
            .iter()
            .filter(|t| self.view_filter.matches(t))
            .count();
        ((len + rpp.saturating_sub(1)) / rpp).max(1)
    }

    fn switch_page(&mut self, next_page: usize, ctx: &egui::Context) {
        let clamped = next_page.min(self.total_pages().saturating_sub(1));
        if clamped != self.current_page {
            self.current_page = clamped;
            self.page_fade = 0.08;
            ctx.request_repaint();
        }
    }

    fn resolve_is_dark(mode: ThemeMode) -> bool {
        match mode {
            ThemeMode::Auto => is_system_dark_mode(),
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
        }
    }

    fn refresh_palette(&mut self, ctx: &egui::Context) {
        let is_dark = Self::resolve_is_dark(self.settings.theme);
        self.palette = Palette::resolve(is_dark, self.settings.opacity);
        self.palette.apply(ctx);
        set_dwm_dark_flag(is_dark);
        if let Some(raw) = self.hwnd {
            apply_dwm_appearance(raw, is_dark);
        }
    }

    fn reload_data(&mut self) {
        self.current_date = Local::now().date_naive();
        if let Ok(list) = self.store.list_all() {
            self.tasks = list;
        }
        self.progress = Progress::from_tasks(&self.tasks);
        let max_page = self.total_pages().saturating_sub(1);
        if self.current_page > max_page {
            self.current_page = max_page;
        }
    }

    fn check_midnight_rollover(&mut self, ctx: &egui::Context) {
        let now = Local::now();
        let today = now.date_naive();
        if today != self.current_date {
            if self.settings.rollover {
                let _ = self.store.rollover_overdue_tasks(today);
            }
            self.reload_data();
            ctx.request_repaint();
        }
        if let Some(tomorrow) = today.succ_opt() {
            if let Some(next_midnight) = tomorrow.and_hms_opt(0, 0, 2) {
                let secs = (next_midnight - now.naive_local()).num_seconds().max(5) as u64;
                ctx.request_repaint_after(Duration::from_secs(secs));
            }
        }
    }

    fn summon_and_focus_quick_add(&mut self, ctx: &egui::Context) {
        self.visible = true;
        if let Some(raw) = self.hwnd {
            set_window_visible_and_focus(raw, true, true);
        }
        if let Some(z) = &self.zorder {
            z.enforce();
        }
        self.adding = true;
        self.focus_quick_add = true;
        ctx.request_repaint();
    }

    fn submit_quick_add(&mut self, ctx: &egui::Context) {
        let parsed = parse_quick_add(&self.draft_title, self.draft_priority);
        if parsed.title.is_empty() {
            return;
        }
        let today = today_iso();
        if let Ok(Some(task)) = self.store.add_task(
            &parsed.title,
            parsed.priority,
            Some(&today),
            parsed.scheduled_time.as_deref(),
        ) {
            self.check_anims.insert(task.id, 0.0);
            self.draft_title.clear();
            self.draft_priority = Priority::Low;
            self.adding = false;
            self.current_page = 0;
            self.page_fade = 0.2;
            self.reload_data();
            ctx.request_repaint();
        }
    }

    fn commit_inline_edit(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.editing_task_id.take() {
            let trimmed = self.editing_title.trim().to_string();
            if !trimmed.is_empty() {
                let _ = self.store.update_title(id, &trimmed);
                self.reload_data();
            }
            self.editing_title.clear();
            ctx.request_repaint();
        }
    }

    fn export_markdown_to_desktop(&mut self, ctx: &egui::Context) {
        let Ok(md) = self.store.export_markdown() else {
            return;
        };
        let base = std::env::var_os("USERPROFILE")
            .map(|p| PathBuf::from(p).join("Desktop"))
            .unwrap_or_else(|| PathBuf::from("."));
        let filename = format!("Quietlist-Tasks-{}.md", today_iso());
        let path = base.join(&filename);
        let msg = match std::fs::write(&path, md) {
            Ok(()) => format!("Exported to Desktop/{filename}"),
            Err(_) => "Export failed".to_string(),
        };
        self.status_toast = Some((msg, Instant::now()));
        ctx.request_repaint();
    }

    fn handle_tray_actions(&mut self, ctx: &egui::Context) {
        while let Some(action) = self.tray.as_ref().and_then(TrayController::pop_action) {
            match action {
                TrayAction::ToggleVisible => {
                    if let Some(z) = &self.zorder {
                        z.enforce();
                    }
                    ctx.request_repaint();
                }
                TrayAction::NewTask => {
                    self.summon_and_focus_quick_add(ctx);
                }
                TrayAction::ResetPosition => {
                    let (sx, sy) = default_top_right_position(self.settings.size.dimensions());
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(sx, sy)));
                    let _ = self.store.save_position(sx, sy);
                    self.last_pos = Some(egui::pos2(sx, sy));
                    self.pending_pos_save = None;
                    ctx.request_repaint();
                }
                TrayAction::ArchiveCompleted => {
                    if let Ok(count) = self.store.archive_completed() {
                        if count > 0 {
                            self.reload_data();
                            self.status_toast =
                                Some((format!("Archived {count} completed"), Instant::now()));
                        } else {
                            self.status_toast =
                                Some(("No completed tasks".to_string(), Instant::now()));
                        }
                    }
                    ctx.request_repaint();
                }
                TrayAction::ExportMarkdown => {
                    self.export_markdown_to_desktop(ctx);
                }
                TrayAction::ToggleLock => {
                    self.settings.locked = !self.settings.locked;
                    let _ = self.store.save_locked(self.settings.locked);
                    if let Some(tray) = &self.tray {
                        tray.set_locked(self.settings.locked);
                    }
                    ctx.request_repaint();
                }
                TrayAction::ToggleRollover => {
                    self.settings.rollover = !self.settings.rollover;
                    let _ = self.store.save_rollover(self.settings.rollover);
                    if self.settings.rollover {
                        let _ = self.store.rollover_overdue_tasks(self.current_date);
                        self.reload_data();
                    }
                    if let Some(tray) = &self.tray {
                        tray.set_rollover(self.settings.rollover);
                    }
                    ctx.request_repaint();
                }
                TrayAction::ToggleAutostart => {
                    let next = !is_autostart_enabled();
                    let applied = set_autostart_enabled(next);
                    if let Some(tray) = &self.tray {
                        tray.set_autostart(if applied { next } else { is_autostart_enabled() });
                    }
                    ctx.request_repaint();
                }
                TrayAction::SetTheme(theme) => {
                    self.settings.theme = theme;
                    let _ = self.store.save_theme(theme);
                    self.refresh_palette(ctx);
                    if let Some(tray) = &self.tray {
                        tray.set_theme(theme);
                    }
                    ctx.request_repaint();
                }
                TrayAction::SetOpacity(opacity) => {
                    self.settings.opacity = opacity;
                    let _ = self.store.save_opacity(opacity);
                    self.refresh_palette(ctx);
                    if let Some(tray) = &self.tray {
                        tray.set_opacity(opacity);
                    }
                    ctx.request_repaint();
                }
                TrayAction::SetSize(size) => {
                    self.settings.size = size;
                    let _ = self.store.save_size(size);
                    let dims = size.dimensions();
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(dims[0], dims[1])));
                    if let Some(pos) = self.last_pos {
                        let (sx, sy) = ensure_on_screen((pos.x, pos.y), dims);
                        if (sx - pos.x).abs() > 1.0 || (sy - pos.y).abs() > 1.0 {
                            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(
                                sx, sy,
                            )));
                            let _ = self.store.save_position(sx, sy);
                        }
                    }
                    let max_page = self.total_pages().saturating_sub(1);
                    if self.current_page > max_page {
                        self.current_page = max_page;
                    }
                    if let Some(tray) = &self.tray {
                        tray.set_size(size);
                    }
                    ctx.request_repaint();
                }
                TrayAction::Quit => {
                    self.flush_pending_position();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
    }

    fn track_window_position(&mut self, ctx: &egui::Context) {
        let current = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
        if let Some(pos) = current {
            if let Some(prev) = self.last_pos {
                if (pos.x - prev.x).abs() > 0.5 || (pos.y - prev.y).abs() > 0.5 {
                    self.pending_pos_save = Some((pos, Instant::now()));
                }
            }
            self.last_pos = Some(pos);
        }

        if let Some((pos, changed_at)) = self.pending_pos_save {
            if changed_at.elapsed() >= POSITION_SAVE_DEBOUNCE {
                let _ = self.store.save_position(pos.x, pos.y);
                self.pending_pos_save = None;
            } else {
                let remaining = POSITION_SAVE_DEBOUNCE.saturating_sub(changed_at.elapsed());
                ctx.request_repaint_after(remaining);
            }
        }
    }

    fn flush_pending_position(&mut self) {
        if let Some((pos, _)) = self.pending_pos_save.take() {
            let _ = self.store.save_position(pos.x, pos.y);
        }
    }

    fn advance_animations(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let dt = self
            .last_frame_instant
            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
            .unwrap_or(1.0 / 60.0);
        self.last_frame_instant = Some(now);

        let mut needs_repaint = false;

        // Progress badge ring animation.
        let target_r = self.target_ratio();
        let rd = target_r - self.displayed_ratio;
        if rd.abs() > 0.002 {
            let step = 1.0 - (-10.0 * dt).exp();
            self.displayed_ratio += rd * step;
            needs_repaint = true;
        } else {
            self.displayed_ratio = target_r;
        }

        // Checkbox fill animations.
        for task in &self.tasks {
            let target = if task.completed { 1.0 } else { 0.0 };
            let entry = self.check_anims.entry(task.id).or_insert(target);
            let d = target - *entry;
            if d.abs() > 0.01 {
                let step = 1.0 - (-14.0 * dt).exp();
                *entry += d * step;
                needs_repaint = true;
            } else {
                *entry = target;
            }
        }

        if self.page_fade < 0.99 {
            let step = 1.0 - (-14.0 * dt).exp();
            self.page_fade = (self.page_fade + (1.0 - self.page_fade) * step).min(1.0);
            needs_repaint = true;
        } else {
            self.page_fade = 1.0;
        }

        if needs_repaint {
            ctx.request_repaint();
        }
    }

    fn format_task_time(task: &Task) -> String {
        task.scheduled_time.clone().unwrap_or_else(|| {
            NaiveDateTime::parse_from_str(&task.created_at, "%Y-%m-%dT%H:%M:%S")
                .map(|dt| dt.format("%-I:%M %p").to_string())
                .unwrap_or_else(|_| "Today".to_string())
        })
    }

    fn scale_alpha(c: Color32, mul: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * mul).round() as u8)
    }

    fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
        let u = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
        Color32::from_rgba_unmultiplied(u(a.r(), b.r()), u(a.g(), b.g()), u(a.b(), b.b()), u(a.a(), b.a()))
    }

    /// Paints a subtle vertical frosted gradient pill with a crisp 1px inner white border.
    fn paint_gradient_card(painter: &egui::Painter, rect: Rect, palette: Palette) {
        let r = CARD_RADIUS;
        let top = palette.card_bg_top;
        let bot = palette.card_bg_bottom;

        // Draw top rounded base, then smooth vertical gradient bands clipped cleanly inside the pill.
        let bands = 12usize;
        for i in 0..bands {
            let t0 = i as f32 / bands as f32;
            let t1 = (i + 1) as f32 / bands as f32;
            let mid_t = (t0 + t1) * 0.5;
            let col = Self::lerp_color(top, bot, mid_t);
            let y0 = rect.top() + rect.height() * t0;
            let y1 = rect.top() + rect.height() * t1;
            let band = Rect::from_min_max(pos2(rect.left(), y0), pos2(rect.right(), y1));
            let clip_painter = painter.with_clip_rect(band);
            clip_painter.rect_filled(rect, CornerRadius::same(r), col);
        }

        // Crisp 1px inner border (zero bluish halo).
        painter.rect_stroke(
            rect,
            CornerRadius::same(r),
            Stroke::new(1.0_f32, palette.card_border),
            egui::StrokeKind::Inside,
        );
    }

    fn render_left_summary(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let palette = self.palette;
        let col_w = 96.0_f32;
        let col_h = ui.available_height();

        let (rect, drag_resp) = ui.allocate_exact_size(
            egui::vec2(col_w, col_h),
            if self.settings.locked {
                Sense::hover()
            } else {
                Sense::click_and_drag()
            },
        );

        if !self.settings.locked && drag_resp.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );

        // Interactive progress ring badge + always-visible subtle `+` add button right beside it.
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let tip = format!(
                "{} — click for {}",
                self.view_filter.label(),
                self.view_filter.next().label()
            );
            if progress_list_badge(ui, palette, self.displayed_ratio, &tip).clicked() {
                self.view_filter = self.view_filter.next();
                self.current_page = 0;
                self.page_fade = 0.15;
                ctx.request_repaint();
            }

            let (plus_rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::hover());
            if add_circle_button_at(
                ui,
                plus_rect,
                palette,
                egui::Id::new("left_header_add_btn"),
            )
            .clicked()
            {
                self.adding = !self.adding;
                if self.adding {
                    self.focus_quick_add = true;
                } else {
                    self.draft_title.clear();
                    self.draft_priority = Priority::Low;
                }
                ctx.request_repaint();
            }
        });

        child.add_space(10.0);

        // Split typography counter: bright bold `1` + softer muted `/4`.
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            ui.label(
                RichText::new(self.progress.completed.to_string())
                    .size(44.0)
                    .strong()
                    .color(palette.text_primary),
            );
            ui.vertical(|ui| {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!("/{}", self.progress.total))
                        .size(28.0)
                        .color(Self::scale_alpha(palette.text_secondary, 0.72)),
                );
            });
        });

        let remaining = (child.available_height() - 18.0).max(0.0);
        child.add_space(remaining);
        child.label(
            RichText::new(self.view_filter.label())
                .size(12.5)
                .color(palette.text_muted_label),
        );
    }

    fn close_quick_add(&mut self, ctx: &egui::Context) {
        self.adding = false;
        self.popup_had_focus = false;
        self.draft_title.clear();
        self.draft_priority = Priority::Low;
        ctx.memory_mut(|m| m.surrender_focus(egui::Id::new(QUICK_ADD_ID)));
        ctx.request_repaint();
    }

    fn render_floating_quick_add(&mut self, ctx: &egui::Context, _card_rect: Rect) {
        if !self.adding {
            return;
        }
        // Global Escape from either viewport closes the popup cleanly.
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.close_quick_add(ctx);
            return;
        }

        let widget_dims = self.settings.size.dimensions();
        let popup_size = [widget_dims[0], 104.0_f32];
        let (default_x, default_y) = default_top_right_position(widget_dims);
        // Align horizontally with the exact left edge and width of the main widget.
        let (anchor_x, anchor_y) = if let Some(wp) = self.last_pos {
            (wp.x, wp.y + widget_dims[1] + 8.0)
        } else {
            (default_x, default_y + widget_dims[1] + 8.0)
        };
        let safe = ensure_on_screen((anchor_x, anchor_y), popup_size);
        let popup_pos = [safe.0, safe.1];

        let popup_id = egui::ViewportId::from_hash_of("quietlist_add_task_popup");
        let builder = egui::ViewportBuilder::default()
            .with_title("New Task")
            .with_inner_size(popup_size)
            .with_position(popup_pos)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false);

        let palette = self.palette;
        let input_id = egui::Id::new(QUICK_ADD_ID);
        let mut should_submit = false;
        let mut should_close = false;

        ctx.show_viewport_immediate(popup_id, builder, |popup_ctx, _class| {
            palette.apply(popup_ctx);
            style_popup_window_by_title("New Task", CARD_RADIUS as f32, palette.is_dark);

            // Auto-close the popup whenever the user clicks outside it (loses OS focus).
            let focused = popup_ctx.input(|i| i.viewport().focused);
            if focused == Some(true) {
                self.popup_had_focus = true;
            } else if self.popup_had_focus && focused == Some(false) {
                should_close = true;
            }

            if popup_ctx.input(|i| i.viewport().close_requested())
                || popup_ctx.input(|i| i.key_pressed(Key::Escape))
            {
                should_close = true;
            }

            let rect = popup_ctx.screen_rect().shrink(2.0);
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(popup_ctx, |ui| {
                    // Same vertical gradient & 24px corners as the main widget, but fully solid opacity.
                    let mut solid_palette = palette;
                    solid_palette.card_bg_top = Color32::from_rgb(
                        palette.card_bg_top.r(),
                        palette.card_bg_top.g(),
                        palette.card_bg_top.b(),
                    );
                    solid_palette.card_bg_bottom = Color32::from_rgb(
                        palette.card_bg_bottom.r(),
                        palette.card_bg_bottom.g(),
                        palette.card_bg_bottom.b(),
                    );
                    Self::paint_gradient_card(ui.painter(), rect, solid_palette);

                    let inner = rect.shrink2(egui::vec2(18.0, 14.0));
                    let mut inner_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(inner)
                            .layout(Layout::top_down(Align::Min)),
                    );

                    // Header row: title + parsed time preview + close button.
                    let preview = parse_quick_add(&self.draft_title, self.draft_priority);
                    inner_ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("New Task")
                                .size(12.5)
                                .strong()
                                .color(palette.text_primary),
                        );
                        if let Some(tm) = &preview.scheduled_time {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(tm)
                                    .size(10.8)
                                    .color(palette.badge_yellow),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("×").size(14.5).color(palette.text_secondary),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text("Cancel (Esc)")
                                .clicked()
                            {
                                should_close = true;
                            }
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new("Esc")
                                    .size(10.0)
                                    .color(Self::scale_alpha(palette.text_secondary, 0.65)),
                            );
                        });
                    });

                    inner_ui.add_space(8.0);

                    // Single clean input row: [Priority capsule] [Text input...] [→]
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 14))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Self::scale_alpha(palette.badge_yellow, 0.55),
                        ))
                        .corner_radius(CornerRadius::same(11))
                        .inner_margin(Margin::symmetric(7, 6))
                        .show(&mut inner_ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;

                                // High-contrast clickable priority capsule on the left side.
                                let (prio_label, prio_bg, prio_border, prio_text) =
                                    match self.draft_priority {
                                        Priority::None => (
                                            "Prio",
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 58),
                                            palette.text_secondary,
                                        ),
                                        Priority::Low => (
                                            "Low",
                                            Color32::from_rgba_unmultiplied(64, 148, 255, 88),
                                            Color32::from_rgba_unmultiplied(120, 185, 255, 165),
                                            Color32::from_rgb(232, 244, 255),
                                        ),
                                        Priority::Medium => (
                                            "Med",
                                            Color32::from_rgba_unmultiplied(238, 162, 32, 92),
                                            Color32::from_rgba_unmultiplied(255, 198, 92, 165),
                                            Color32::from_rgb(255, 244, 220),
                                        ),
                                        Priority::High => (
                                            "High",
                                            Color32::from_rgba_unmultiplied(235, 76, 76, 98),
                                            Color32::from_rgba_unmultiplied(255, 130, 130, 175),
                                            Color32::from_rgb(255, 234, 234),
                                        ),
                                    };
                                let cap_resp = egui::Frame::new()
                                    .fill(prio_bg)
                                    .stroke(Stroke::new(1.0_f32, prio_border))
                                    .corner_radius(CornerRadius::same(99))
                                    .inner_margin(Margin::symmetric(8, 2))
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(prio_label)
                                                    .size(10.5)
                                                    .strong()
                                                    .color(prio_text),
                                            )
                                            .sense(Sense::click()),
                                        )
                                    })
                                    .inner;
                                let cap_resp = cap_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text("Click to cycle priority");
                                if cap_resp.clicked() {
                                    self.draft_priority = self.draft_priority.next();
                                    popup_ctx.request_repaint();
                                }

                                // Text input filling the middle cleanly.
                                let resp = ui.add(
                                    TextEdit::singleline(&mut self.draft_title)
                                        .id(input_id)
                                        .frame(false)
                                        .hint_text(
                                            RichText::new("Add a task… (9:00-9:30)")
                                                .size(12.5)
                                                .color(palette.text_secondary),
                                        )
                                        .font(FontId::proportional(13.0))
                                        .text_color(palette.text_primary)
                                        .desired_width((ui.available_width() - 26.0).max(80.0)),
                                );
                                if self.focus_quick_add {
                                    resp.request_focus();
                                    self.focus_quick_add = false;
                                }
                                if popup_ctx.input(|i| i.key_pressed(Key::Enter)) {
                                    should_submit = true;
                                }

                                // Green arrow submit button pinned to the right end of the input box.
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if submit_arrow_button(ui, palette).clicked() {
                                        should_submit = true;
                                    }
                                });
                            });
                        });
                });
        });

        if should_close {
            self.close_quick_add(ctx);
        } else if should_submit {
            self.submit_quick_add(ctx);
        }
    }

    fn render_floating_toast(&mut self, ctx: &egui::Context, card_rect: Rect) {
        if self.adding {
            return;
        }
        let palette = self.palette;
        let anchor = pos2(card_rect.left() + 122.0, card_rect.bottom() - 38.0);
        let width = (card_rect.width() - 144.0).max(160.0);

        if let Some((task, deleted_at)) = self.deleted_toast.clone() {
            if deleted_at.elapsed() >= UNDO_TIMEOUT {
                self.deleted_toast = None;
                return;
            }
            ctx.request_repaint_after(UNDO_TIMEOUT.saturating_sub(deleted_at.elapsed()));
            egui::Area::new(egui::Id::new("floating_undo_toast"))
                .order(egui::Order::Foreground)
                .fixed_pos(anchor)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(palette.toast_bg)
                        .stroke(Stroke::new(1.0_f32, palette.card_border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.set_width(width - 20.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("Deleted \"{}\"", task.title))
                                            .size(11.0)
                                            .color(palette.text_secondary),
                                    )
                                    .truncate(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Undo")
                                                    .size(11.0)
                                                    .strong()
                                                    .color(palette.badge_yellow),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        let _ = self.store.restore_task(&task);
                                        self.deleted_toast = None;
                                        self.reload_data();
                                        ctx.request_repaint();
                                    }
                                });
                            });
                        });
                });
        } else if let Some((msg, shown_at)) = self.status_toast.clone() {
            if shown_at.elapsed() >= STATUS_TIMEOUT {
                self.status_toast = None;
                return;
            }
            ctx.request_repaint_after(STATUS_TIMEOUT.saturating_sub(shown_at.elapsed()));
            egui::Area::new(egui::Id::new("floating_status_toast"))
                .order(egui::Order::Foreground)
                .fixed_pos(anchor)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(palette.toast_bg)
                        .stroke(Stroke::new(1.0_f32, palette.card_border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(msg)
                                    .size(11.0)
                                    .color(palette.text_secondary),
                            );
                        });
                });
        }
    }

    fn render_tasks_column(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let palette = self.palette;
        let fade = self.page_fade;
        let filtered = self.visible_tasks();
        let rpp = self.rows_per_page();
        let start = self.current_page * rpp;
        let end = (start + rpp).min(filtered.len());

        let mut toggle_id = None;
        let mut delete_task_snap: Option<Task> = None;
        let mut cycle_priority: Option<(i64, Priority)> = None;
        let mut move_top_id = None;
        let mut start_edit: Option<(i64, String)> = None;
        let mut commit_edit = false;
        let mut cancel_edit = false;
        let mut reorder_swap: Option<(usize, usize)> = None;
        let mut next_hovered = None;

        let pointer_y = ctx.pointer_interact_pos().map(|p| p.y);
        let mut row_centers: Vec<(usize, i64, f32)> = Vec::new();

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;

            if filtered.is_empty() {
                let (empty_title, empty_sub) = match self.view_filter {
                    ViewFilter::Today => ("All clear", "Hover to click + or press N"),
                    ViewFilter::Pending => ("No pending tasks", "Everything is completed"),
                    ViewFilter::Done => ("None completed yet", "Check off a task to see it here"),
                };
                ui.add_space(40.0);
                ui.label(
                    RichText::new(empty_title)
                        .size(14.0)
                        .color(Self::scale_alpha(palette.text_primary, 0.9)),
                );
                ui.label(
                    RichText::new(empty_sub)
                        .size(11.0)
                        .color(palette.text_secondary),
                );
                return;
            }

            let visible_count = end - start;
            for (offset, task) in filtered[start..end].iter().enumerate() {
                let global_idx = start + offset;
                let is_last = offset + 1 == visible_count;
                let is_hovered = self.hovered_task_id == Some(task.id);
                let is_editing = self.editing_task_id == Some(task.id);
                let is_dragging = self.dragging_task_id == Some(task.id);
                let fill_t = self
                    .check_anims
                    .get(&task.id)
                    .copied()
                    .unwrap_or(if task.completed { 1.0 } else { 0.0 });

                let row_bg = if is_dragging {
                    palette.surface_active
                } else if is_hovered || is_editing {
                    palette.surface_hover
                } else {
                    Color32::TRANSPARENT
                };

                let frame_resp = egui::Frame::new()
                    .fill(row_bg)
                    .corner_radius(CornerRadius::same(ROW_RADIUS))
                    .inner_margin(Margin::symmetric(6, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;

                            // 17px crisp checkbox aligned on the single-line row.
                            if circular_checkbox(ui, palette, fill_t, fade).clicked() {
                                toggle_id = Some(task.id);
                            }

                            // Keep right_w CONSTANT between hovered and unhovered states so hovering
                            // never widens `title_w`, never reflows 2-line titles into 1 line, and
                            // never shifts rows underneath the cursor (prevents flicker/blur overlap).
                            let time_text = Self::format_task_time(task);
                            let est = (time_text.len() as f32 * 5.8).max(46.0);
                            let prio_extra = if !task.completed && task.priority != Priority::None {
                                9.0
                            } else {
                                0.0
                            };
                            let right_w = est + prio_extra;
                            let title_w = (ui.available_width() - right_w - 6.0).max(80.0);

                            if is_editing {
                                let edit_id = egui::Id::new(INLINE_EDIT_ID);
                                let resp = ui.add_sized(
                                    [title_w, 18.0],
                                    TextEdit::singleline(&mut self.editing_title)
                                        .id(edit_id)
                                        .frame(false)
                                        .font(FontId::proportional(13.0))
                                        .text_color(palette.text_primary),
                                );
                                if self.focus_inline_edit {
                                    resp.request_focus();
                                    self.focus_inline_edit = false;
                                }
                                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                                    cancel_edit = true;
                                } else if ctx.input(|i| i.key_pressed(Key::Enter))
                                    || resp.lost_focus()
                                {
                                    commit_edit = true;
                                }
                            } else {
                                let base_color = if task.completed {
                                    palette.text_done
                                } else {
                                    palette.text_primary
                                };
                                let color = Self::scale_alpha(base_color, fade);
                                let mut job = egui::text::LayoutJob::default();
                                job.append(
                                    &task.title,
                                    0.0,
                                    egui::TextFormat {
                                        font_id: FontId::proportional(13.0),
                                        color,
                                        strikethrough: if task.completed {
                                            Stroke::new(1.0_f32, color)
                                        } else {
                                            Stroke::NONE
                                        },
                                        ..Default::default()
                                    },
                                );
                                job.wrap.max_width = title_w;
                                job.wrap.max_rows = 2;
                                job.wrap.break_anywhere = false;

                                let galley = ui.fonts(|f| f.layout_job(job));
                                let text_h = galley.size().y.max(18.0);
                                let lbl = ui
                                    .allocate_ui_with_layout(
                                        egui::vec2(title_w, text_h),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(galley)
                                                    .sense(Sense::click()),
                                            )
                                        },
                                    )
                                    .inner;
                                if lbl.double_clicked() {
                                    start_edit = Some((task.id, task.title.clone()));
                                }
                                lbl.context_menu(|ui| {
                                    if ui.button("Edit").clicked() {
                                        start_edit = Some((task.id, task.title.clone()));
                                        ui.close_menu();
                                    }
                                    if !task.completed {
                                        if ui
                                            .button(format!(
                                                "Priority: {} → {}",
                                                task.priority.label(),
                                                task.priority.next().label()
                                            ))
                                            .clicked()
                                        {
                                            cycle_priority =
                                                Some((task.id, task.priority.next()));
                                            ui.close_menu();
                                        }
                                        if ui.button("Move to Top").clicked() {
                                            move_top_id = Some(task.id);
                                            ui.close_menu();
                                        }
                                    }
                                    ui.separator();
                                    if ui.button("Delete").clicked() {
                                        delete_task_snap = Some(task.clone());
                                        ui.close_menu();
                                    }
                                });
                            }

                            // Same-row right-aligned timestamp (or hover delete button).
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if is_hovered && !is_editing {
                                    if delete_icon_button(ui, palette).clicked() {
                                        delete_task_snap = Some(task.clone());
                                    }
                                } else {
                                    ui.label(
                                        RichText::new(time_text)
                                            .size(10.5)
                                            .color(Self::scale_alpha(palette.text_secondary, fade)),
                                    );
                                    if !task.completed {
                                        if let Some(p_color) =
                                            Palette::priority_color(task.priority)
                                        {
                                            let (dot_rect, _) = ui.allocate_exact_size(
                                                egui::vec2(5.0, 12.0),
                                                Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                dot_rect.center(),
                                                2.2,
                                                Self::scale_alpha(p_color, fade),
                                            );
                                        }
                                    }
                                }
                            });
                        });
                    })
                    .response;

                // Faint 1px row divider starting right after the checkbox column.
                if !is_last
                    && !is_hovered
                    && self.hovered_task_id != Some(filtered[global_idx + 1].id)
                {
                    let div_y = frame_resp.rect.bottom();
                    ui.painter().line_segment(
                        [
                            pos2(frame_resp.rect.left() + 32.0, div_y),
                            pos2(frame_resp.rect.right() - 6.0, div_y),
                        ],
                        Stroke::new(1.0_f32, Self::scale_alpha(palette.divider, fade)),
                    );
                }

                // Floating drag grip in the left margin outside the checkbox column.
                if !task.completed && (is_hovered || is_dragging) {
                    let grip_rect = Rect::from_center_size(
                        pos2(frame_resp.rect.left() - 4.0, frame_resp.rect.center().y),
                        egui::vec2(9.0, 20.0),
                    );
                    if drag_handle_at(
                        ui,
                        grip_rect,
                        palette,
                        egui::Id::new(("grip", task.id)),
                        true,
                    )
                    .drag_started()
                    {
                        self.dragging_task_id = Some(task.id);
                        ctx.request_repaint();
                    }
                }

                row_centers.push((global_idx, task.id, frame_resp.rect.center().y));

                // Do not expand vertically (avoids overlapping hover hitboxes between adjacent rows).
                let hover_zone = frame_resp.rect.expand2(egui::vec2(8.0, 0.0));
                if next_hovered.is_none()
                    && ctx
                        .pointer_hover_pos()
                        .map(|p| hover_zone.contains(p))
                        .unwrap_or(false)
                {
                    next_hovered = Some(task.id);
                }
            }

            // Faint inline "+ Add task" affordance below current items.
            if !self.adding && ui.available_height() >= 22.0 {
                ui.add_space(4.0);
                let add_resp = egui::Frame::new()
                    .corner_radius(CornerRadius::same(ROW_RADIUS))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let hint_col = Self::scale_alpha(palette.text_secondary, 0.72);
                            let btn = ui.add(
                                egui::Button::new(
                                    RichText::new("+ Add task").size(12.0).color(hint_col),
                                )
                                .frame(false),
                            );
                            if btn.clicked() {
                                self.adding = true;
                                self.focus_quick_add = true;
                                ctx.request_repaint();
                            }
                        });
                    })
                    .response;
                let _ = add_resp;
            }
        });

        if let Some(drag_id) = self.dragging_task_id {
            if let Some(py) = pointer_y {
                if let Some((from_vis, from_id, _)) =
                    row_centers.iter().find(|(_, id, _)| *id == drag_id)
                {
                    if let Some((to_vis, target_id, _)) = row_centers
                        .iter()
                        .min_by(|a, b| (a.2 - py).abs().total_cmp(&(b.2 - py).abs()))
                    {
                        if *from_vis != *to_vis && *target_id != drag_id {
                            if let (Some(from_real), Some(to_real)) = (
                                self.tasks.iter().position(|t| t.id == *from_id),
                                self.tasks.iter().position(|t| t.id == *target_id),
                            ) {
                                if !self.tasks[to_real].completed {
                                    reorder_swap = Some((from_real, to_real));
                                }
                            }
                        }
                    }
                }
            }
            if !ctx.input(|i| i.pointer.any_down()) {
                self.dragging_task_id = None;
                let ordered: Vec<i64> = self.tasks.iter().map(|t| t.id).collect();
                let _ = self.store.reorder_tasks(&ordered);
                ctx.request_repaint();
            }
        }

        if next_hovered != self.hovered_task_id {
            self.hovered_task_id = next_hovered;
            ctx.request_repaint();
        }
        if let Some((from, to)) = reorder_swap {
            self.tasks.swap(from, to);
            let ordered: Vec<i64> = self.tasks.iter().map(|t| t.id).collect();
            let _ = self.store.reorder_tasks(&ordered);
            ctx.request_repaint();
        }
        if let Some((id, title)) = start_edit {
            self.editing_task_id = Some(id);
            self.editing_title = title;
            self.focus_inline_edit = true;
            ctx.request_repaint();
        }
        if cancel_edit {
            self.editing_task_id = None;
            self.editing_title.clear();
            ctx.request_repaint();
        } else if commit_edit {
            self.commit_inline_edit(ctx);
        }
        if let Some(id) = toggle_id {
            let _ = self.store.toggle_task(id);
            self.reload_data();
            ctx.request_repaint();
        }
        if let Some((id, next_p)) = cycle_priority {
            let _ = self.store.update_priority(id, next_p);
            self.reload_data();
            ctx.request_repaint();
        }
        if let Some(id) = move_top_id {
            let _ = self.store.move_to_top(id);
            self.current_page = 0;
            self.reload_data();
            ctx.request_repaint();
        }
        if let Some(snap) = delete_task_snap {
            let _ = self.store.delete_task(snap.id);
            self.deleted_toast = Some((snap, Instant::now()));
            self.reload_data();
            ctx.request_repaint();
        }
    }
}

impl eframe::App for TodoWidgetApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if take_hotkey_pressed() {
            self.summon_and_focus_quick_add(ctx);
        }

        self.handle_tray_actions(ctx);
        self.check_midnight_rollover(ctx);
        self.track_window_position(ctx);
        self.advance_animations(ctx);

        if !self.adding
            && self.editing_task_id.is_none()
            && ctx.input(|i| i.key_pressed(Key::N) && !i.modifiers.any())
        {
            self.adding = true;
            self.focus_quick_add = true;
            ctx.request_repaint();
        }

        let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
        if scroll_y.abs() > 8.0 && self.total_pages() > 1 {
            if scroll_y < 0.0 && self.current_page + 1 < self.total_pages() {
                self.switch_page(self.current_page + 1, ctx);
            } else if scroll_y > 0.0 && self.current_page > 0 {
                self.switch_page(self.current_page - 1, ctx);
            }
        }

        if !self.settings.locked && ctx.input(|i| i.pointer.primary_pressed()) {
            if let Some(z) = &self.zorder {
                z.enforce();
            }
        }

        let total_pages = self.total_pages();
        let palette = self.palette;
        let card_rect = ctx.screen_rect().shrink(2.0);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                Self::paint_gradient_card(ui.painter(), card_rect, palette);

                if !self.settings.locked {
                    let bg_drag = ui.interact(
                        card_rect,
                        egui::Id::new("card_bg_drag"),
                        Sense::drag(),
                    );
                    if bg_drag.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }

                let next_hover = ctx
                    .pointer_hover_pos()
                    .map(|p| card_rect.contains(p))
                    .unwrap_or(false);
                if next_hover != self.card_hovered {
                    self.card_hovered = next_hover;
                    ctx.request_repaint();
                }

                let inner = card_rect.shrink2(egui::vec2(18.0, 16.0));
                let left_w = 96.0_f32;
                let divider_gap = 10.0_f32;
                let show_dots = total_pages > 1;
                let dots_w = if show_dots { 10.0_f32 } else { 0.0_f32 };
                let right_gap = if show_dots { 6.0_f32 } else { 0.0_f32 };
                let list_w =
                    (inner.width() - left_w - divider_gap * 2.0 - 1.0 - right_gap - dots_w)
                        .max(100.0);
                let list_h = inner.height();

                let mut inner_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::left_to_right(Align::Min)),
                );
                inner_ui.spacing_mut().item_spacing.x = 0.0;

                // Left summary column.
                self.render_left_summary(&mut inner_ui, ctx);

                // Thin, soft vertical hairline divider matching card top/bottom margins.
                inner_ui.add_space(divider_gap);
                let div_x = inner.left() + left_w + divider_gap;
                ui.painter().line_segment(
                    [pos2(div_x, inner.top()), pos2(div_x, inner.bottom())],
                    Stroke::new(0.9_f32, palette.divider),
                );
                inner_ui.add_space(1.0 + divider_gap);

                // Task list column (single-line rows with up to 2-line wrapping on long titles).
                inner_ui.allocate_ui_with_layout(
                    egui::vec2(list_w, list_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        self.render_tasks_column(ui, ctx);
                    },
                );

                // Hide pagination dots entirely when there is only 1 page.
                if show_dots {
                    inner_ui.add_space(right_gap);
                    let dots_count = total_pages.min(5) as f32;
                    let dots_h = dots_count * 10.0 + (dots_count - 1.0) * 6.0;
                    let dots_top = ((list_h - dots_h) * 0.5).max(0.0);
                    inner_ui.allocate_ui_with_layout(
                        egui::vec2(dots_w, list_h),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.add_space(dots_top);
                            if let Some(new_page) =
                                page_dots(ui, palette, self.current_page, total_pages)
                            {
                                self.switch_page(new_page, ctx);
                            }
                        },
                    );
                }
            });

        self.render_floating_quick_add(ctx, card_rect);
        self.render_floating_toast(ctx, card_rect);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_pending_position();
    }
}
