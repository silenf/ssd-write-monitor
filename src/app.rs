use crate::charts::{self, ChartMode};
use crate::control::{self, TaskState};
use crate::desktop::{Choice, Desktop, WindowState};
use crate::export;
use crate::logs::{self, LogSet};
use crate::metrics::{self, build, fmt_bytes, fmt_rate, split_bytes, AppRow, Dashboard};
use crate::process_icons::ProcessIcons;
use crate::system::{self, DriveInfo};
use crate::theme::{self, alpha, P};
use crate::widgets::{self, badge, segmented, Icon};
use chrono::{Duration as ChronoDuration, Local, NaiveDateTime, Utc};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Order, Pos2, Rect,
    ResizeDirection, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, ViewportCommand,
};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant};

const GIB: f64 = (1u64 << 30) as f64;
const MIB: f64 = (1u64 << 20) as f64;
const SIDEBAR_COLLAPSED: f32 = 76.0;
const TOOLBAR_HEIGHT: f32 = 60.0;
const PAGE_MARGIN: i8 = 24;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Processes,
    Drives,
    FileActivity,
    Snapshots,
}

impl Page {
    const ALL: [Self; 5] = [
        Self::Overview,
        Self::Processes,
        Self::Drives,
        Self::FileActivity,
        Self::Snapshots,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Processes => "Processes",
            Self::Drives => "Drives",
            Self::FileActivity => "File Activity",
            Self::Snapshots => "Snapshots",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Overview => Icon::Home,
            Self::Processes => Icon::Processes,
            Self::Drives => Icon::Drive,
            Self::FileActivity => Icon::Activity,
            Self::Snapshots => Icon::Snapshot,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Processes => "processes",
            Self::Drives => "drives",
            Self::FileActivity => "file-activity",
            Self::Snapshots => "snapshots",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Span {
    QuarterHour,
    Hour,
    SixHours,
    Day,
    Week,
    Custom,
}

impl Span {
    const ALL: [Self; 6] = [
        Self::QuarterHour,
        Self::Hour,
        Self::SixHours,
        Self::Day,
        Self::Week,
        Self::Custom,
    ];

    fn hours(self, custom: u32) -> f64 {
        match self {
            Self::QuarterHour => 0.25,
            Self::Hour => 1.0,
            Self::SixHours => 6.0,
            Self::Day => 24.0,
            Self::Week => 168.0,
            Self::Custom => custom.clamp(1, 168) as f64,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::QuarterHour => "Last 15m",
            Self::Hour => "Last 1h",
            Self::SixHours => "Last 6h",
            Self::Day => "Last 24h",
            Self::Week => "Last 7d",
            Self::Custom => "Custom",
        }
    }

    fn short(self) -> &'static str {
        match self {
            Self::QuarterHour => "15m",
            Self::Hour => "1h",
            Self::SixHours => "6h",
            Self::Day => "24h",
            Self::Week => "7d",
            Self::Custom => "Custom",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::QuarterHour => 0,
            Self::Hour => 1,
            Self::SixHours => 2,
            Self::Day => 3,
            Self::Week => 4,
            Self::Custom => 5,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            0 => Self::QuarterHour,
            1 => Self::Hour,
            2 => Self::SixHours,
            4 => Self::Week,
            5 => Self::Custom,
            _ => Self::Day,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SortCol {
    Process,
    Pid,
    Speed,
    Written,
    Ops,
    Share,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TypeFilter {
    All,
    Services,
    Apps,
    System,
}

impl TypeFilter {
    fn matches(self, category: metrics::Category) -> bool {
        match self {
            Self::All => true,
            Self::Services => matches!(
                category,
                metrics::Category::Service | metrics::Category::Search | metrics::Category::Virtual
            ),
            Self::Apps => matches!(
                category,
                metrics::Category::Browser
                    | metrics::Category::Developer
                    | metrics::Category::Other
            ),
            Self::System => category == metrics::Category::System,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Overlay {
    None,
    Settings,
    Thresholds,
    IgnoreList,
    Help,
}

fn log_directory() -> PathBuf {
    if let Some(dir) = std::env::var_os("SSD_LOG_DIR").filter(|v| !v.is_empty()) {
        return dir.into();
    }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Application Support"));
    base.unwrap_or_default()
        .join("ssd-write-logger")
        .join("logs")
}

fn volume_name(drive: &DriveInfo) -> String {
    #[cfg(windows)]
    return format!("{}:", drive.volume.if_empty("C"));
    #[cfg(target_os = "macos")]
    return drive.volume.if_empty("/");
}

struct SessionStats {
    active_writers: usize,
    bytes: u64,
    avg_rate: f64,
    peak_rate: f64,
    peak_at: Option<NaiveDateTime>,
    daily_gb: Option<f64>,
    started: NaiveDateTime,
}

#[derive(Clone)]
struct Offender {
    name: String,
    rate: f64,
    session_bytes: u64,
    category: metrics::Category,
}

struct SnapshotFile {
    name: String,
    path: PathBuf,
    kind: &'static str,
    size: u64,
    modified: String,
    modified_at: std::time::SystemTime,
}

pub struct DiskWriteApp {
    log_dir: PathBuf,
    desktop: Desktop,
    icons: ProcessIcons,
    page: Page,
    span: Span,
    custom_hours: u32,
    data: Option<LogSet>,
    dash: Dashboard,
    drive: DriveInfo,
    drive_ready: bool,
    drive_rx: Receiver<Option<DriveInfo>>,

    process_filter: String,
    type_filter: TypeFilter,
    sort_col: SortCol,
    sort_desc: bool,
    row_limit: usize,
    focus_process: Option<String>,

    task_state: TaskState,
    command_pending: bool,
    capture: control::Capture,

    data_tx: Sender<Result<LogSet, String>>,
    data_rx: Receiver<Result<LogSet, String>>,
    loading_started: Option<Instant>,

    interval_sec: u32,
    auto_refresh: bool,
    spike_alerts: bool,
    last_load: Instant,
    last_refresh: String,
    error: Option<String>,

    alert_limit_gb: f64,
    overlay: Overlay,
    ignore_list: BTreeSet<String>,
    ignore_draft: String,
    stats_floor: Option<NaiveDateTime>,
    session_started: NaiveDateTime,
    sidebar_collapsed: bool,
    chart_mode: ChartMode,
    log_scale: bool,
    toast: Option<(String, Instant)>,
    grain: Option<egui::TextureHandle>,
    screenshot_path: Option<String>,
    screenshot_frames: u32,
    screenshot_requested: bool,
}

impl DiskWriteApp {
    pub fn new(desktop: Desktop) -> Self {
        let log_dir = log_directory();
        let (drive_tx, drive_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = drive_tx.send(system::query());
        });
        let (data_tx, data_rx) = mpsc::channel();

        let mut app = Self {
            capture: control::Capture::new(log_dir.clone()),
            desktop,
            icons: ProcessIcons::default(),
            log_dir,
            page: Page::Overview,
            span: Span::Hour,
            custom_hours: 24,
            data: None,
            dash: Dashboard::default(),
            drive: DriveInfo::default(),
            drive_ready: false,
            drive_rx,
            process_filter: String::new(),
            type_filter: TypeFilter::All,
            sort_col: SortCol::Written,
            sort_desc: true,
            row_limit: 25,
            focus_process: None,
            task_state: TaskState::Stopped,
            command_pending: false,
            data_tx,
            data_rx,
            loading_started: None,
            interval_sec: 10,
            auto_refresh: true,
            spike_alerts: true,
            last_load: Instant::now(),
            last_refresh: "—".to_owned(),
            error: None,
            alert_limit_gb: 2.0,
            overlay: Overlay::None,
            ignore_list: BTreeSet::new(),
            ignore_draft: String::new(),
            stats_floor: None,
            session_started: Local::now().naive_local(),
            sidebar_collapsed: false,
            chart_mode: ChartMode::Rate,
            log_scale: false,
            toast: None,
            grain: None,
            screenshot_path: std::env::var("DISK_WRITE_SCREENSHOT_PATH")
                .ok()
                .filter(|s| !s.is_empty()),
            screenshot_frames: 0,
            screenshot_requested: false,
        };
        app.request_refresh();
        app
    }

    fn span_hours(&self) -> f64 {
        self.span.hours(self.custom_hours)
    }

    fn refresh_secs(&self) -> u64 {
        if self.span_hours() <= 6.0 {
            5
        } else {
            30
        }
    }

    fn request_refresh(&mut self) {
        if self.loading_started.is_some() {
            return;
        }
        let since =
            Utc::now().naive_utc() - ChronoDuration::seconds((self.span_hours() * 3600.0) as i64);
        let dir = self.log_dir.clone();
        let tx = self.data_tx.clone();
        self.loading_started = Some(Instant::now());
        std::thread::spawn(move || {
            let result = if matches!(dir.try_exists(), Ok(false)) {
                Ok(LogSet::default())
            } else {
                logs::load_logs(&dir, since).map_err(|e| e.to_string())
            };
            let _ = tx.send(result);
        });
    }

    fn drain_refresh(&mut self, ctx: &egui::Context) {
        loop {
            match self.data_rx.try_recv() {
                Ok(Ok(data)) => {
                    self.dash = build(&data);
                    self.icons.refresh(ctx, &data);
                    self.data = Some(data);
                    self.error = None;
                    self.loading_started = None;
                    self.last_load = Instant::now();
                    self.last_refresh = Local::now().format("%H:%M:%S").to_string();
                }
                Ok(Err(message)) => {
                    self.error = Some(message);
                    self.loading_started = None;
                    self.last_load = Instant::now();
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    fn toggle_logger(&mut self) {
        if self.command_pending {
            return;
        }
        self.command_pending = self.capture.toggle(self.task_state, self.interval_sec);
        if !self.command_pending {
            self.notify("Capture is unavailable. Restart SSD Monitor.");
        }
    }

    fn drain_control(&mut self) {
        loop {
            match self.capture.events.try_recv() {
                Ok(Ok(state)) => {
                    self.command_pending = false;
                    self.task_state = state;
                    self.notify(match state {
                        TaskState::Running => "Capture started",
                        TaskState::Stopped => "Capture paused",
                    });
                    self.request_refresh();
                }
                Ok(Err(error)) => {
                    self.command_pending = false;
                    self.task_state = TaskState::Stopped;
                    self.notify(format!("Capture stopped: {error}"));
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.command_pending = false;
                    self.task_state = TaskState::Stopped;
                    break;
                }
            }
        }
    }

    fn poll_drive(&mut self) {
        if self.drive_ready {
            return;
        }
        match self.drive_rx.try_recv() {
            Ok(info) => {
                if let Some(info) = info {
                    self.drive = info;
                }
                self.drive_ready = true;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => self.drive_ready = true,
        }
    }

    fn notify(&mut self, message: impl Into<String>) {
        self.toast = Some((message.into(), Instant::now()));
    }

    fn status(&self) -> (&'static str, Color32) {
        if self.command_pending {
            return match self.task_state {
                TaskState::Stopped => ("Starting", P.warning),
                TaskState::Running => ("Pausing", P.muted),
            };
        }
        let stale = self
            .dash
            .summary
            .latest_ts
            .map(|ts| {
                (Local::now().naive_local() - ts).num_seconds()
                    > i64::from(self.interval_sec * 2).max(120)
            })
            .unwrap_or(true);
        match self.task_state {
            TaskState::Running if !stale => ("Live", P.sage),
            TaskState::Running => ("Waiting", P.warning),
            TaskState::Stopped => ("Paused", P.muted),
        }
    }

    fn drive_label(&self) -> String {
        #[cfg(target_os = "macos")]
        return "System drive".to_owned();
        #[cfg(windows)]
        {
            let short = self.drive.short_disk().replace(" #", "");
            format!("{short} ({})", volume_name(&self.drive))
        }
    }

    fn updated_text(&self) -> String {
        let secs = self.last_load.elapsed().as_secs();
        if secs < 2 {
            "Updated just now".to_owned()
        } else if secs < 60 {
            format!("Updated {secs}s ago")
        } else {
            format!("Updated {}m ago", secs / 60)
        }
    }

    fn session_start(&self) -> NaiveDateTime {
        self.stats_floor
            .or_else(|| self.dash.points.first().map(|p| p.ts_local))
            .unwrap_or(self.session_started)
    }

    fn active_writer_count(&self) -> usize {
        if let Some(data) = &self.data {
            if let Some(sample) = data.samples.iter().rev().find(|s| !s.proc_rows.is_empty()) {
                let mut names = BTreeSet::new();
                for row in &sample.proc_rows {
                    if row.bytes > 0 {
                        names.insert(row.name.as_str());
                    }
                }
                if !names.is_empty() {
                    return names.len();
                }
            }
        }
        self.dash.apps.iter().filter(|a| a.bytes > 0).count()
    }

    fn session_stats(&self) -> SessionStats {
        let now = Local::now().naive_local();
        let started = self.session_start();
        let elapsed_hours = ((now - started).num_seconds().max(1) as f64 / 3600.0).max(0.01);
        let (bytes, peak_rate, peak_at) = if let Some(floor) = self.stats_floor {
            let mut total = 0u64;
            let mut peak = 0.0f64;
            let mut at = None;
            for point in self.dash.points.iter().filter(|p| p.ts_local >= floor) {
                total += point.physical_bytes;
                if point.physical > peak {
                    peak = point.physical;
                    at = Some(point.ts_local);
                }
            }
            (total, peak, at)
        } else {
            (
                self.dash.summary.disk_total,
                self.dash.summary.peak_rate,
                self.dash.summary.peak_at,
            )
        };
        let daily_gb = if self.stats_floor.is_none() {
            self.dash.summary.gb_per_day
        } else if elapsed_hours >= 0.5 {
            Some(bytes as f64 / GIB / elapsed_hours * 24.0)
        } else {
            None
        };
        SessionStats {
            active_writers: self.active_writer_count(),
            bytes,
            avg_rate: bytes as f64 / (elapsed_hours * 3600.0),
            peak_rate,
            peak_at,
            daily_gb,
            started,
        }
    }

    fn reset_stats(&mut self) {
        let now = Local::now().naive_local();
        self.stats_floor = Some(now);
        self.session_started = now;
        self.notify("Session stats reset");
    }

    fn apps_view(&self) -> Vec<AppRow> {
        let needle = self.process_filter.trim().to_lowercase();
        let mut apps: Vec<AppRow> = self
            .dash
            .apps
            .iter()
            .filter(|a| !self.ignore_list.contains(&a.name))
            .filter(|a| self.type_filter.matches(a.category))
            .filter(|a| {
                needle.is_empty()
                    || a.name.to_lowercase().contains(&needle)
                    || a.category.label().to_lowercase().contains(&needle)
                    || a.top_pid.to_string().contains(&needle)
            })
            .cloned()
            .collect();
        apps.sort_by(|a, b| {
            let ord = match self.sort_col {
                SortCol::Process => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                SortCol::Pid => a.top_pid.cmp(&b.top_pid),
                SortCol::Speed => a
                    .avg_rate
                    .partial_cmp(&b.avg_rate)
                    .unwrap_or(std::cmp::Ordering::Equal),
                SortCol::Written => a.bytes.cmp(&b.bytes),
                SortCol::Ops => a
                    .write_ops
                    .partial_cmp(&b.write_ops)
                    .unwrap_or(std::cmp::Ordering::Equal),
                SortCol::Share => a
                    .share_pct
                    .partial_cmp(&b.share_pct)
                    .unwrap_or(std::cmp::Ordering::Equal),
            };
            if self.sort_desc {
                ord.reverse()
            } else {
                ord
            }
        });
        apps
    }

    fn top_offenders(&self) -> Vec<Offender> {
        let session: HashMap<&str, u64> = self
            .dash
            .apps
            .iter()
            .filter(|a| !self.ignore_list.contains(&a.name))
            .map(|a| (a.name.as_str(), a.bytes))
            .collect();
        let mut live: HashMap<String, (f64, u32, metrics::Category)> = HashMap::new();
        if let Some(data) = &self.data {
            if let Some(sample) = data.samples.iter().rev().find(|s| !s.proc_rows.is_empty()) {
                let interval = sample.interval_sec.max(0.001);
                for row in &sample.proc_rows {
                    if self.ignore_list.contains(&row.name) {
                        continue;
                    }
                    let entry = live.entry(row.name.clone()).or_insert((
                        0.0,
                        row.pid,
                        metrics::classify(&row.name, ""),
                    ));
                    entry.0 += row.bytes as f64 / interval;
                }
            }
        }
        let mut rows: Vec<Offender> = if live.is_empty() {
            self.dash
                .apps
                .iter()
                .filter(|a| !self.ignore_list.contains(&a.name))
                .take(4)
                .map(|a| Offender {
                    name: a.name.clone(),
                    rate: a.avg_rate,
                    session_bytes: a.bytes,
                    category: a.category,
                })
                .collect()
        } else {
            let mut items: Vec<Offender> = live
                .into_iter()
                .map(|(name, (rate, _pid, category))| Offender {
                    session_bytes: session.get(name.as_str()).copied().unwrap_or(0),
                    name,
                    rate,
                    category,
                })
                .collect();
            items.sort_by(|a, b| {
                b.rate
                    .partial_cmp(&a.rate)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            items.into_iter().take(4).collect()
        };
        rows.retain(|r| r.rate > 0.0 || r.session_bytes > 0);
        rows
    }

    fn recent_writes(&self, limit: usize) -> Vec<logs::ProcWrite> {
        let Some(data) = &self.data else {
            return Vec::new();
        };
        let needle = self.process_filter.trim().to_lowercase();
        data.writes
            .iter()
            .rev()
            .filter(|w| !self.ignore_list.contains(&w.name))
            .filter(|w| {
                self.focus_process
                    .as_ref()
                    .map(|name| name.eq_ignore_ascii_case(&w.name))
                    .unwrap_or(true)
            })
            .filter(|w| needle.is_empty() || w.name.to_lowercase().contains(&needle))
            .take(limit)
            .cloned()
            .collect()
    }

    fn write_interval(&self, ts: NaiveDateTime) -> f64 {
        let Some(data) = &self.data else {
            return 1.0;
        };
        data.samples
            .iter()
            .find(|s| s.ts_utc == ts)
            .map(|s| s.interval_sec.max(0.001))
            .unwrap_or(1.0)
    }

    fn command_for(&self, write: &logs::ProcWrite) -> String {
        self.data
            .as_ref()
            .and_then(|data| data.commands.get(&format!("{}|{}", write.pid, write.start)))
            .cloned()
            .unwrap_or_else(|| write.category_line())
    }

    fn snapshot_files(&self) -> Vec<SnapshotFile> {
        let dir = self.log_dir.join("exports");
        let Ok(read) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut files: Vec<SnapshotFile> = read
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                let name = path.file_name()?.to_string_lossy().to_string();
                let kind = if name.ends_with(".html") {
                    "Report"
                } else if name.contains("chart") {
                    "Chart CSV"
                } else {
                    "Log CSV"
                };
                let meta = entry.metadata().ok()?;
                let modified_at = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
                let modified = {
                    let dt: chrono::DateTime<Local> = modified_at.into();
                    dt.format("%b %d, %H:%M").to_string()
                };
                Some(SnapshotFile {
                    name,
                    path,
                    kind,
                    size: meta.len(),
                    modified,
                    modified_at,
                })
            })
            .collect();
        files.sort_by_key(|f| std::cmp::Reverse(f.modified_at));
        files.truncate(40);
        files
    }

    fn take_snapshot(&mut self) {
        let Some(data) = self.data.clone() else {
            self.notify("No log data to snapshot yet.");
            return;
        };
        match export::export_log(&data, &self.log_dir) {
            Ok(path) => {
                let _ = export::export_series(&data, &self.log_dir);
                let _ = export::export_report(&data, &self.log_dir);
                self.notify(format!(
                    "Snapshot saved: {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ));
            }
            Err(e) => self.notify(format!("Snapshot failed: {e}")),
        }
    }

    fn export_log(&mut self) {
        if let Some(data) = &self.data {
            match export::export_log(data, &self.log_dir) {
                Ok(path) => self.notify(format!("Log exported to {}", path.display())),
                Err(e) => self.notify(format!("Export failed: {e}")),
            }
        } else {
            self.notify("No log data to export yet.");
        }
    }

    fn export_report(&mut self) {
        if let Some(data) = &self.data {
            match export::export_report(data, &self.log_dir) {
                Ok(path) => self.notify(format!("Report exported to {}", path.display())),
                Err(e) => self.notify(format!("Export failed: {e}")),
            }
        } else {
            self.notify("No log data to report yet.");
        }
    }
}

// ================= chrome and shell =================

impl DiskWriteApp {
    fn sidebar_width(&self, ctx: &egui::Context) -> f32 {
        if self.sidebar_collapsed {
            SIDEBAR_COLLAPSED
        } else {
            (ctx.screen_rect().width() * 0.189)
                .round()
                .clamp(218.0, 310.0)
        }
    }

    fn paint_environment(&mut self, ctx: &egui::Context) {
        widgets::ambient_backdrop(ctx, self.sidebar_width(ctx), &mut self.grain);
    }

    fn window_frame(&self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            Order::Foreground,
            Id::new("window-frame"),
        ));
        painter.rect_stroke(
            screen,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, alpha(Color32::WHITE, 42)),
            StrokeKind::Inside,
        );
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let width = self.sidebar_width(ctx);
        egui::SidePanel::left("ssd-sidebar")
            .exact_width(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(16, 16)))
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                let right = screen.left() + width;
                let line = Stroke::new(0.8_f32, alpha(Color32::WHITE, 12));
                ui.painter().vline(right, screen.y_range(), line);
                ui.painter()
                    .hline(screen.left()..=right, screen.top() + TOOLBAR_HEIGHT, line);
                ui.spacing_mut().item_spacing.y = 2.0;
                let alert_count = if self.spike_alerts {
                    self.dash
                        .spikes
                        .iter()
                        .filter(|h| h.disk_bytes as f64 / GIB >= self.alert_limit_gb)
                        .count()
                } else {
                    0
                };
                ui.horizontal(|ui| {
                    ui.add_space(if self.sidebar_collapsed { 7.0 } else { 4.0 });
                    ui.image((self.desktop.logo.id(), Vec2::splat(30.0)));
                    if !self.sidebar_collapsed {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new("SSD Monitor")
                                .font(theme::ui(if width < 242.0 { 16.0 } else { 19.0 }))
                                .color(P.text),
                        );
                        if width >= 242.0 {
                            widgets::icon(ui, Icon::ChevronDown, 14.0, P.faint);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let response =
                                widgets::icon_button(ui, Icon::Bell, "Write alerts", P.muted);
                            if alert_count > 0 {
                                let c = response.rect.right_top() + Vec2::new(-7.0, 7.0);
                                ui.painter().circle_filled(c, 4.5, P.sidebar);
                                ui.painter().circle_filled(c, 3.0, P.primary);
                            }
                            if response.clicked() {
                                if alert_count == 0 {
                                    self.notify(format!(
                                        "No write spikes above {:.1} GB/h",
                                        self.alert_limit_gb
                                    ));
                                } else {
                                    self.notify(format!(
                                        "{alert_count} write spike{} above {:.1} GB/h",
                                        if alert_count == 1 { "" } else { "s" },
                                        self.alert_limit_gb
                                    ));
                                }
                            }
                        });
                    }
                });

                ui.add_space(29.0);
                for page in Page::ALL {
                    if sidebar_nav(ui, page, self.page == page, self.sidebar_collapsed) {
                        self.page = page;
                    }
                    ui.add_space(2.0);
                }

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    if sidebar_footer(ui, Icon::Quit, "Quit", None, true, self.sidebar_collapsed) {
                        self.desktop.state = WindowState::Prompt;
                    }
                    if sidebar_footer(
                        ui,
                        Icon::Settings,
                        "Settings",
                        Some(if cfg!(target_os = "macos") {
                            "Cmd ,"
                        } else {
                            "Ctrl ,"
                        }),
                        false,
                        self.sidebar_collapsed,
                    ) {
                        self.overlay = Overlay::Settings;
                    }
                    if sidebar_footer(ui, Icon::Help, "Help", None, false, self.sidebar_collapsed) {
                        self.overlay = Overlay::Help;
                    }
                    if sidebar_footer(
                        ui,
                        Icon::Shield,
                        "SMART Health",
                        None,
                        false,
                        self.sidebar_collapsed,
                    ) {
                        self.page = Page::Drives;
                    }
                    if sidebar_footer(
                        ui,
                        Icon::EyeOff,
                        "Ignore List",
                        None,
                        false,
                        self.sidebar_collapsed,
                    ) {
                        self.overlay = Overlay::IgnoreList;
                    }
                    if sidebar_footer(
                        ui,
                        Icon::Sliders,
                        "Alert Thresholds",
                        None,
                        false,
                        self.sidebar_collapsed,
                    ) {
                        self.overlay = Overlay::Thresholds;
                    }
                    if sidebar_footer(
                        ui,
                        Icon::Export,
                        "Export CSV",
                        None,
                        false,
                        self.sidebar_collapsed,
                    ) {
                        self.export_log();
                    }
                    ui.add_space(6.0);
                    if !self.sidebar_collapsed {
                        ui.spacing_mut().interact_size.y = 16.0;
                        ui.horizontal(|ui| {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("Quick access")
                                    .font(theme::ui(11.5))
                                    .color(P.faint),
                            );
                        });
                    }
                    ui.add_space(8.0);
                });
            });
    }

    fn utility_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("utility-bar")
            .exact_height(TOOLBAR_HEIGHT)
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(PAGE_MARGIN, 0)))
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    if widgets::icon_button(
                        ui,
                        Icon::Sidebar,
                        if self.sidebar_collapsed {
                            "Expand sidebar"
                        } else {
                            "Collapse sidebar"
                        },
                        P.text,
                    )
                    .clicked()
                    {
                        self.sidebar_collapsed = !self.sidebar_collapsed;
                    }
                    let search_width = (ui.available_width() * 0.266).clamp(235.0, 350.0);
                    widgets::search_field(ui, &mut self.process_filter, "Search…", search_width);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let drive = self.drive_label();
                        let drive_response = drive_pill(ui, &drive);
                        if drive_response.clicked() {
                            self.page = Page::Drives;
                        }
                        if widgets::secondary_button(ui, "Export", Some(Icon::Download)).clicked() {
                            self.export_log();
                        }
                        let (status, color) = self.status();
                        let capture = format!("{status}  ·  {}", self.span.label());
                        capture_pill(ui, &capture, color, self.task_state == TaskState::Running);
                    });
                });
            });
    }

    fn page(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let page_id = self.page.id();
                egui::ScrollArea::vertical()
                    .id_salt(page_id)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin {
                                left: PAGE_MARGIN,
                                right: PAGE_MARGIN,
                                top: 0,
                                bottom: 0,
                            })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add_space(theme::vertical(ui, 8.0, 15.0, 29.0));
                                if let Some(error) = self.error.clone() {
                                    if error_banner(ui, &error) {
                                        self.overlay = Overlay::Settings;
                                    }
                                    ui.add_space(14.0);
                                }
                                match self.page {
                                    Page::Overview => self.overview(ui),
                                    Page::Processes => self.processes_page(ui),
                                    Page::Drives => self.drives_page(ui),
                                    Page::FileActivity => self.file_activity_page(ui),
                                    Page::Snapshots => self.snapshots_page(ui),
                                }
                                ui.add_space(14.0);
                            });
                    });
            });
    }
}

// ================= overview =================

fn overview_padding(ui: &Ui) -> Margin {
    Margin::symmetric(16, theme::vertical(ui, 12.0, 16.0, 16.0) as i8)
}

fn summary_height(ui: &Ui) -> f32 {
    theme::vertical(ui, 140.0, 158.0, 178.0)
}

fn kpi_height(ui: &Ui) -> f32 {
    theme::vertical(ui, 64.0, 78.0, 88.0)
}

impl DiskWriteApp {
    fn overview(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        self.hero(ui);
        ui.add_space(theme::vertical(ui, 12.0, 20.0, 25.0));
        self.offender_grid(ui);
        ui.add_space(theme::vertical(ui, 12.0, 18.0, 18.0));
        self.telemetry_header(ui);
        ui.add_space(theme::vertical(ui, 10.0, 14.0, 19.0));
        let gap = theme::vertical(ui, 12.0, 16.0, 16.0);
        let footer = gap + summary_height(ui) + theme::vertical(ui, 16.0, 16.0, 24.0);
        self.telemetry_card(ui, footer);
        ui.add_space(gap);
        self.bottom_split(ui);
    }

    fn hero(&mut self, ui: &mut Ui) {
        let hour = chrono::Timelike::hour(&Local::now());
        let greeting = if hour < 12 {
            "Good morning!"
        } else if hour < 17 {
            "Good afternoon!"
        } else {
            "Good evening!"
        };
        ui.horizontal(|ui| {
            ui.label(page_title(greeting));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (label, icon) = if self.command_pending {
                    ("Please wait…", Icon::Clock)
                } else if self.task_state == TaskState::Running {
                    ("Pause Capture", Icon::Pause)
                } else {
                    ("Resume Capture", Icon::Play)
                };
                if widgets::primary_button(ui, label, Some(icon))
                    .on_hover_text(
                        "Capture saves write counts and available process command lines locally.",
                    )
                    .clicked()
                {
                    self.toggle_logger();
                }
            });
        });
    }

    fn offender_grid(&mut self, ui: &mut Ui) {
        let offenders = self.top_offenders();
        let width = ui.available_width();
        let shortcuts = [
            (Page::Processes, "See which apps write", "to your SSD"),
            (Page::Drives, "Check capacity and", "SMART health"),
            (Page::FileActivity, "Inspect recent writes", "by process"),
            (Page::Snapshots, "Open saved logs", "and reports"),
        ];
        let columns = if width >= 760.0 {
            4
        } else if width >= 380.0 {
            2
        } else {
            1
        };
        let gap = if width < 950.0 { 10.0 } else { 16.0 };
        let card_w = (width + gap) / columns as f32 - gap;
        for (row, slots) in shortcuts.chunks(columns).enumerate() {
            if row > 0 {
                ui.add_space(gap);
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (col, &(page, detail, sub)) in slots.iter().enumerate() {
                    if let Some(offender) = offenders.get(row * columns + col) {
                        if offender_card(ui, offender, card_w, self.icons.get(&offender.name)) {
                            self.focus_process = Some(offender.name.clone());
                            self.page = Page::FileActivity;
                        }
                    } else if widgets::process_card(ui, page.label(), detail, sub, card_w, None)
                        .clicked()
                    {
                        self.page = page;
                    }
                }
            });
        }
    }

    fn telemetry_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Disk Write Telemetry")
                        .font(theme::ui(16.0))
                        .extra_letter_spacing(-0.35)
                        .color(P.text),
                );
                ui.add_space(5.0);
                ui.spacing_mut().interact_size.y = 16.0;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Session started {}",
                            self.session_start().format("%H:%M")
                        ))
                        .font(theme::ui(12.0))
                        .color(P.muted),
                    );
                    live_dot(
                        ui,
                        Color32::from_rgb(0x87, 0xc4, 0x24),
                        self.task_state == TaskState::Running,
                    );
                    ui.label(
                        RichText::new(self.updated_text())
                            .font(theme::ui(12.0))
                            .color(P.muted),
                    );
                    if self.loading_started.is_some() {
                        ui.label(
                            RichText::new("•  Refreshing")
                                .font(theme::ui(10.5))
                                .color(P.faint),
                        );
                    }
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let range = widgets::period_button(ui, self.span.label());
                widgets::popup(ui, &range, |ui| {
                    for span in Span::ALL {
                        if ui
                            .selectable_label(self.span == span, span.label())
                            .clicked()
                        {
                            self.span = span;
                            if span == Span::Custom {
                                self.overlay = Overlay::Settings;
                            }
                            self.request_refresh();
                        }
                    }
                });
                if widgets::secondary_button(ui, "Reset Stats", Some(Icon::Refresh)).clicked() {
                    self.reset_stats();
                }
            });
        });
    }

    fn telemetry_card(&mut self, ui: &mut Ui, footer: f32) {
        let stats = self.session_stats();
        let mut mode_change = None;
        widgets::glass_panel(ui, overview_padding(ui), |ui| {
            ui.set_width(ui.available_width());
            section_header(
                ui,
                "SSD Write Throughput & Volume",
                "Real-time host writes across monitored processes.",
                |ui| {
                    widgets::options(ui, "Chart options", |ui| {
                        if ui.selectable_label(false, "Refresh data").clicked() {
                            self.request_refresh();
                        }
                        if ui.selectable_label(false, "Export report").clicked() {
                            self.export_report();
                        }
                    });
                    mode_change = segmented(
                        ui,
                        &["Write Rate (MB/s)", "Cumulative (GB)"],
                        if self.chart_mode == ChartMode::Rate {
                            0
                        } else {
                            1
                        },
                        false,
                    );
                },
            );
            ui.add_space(theme::vertical(ui, 6.0, 8.0, 14.0));
            let gap = theme::vertical(ui, 8.0, 10.0, 17.0);
            // Reserve space for both rows below the plot, even at 1080 × 720.
            let chart_height =
                (ui.available_height() - footer - kpi_height(ui) - gap).clamp(156.0, 600.0);
            charts::line_chart(
                ui,
                &self.dash,
                (self.span_hours().round() as i64).max(1),
                self.log_scale,
                self.chart_mode,
                chart_height,
                |name| self.icons.get(name),
            );
            ui.add_space(gap);
            let inner = ui.available_width();
            let daily = self
                .data
                .as_ref()
                .map(metrics::daily_write_metrics)
                .unwrap_or_default();
            let lifespan = metrics::estimate_ssd_lifespan(
                self.drive.wear_percent,
                self.drive.power_on_hours,
                self.drive.total_host_writes_bytes,
                None,
                daily.avg_daily_gb,
            );
            kpi_strip(ui, &stats, &daily, &lifespan, &self.drive, inner);
        });
        if let Some(index) = mode_change {
            self.chart_mode = if index == 0 {
                ChartMode::Rate
            } else {
                ChartMode::Cumulative
            };
        }
    }

    fn bottom_split(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let gap = 16.0;
        if width >= 800.0 {
            ui.spacing_mut().item_spacing.x = gap;
            ui.columns(2, |columns| {
                self.intensity_card(&mut columns[0]);
                self.share_card(&mut columns[1]);
            });
        } else {
            self.intensity_card(ui);
            ui.add_space(gap);
            self.share_card(ui);
        }
    }

    fn intensity_card(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut apps: Vec<AppRow> = self
            .dash
            .apps
            .iter()
            .filter(|a| !self.ignore_list.contains(&a.name))
            .cloned()
            .collect();
        apps.sort_by(|a, b| {
            b.avg_rate
                .partial_cmp(&a.avg_rate)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut normal = 0usize;
        let mut moderate = 0usize;
        let mut heavy = 0usize;
        for app in &apps {
            match intensity_level(app) {
                0 => normal += 1,
                1 => moderate += 1,
                _ => heavy += 1,
            }
        }
        summary_panel(ui, |ui| {
            section_header(
                ui,
                "Processes by Write Intensity",
                "Writers grouped by average speed and share of writes.",
                |ui| {
                    widgets::options(ui, "Process options", |ui| {
                        if ui.selectable_label(false, "View processes").clicked() {
                            self.page = Page::Processes;
                        }
                        if ui.selectable_label(false, "Edit ignore list").clicked() {
                            self.overlay = Overlay::IgnoreList;
                        }
                    });
                },
            );
            ui.add_space(theme::vertical(ui, 6.0, 9.0, 21.0));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(format!("{} writers in the selected period", apps.len()))
                            .font(theme::ui(12.0))
                            .color(P.muted),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        intensity_badge(ui, "Normal", normal, Color32::from_rgb(0xb3, 0xc6, 0x61));
                        intensity_badge(ui, "Moderate", moderate, P.blue);
                        intensity_badge(ui, "Heavy", heavy, Color32::from_rgb(0xe2, 0x75, 0xc7));
                    });
                });
                if let Some((writer, bar)) =
                    charts::mini_bars(ui, &apps, theme::vertical(ui, 68.0, 72.0, 78.0))
                {
                    bar.on_hover_ui(|ui| {
                        ui.horizontal(|ui| {
                            if let Some(id) = self.icons.get(&writer.name) {
                                ui.image((id, Vec2::splat(18.0)));
                            }
                            ui.label(&writer.name);
                        });
                        ui.label(format!(
                            "{} average · {} written",
                            fmt_rate(writer.avg_rate),
                            fmt_bytes(writer.bytes)
                        ));
                    });
                }
            });
        });
    }

    fn share_card(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 8.0;
        let visible: Vec<&AppRow> = self
            .dash
            .apps
            .iter()
            .filter(|a| !self.ignore_list.contains(&a.name))
            .collect();
        let top = visible.first().map(|a| (*a).clone());
        let top_bytes = top.as_ref().map(|a| a.bytes).unwrap_or(0);
        let disk_total = self.dash.summary.disk_total;
        let top_share = if disk_total > 0 {
            100.0 * top_bytes as f64 / disk_total as f64
        } else {
            top.as_ref().map(|a| a.share_pct).unwrap_or(0.0)
        };
        let next_bytes: u64 = visible.iter().skip(1).take(3).map(|a| a.bytes).sum();
        let rest = self
            .dash
            .summary
            .proc_total
            .saturating_sub(top_bytes + next_bytes);
        let unattributed = disk_total.saturating_sub(self.dash.summary.proc_total);
        let values = [
            top_bytes as f64,
            next_bytes as f64,
            rest as f64,
            unattributed as f64,
        ];
        summary_panel(ui, |ui| {
            section_header(
                ui,
                "Top Writer Share",
                "Share of total SSD writes from the leading process.",
                |ui| {
                    widgets::options(ui, "Writer options", |ui| {
                        if let Some(app) = &top {
                            if ui.selectable_label(false, "View writer activity").clicked() {
                                self.focus_process = Some(app.name.clone());
                                self.page = Page::FileActivity;
                            }
                        }
                        if ui.selectable_label(false, "View processes").clicked() {
                            self.page = Page::Processes;
                        }
                    });
                },
            );
            ui.add_space(theme::vertical(ui, 6.0, 9.0, 21.0));
            ui.horizontal(|ui| {
                let name = top
                    .as_ref()
                    .map(|a| a.name.as_str())
                    .unwrap_or("No writer yet");
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - 96.0);
                    ui.spacing_mut().interact_size.y = 16.0;
                    ui.horizontal(|ui| {
                        if let Some(id) = self.icons.get(name) {
                            ui.image((id, Vec2::splat(16.0)));
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(name).font(theme::ui(12.0)).color(P.muted),
                            )
                            .truncate(),
                        )
                        .on_hover_text(name);
                    });
                    let gap = theme::vertical(ui, 3.0, 5.0, 6.0);
                    ui.add_space(gap);
                    ui.label(
                        RichText::new(format!("{top_share:.1}%"))
                            .font(theme::ui(23.0))
                            .color(P.text),
                    );
                    ui.add_space(gap);
                    ui.label(
                        RichText::new(format!(
                            "{} of {} host writes",
                            fmt_bytes(top_bytes),
                            fmt_bytes(disk_total)
                        ))
                        .font(theme::ui(12.0))
                        .color(theme::tint(P.muted, 0.65)),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size = theme::vertical(ui, 68.0, 78.0, 80.0);
                    charts::donut_segments(ui, &values, size).on_hover_text(format!(
                        "Top process: {}\nNext 3: {}\nOther processes: {}\nUnattributed: {}",
                        fmt_bytes(top_bytes),
                        fmt_bytes(next_bytes),
                        fmt_bytes(rest),
                        fmt_bytes(unattributed)
                    ));
                });
            });
        });
    }
}

fn summary_panel(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    let padding = overview_padding(ui);
    theme::sub_frame()
        .fill(P.card)
        .stroke(Stroke::NONE)
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(summary_height(ui) - padding.sum().y);
            contents(ui);
        });
}

fn section_header(ui: &mut Ui, title: &str, subtitle: &str, actions: impl FnOnce(&mut Ui)) {
    let extra = theme::vertical(ui, 0.0, 0.0, 2.0);
    ui.add_space(extra);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                    .font(theme::ui(16.0))
                    .extra_letter_spacing(-0.35)
                    .color(P.text),
            );
            ui.add_space(5.0 + extra);
            ui.label(RichText::new(subtitle).font(theme::ui(12.0)).color(P.muted));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), actions);
    });
}

// ================= processes =================

impl DiskWriteApp {
    fn processes_page(&mut self, ui: &mut Ui) {
        page_heading(
            ui,
            "Processes",
            "Sortable per-app write telemetry for the selected capture window.",
            |ui| {
                if widgets::secondary_button(ui, "Export Report", Some(Icon::Download)).clicked() {
                    self.export_report();
                }
            },
        );
        ui.add_space(18.0);
        self.process_table(ui);
    }

    fn process_table(&mut self, ui: &mut Ui) {
        let rows = self.apps_view();
        let shown = rows.len().min(self.row_limit.max(1));
        let mut type_change = None;
        let mut sort_change = None;
        let mut refresh = false;
        let mut selected: Option<String> = None;
        table_panel(ui, |ui| {
            Frame::NONE
                .inner_margin(Margin::symmetric(18, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let labels = [
                            format!("All ({})", self.dash.counts.all),
                            format!("Services ({})", self.dash.counts.services),
                            format!("Apps ({})", self.dash.counts.apps),
                            format!("System ({})", self.dash.counts.system),
                        ];
                        let refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
                        let active = match self.type_filter {
                            TypeFilter::All => 0,
                            TypeFilter::Services => 1,
                            TypeFilter::Apps => 2,
                            TypeFilter::System => 3,
                        };
                        if let Some(index) = segmented(ui, &refs, active, false) {
                            type_change = Some(index);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(ui, Icon::Refresh, "Refresh", P.muted).clicked()
                            {
                                refresh = true;
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{} writers  •  {}",
                                    rows.len(),
                                    self.updated_text()
                                ))
                                .font(theme::ui(12.0))
                                .color(theme::tint(P.muted, 0.6)),
                            );
                        });
                    });
                });
            let table_w = ui.available_width().max(760.0);
            egui::ScrollArea::horizontal()
                .id_salt("process-table-h")
                .show(ui, |ui| {
                    ui.set_width(table_w);
                    let cols = process_columns(table_w);
                    process_header(
                        ui,
                        table_w,
                        &cols,
                        self.sort_col,
                        self.sort_desc,
                        &mut sort_change,
                    );
                    for app in rows.iter().take(shown) {
                        if process_row(ui, app, table_w, &cols, self.icons.get(&app.name)) {
                            selected = Some(app.name.clone());
                        }
                    }
                    if rows.is_empty() {
                        ui.add_space(28.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("No processes match the current filter.")
                                    .font(theme::ui(12.0))
                                    .color(P.faint),
                            );
                        });
                        ui.add_space(28.0);
                    }
                });
            table_footer(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Showing {} of {} active processes",
                            shown,
                            rows.len()
                        ))
                        .font(theme::ui(11.5))
                        .color(P.muted),
                    );
                    ui.label(
                        RichText::new("•  ops estimated at 32 KiB per write")
                            .font(theme::ui(11.5))
                            .color(P.muted),
                    );
                    if rows.len() > shown && widgets::link(ui, "Show 25 more", None).clicked() {
                        self.row_limit += 25;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (status, color) = self.status();
                        live_dot(ui, color, self.task_state == TaskState::Running);
                        ui.label(
                            RichText::new(format!(
                                "{status}  •  {} samples",
                                self.dash.summary.sample_count
                            ))
                            .font(theme::ui(11.5))
                            .color(P.muted),
                        );
                    });
                });
            });
        });
        if let Some(index) = type_change {
            self.type_filter = match index {
                1 => TypeFilter::Services,
                2 => TypeFilter::Apps,
                3 => TypeFilter::System,
                _ => TypeFilter::All,
            };
        }
        if let Some((col, desc)) = sort_change {
            self.sort_col = col;
            self.sort_desc = desc;
        }
        if refresh {
            self.request_refresh();
        }
        if let Some(name) = selected {
            self.focus_process = Some(name);
            self.page = Page::FileActivity;
        }
    }
}

// ================= drives =================

impl DiskWriteApp {
    fn drives_page(&mut self, ui: &mut Ui) {
        page_heading(
            ui,
            "Drives",
            "Volume capacity, endurance counters, and write pressure for the monitored SSD.",
            |ui| {
                if widgets::secondary_button(ui, "SMART Health", Some(Icon::Shield)).clicked() {
                    self.notify(if self.drive.smart_available {
                        "SMART counters are available on this volume."
                    } else if self.drive.admin_needed_for_smart {
                        "Try running SSD Monitor as administrator to read SMART counters."
                    } else {
                        "SMART counters are unavailable on this system."
                    });
                }
            },
        );
        ui.add_space(18.0);
        let drive = self.drive.clone();
        let summary = self.session_stats();
        let cards = [
            DriveStat {
                label: "Target drive",
                value: if drive.model.is_empty() {
                    if self.drive_ready {
                        "Unavailable"
                    } else {
                        "Scanning…"
                    }
                    .to_owned()
                } else {
                    drive.model.clone()
                },
                unit: "",
                sub: format!(
                    "{}  •  {}  •  {}",
                    drive.media.if_empty("Unknown media"),
                    volume_name(&drive),
                    if drive.smart_available {
                        "SMART available"
                    } else {
                        "SMART unavailable"
                    }
                ),
                accent: P.primary,
            },
            DriveStat {
                label: "Capacity used",
                value: format!("{:.1}%", drive.used_percent()),
                unit: "",
                sub: format!(
                    "{} free of {}",
                    fmt_bytes(drive.free_bytes),
                    fmt_bytes(drive.total_bytes)
                ),
                accent: P.blue,
            },
            DriveStat {
                label: "Endurance",
                value: drive
                    .wear_percent
                    .map(|w| format!("{w:.1}%"))
                    .unwrap_or_else(|| "—".to_owned()),
                unit: "wear",
                sub: drive
                    .remaining_years()
                    .map(|y| format!("~{y:.1} years remaining"))
                    .unwrap_or_else(|| "Not enough counters".to_owned()),
                accent: P.sage,
            },
        ];
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.columns(3, |columns| {
            for (column, card) in columns.iter_mut().zip(&cards) {
                stat_card(
                    column,
                    card.label,
                    &card.value,
                    card.unit,
                    &card.sub,
                    Some(card.accent),
                );
            }
        });
        ui.add_space(16.0);
        widgets::glass_panel(ui, Margin::same(16), |ui| {
            ui.set_width(ui.available_width());
            section_header(
                ui,
                "Volume & SMART Detail",
                "Counters reported by the operating system for this volume.",
                |ui| {
                    badge(
                        ui,
                        drive.health_label(),
                        if drive.health_label() == "Healthy" {
                            P.sage
                        } else {
                            P.warning
                        },
                    );
                },
            );
            ui.add_space(16.0);
            let details = [
                ("Volume", volume_name(&drive)),
                ("Disk number", drive.disk_no.if_empty("—")),
                ("Media", drive.media.if_empty("Unknown")),
                (
                    "Temperature",
                    drive
                        .temperature_c
                        .map(|t| format!("{t:.0} °C"))
                        .unwrap_or_else(|| "—".to_owned()),
                ),
                (
                    "Power-on hours",
                    drive
                        .power_on_hours
                        .map(|h| format!("{h:.0} h"))
                        .unwrap_or_else(|| "—".to_owned()),
                ),
                ("Session writes", fmt_bytes(summary.bytes)),
            ];
            ui.columns(3, |cols| {
                for (index, (label, value)) in details.iter().enumerate() {
                    let col = &mut cols[index % 3];
                    col.label(
                        RichText::new(*label)
                            .font(theme::ui(12.0))
                            .color(theme::tint(P.muted, 0.8)),
                    );
                    col.add_space(4.0);
                    col.label(RichText::new(value).font(theme::ui(16.0)).color(P.text));
                    col.add_space(16.0);
                }
            });
            ui.add_space(6.0);
            let bar = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 7.0));
            ui.advance_cursor_after_rect(bar);
            ui.painter().rect_filled(bar, CornerRadius::same(4), P.high);
            let used = (drive.used_percent() / 100.0).clamp(0.0, 1.0) as f32;
            if used > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_size(bar.min, Vec2::new(bar.width() * used, bar.height())),
                    CornerRadius::same(4),
                    P.primary,
                );
            }
        });

        ui.add_space(18.0);
        self.spike_card(ui);
    }

    fn spike_card(&mut self, ui: &mut Ui) {
        let mut spikes = self.dash.spikes.clone();
        spikes.sort_by_key(|h| h.hour_local);
        widgets::glass_panel(ui, Margin::same(16), |ui| {
            ui.set_width(ui.available_width());
            section_header(
                ui,
                "Hourly Write Spikes",
                "Physical writes per hour in the selected period.",
                |ui| {
                    badge(
                        ui,
                        &format!("Alert at {:.1} GB/h", self.alert_limit_gb),
                        P.crimson,
                    );
                },
            );
            ui.add_space(14.0);
            charts::spike_chart(
                ui,
                &spikes,
                self.alert_limit_gb,
                (ui.available_height() - 16.0).clamp(120.0, 320.0),
            );
        });
    }
}

// ================= file activity =================

impl DiskWriteApp {
    fn file_activity_page(&mut self, ui: &mut Ui) {
        page_heading(
            ui,
            "File Activity",
            "Recent per-process write events captured by the logger.",
            |ui| {
                if self.focus_process.is_some()
                    && widgets::secondary_button(ui, "Clear filter", Some(Icon::Close)).clicked()
                {
                    self.focus_process = None;
                }
                if widgets::primary_button(ui, "Take Snapshot", Some(Icon::Plus)).clicked() {
                    self.take_snapshot();
                }
            },
        );
        if let Some(name) = self.focus_process.clone() {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Focused process")
                        .font(theme::ui(12.0))
                        .color(P.muted),
                );
                if let Some(id) = self.icons.get(&name) {
                    ui.image((id, Vec2::splat(18.0)));
                }
                badge(ui, &charts::ellipsize(&name, 48), P.primary);
                if widgets::link(ui, "Show all activity", None).clicked() {
                    self.focus_process = None;
                }
            });
        }
        ui.add_space(18.0);
        let writes = self.recent_writes(120);
        let unique: BTreeSet<&str> = writes.iter().map(|w| w.name.as_str()).collect();
        let largest = writes.iter().map(|w| w.bytes).max().unwrap_or(0);
        let summary = [
            (
                "Write events",
                format!("{}", writes.len()),
                "recent samples",
            ),
            (
                "Unique processes",
                format!("{}", unique.len()),
                "writers observed",
            ),
            ("Largest write", fmt_bytes(largest), "single interval"),
        ];
        ui.spacing_mut().item_spacing.x = 16.0;
        ui.columns(3, |columns| {
            for (column, (label, value, sub)) in columns.iter_mut().zip(summary) {
                stat_card(column, label, &value, "", sub, None);
            }
        });
        ui.add_space(16.0);
        self.activity_table(ui, &writes);
    }

    fn activity_table(&mut self, ui: &mut Ui, writes: &[logs::ProcWrite]) {
        table_panel(ui, |ui| {
            let table_w = ui.available_width().max(760.0);
            egui::ScrollArea::horizontal()
                .id_salt("activity-table-h")
                .show(ui, |ui| {
                    ui.set_width(table_w);
                    activity_header(ui, table_w);
                    for (index, write) in writes.iter().enumerate() {
                        activity_row(
                            ui,
                            write,
                            table_w,
                            index,
                            self.write_interval(write.ts_utc),
                            &self.command_for(write),
                            self.icons.for_write(write),
                        );
                    }
                    if writes.is_empty() {
                        ui.add_space(28.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("No write events in this window.")
                                    .font(theme::ui(12.0))
                                    .color(P.faint),
                            );
                        });
                        ui.add_space(28.0);
                    }
                });
            table_footer(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(
                            "Paths are shown from captured command lines when available.",
                        )
                        .font(theme::ui(11.5))
                        .color(P.muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} events  •  {}",
                                writes.len(),
                                self.updated_text()
                            ))
                            .font(theme::ui(11.5))
                            .color(P.muted),
                        );
                    });
                });
            });
        });
    }
}

// ================= snapshots =================

impl DiskWriteApp {
    fn snapshots_page(&mut self, ui: &mut Ui) {
        page_heading(
            ui,
            "Snapshots",
            "Saved log bundles, chart extracts, and HTML reports.",
            |ui| {
                if widgets::secondary_button(ui, "Open folder", Some(Icon::Export)).clicked() {
                    open_path(&self.log_dir.join("exports"));
                }
                if widgets::primary_button(ui, "Create Snapshot", Some(Icon::Plus)).clicked() {
                    self.take_snapshot();
                }
            },
        );
        ui.add_space(18.0);
        let files = self.snapshot_files();
        table_panel(ui, |ui| {
            snapshot_header(ui);
            for (index, file) in files.iter().enumerate() {
                if snapshot_row(ui, file, index) {
                    open_path(&file.path);
                }
            }
            if files.is_empty() {
                ui.add_space(42.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("No snapshots yet")
                            .font(theme::ui(16.0))
                            .color(P.text),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Create a snapshot to save the current log, chart series, and report.",
                        )
                        .font(theme::ui(12.0))
                        .color(theme::tint(P.muted, 0.6)),
                    );
                });
                ui.add_space(42.0);
            }
        });
    }
}

// ================= overlays =================

impl DiskWriteApp {
    fn close_dialog(&mut self, ctx: &egui::Context) {
        let mut choice = None;
        let mac = cfg!(target_os = "macos");
        let dialog = egui::Modal::new(Id::new("close-window"))
            .frame(theme::popup_frame().inner_margin(Margin::same(22)))
            .backdrop_color(Color32::from_black_alpha(146))
            .show(ctx, |ui| {
                ui.set_width(392.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Close SSD Monitor?")
                            .font(theme::ui(21.0))
                            .extra_letter_spacing(-0.5)
                            .color(P.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Close, "Cancel (Esc)", P.muted).clicked()
                        {
                            choice = Some(Choice::Cancel);
                        }
                    });
                });
                let caption = if self.task_state == TaskState::Running {
                    "Capture continues when you minimize the app."
                } else {
                    "Minimizing keeps the app open with your current settings."
                };
                ui.label(RichText::new(caption).font(theme::ui(12.5)).color(P.muted));
                ui.add_space(12.0);
                for (action, icon, title, detail) in [
                    (
                        Choice::Tray,
                        Icon::Tray,
                        if mac {
                            "Keep in menu bar"
                        } else {
                            "Minimize to tray"
                        },
                        if mac {
                            "Reopen from the menu bar icon."
                        } else {
                            "Reopen from the system tray icon."
                        },
                    ),
                    (
                        Choice::Minimize,
                        Icon::Minimize,
                        "Minimize",
                        if mac {
                            "Keep the window in the Dock."
                        } else {
                            "Keep the window on the taskbar."
                        },
                    ),
                    (
                        Choice::Exit,
                        Icon::Quit,
                        "Close app",
                        "Stop capture and keep saved logs.",
                    ),
                ] {
                    let (rect, response) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 60.0), Sense::click());
                    let hover = response.hovered() || response.has_focus();
                    widgets::raised(
                        ui.painter(),
                        rect,
                        8,
                        alpha(Color32::WHITE, if hover { 27 } else { 12 }),
                    );
                    widgets::focus_ring(ui.painter(), &response);
                    let left = rect.left_center();
                    widgets::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(left + Vec2::new(25.0, 0.0), Vec2::splat(22.0)),
                        icon,
                        if action == Choice::Tray {
                            P.primary
                        } else {
                            P.text
                        },
                    );
                    for (y, text, font, color) in [
                        (-9.0, title, theme::medium(14.0), P.text),
                        (10.0, detail, theme::ui(12.0), P.muted),
                    ] {
                        ui.painter().text(
                            left + Vec2::new(48.0, y),
                            Align2::LEFT_CENTER,
                            text,
                            font,
                            color,
                        );
                    }
                    widgets::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(
                            rect.right_center() - Vec2::new(22.0, 0.0),
                            Vec2::splat(16.0),
                        ),
                        Icon::ChevronRight,
                        P.muted,
                    );
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title)
                    });
                    if response
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        choice = Some(action);
                    }
                }
            });
        if dialog.should_close() {
            choice = Some(Choice::Cancel);
        }
        if let Some(choice) = choice {
            if let Err(error) = self.desktop.choose(ctx, choice) {
                self.desktop.state = WindowState::Open;
                self.notify(format!("Could not hide SSD Monitor: {error}"));
            }
        }
    }

    fn overlays(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.overlay = Overlay::None;
        }
        let overlay = self.overlay;
        match overlay {
            Overlay::None => {}
            Overlay::Settings => self.settings_modal(ctx),
            Overlay::Thresholds => self.thresholds_modal(ctx),
            Overlay::IgnoreList => self.ignore_modal(ctx),
            Overlay::Help => self.help_modal(ctx),
        }

        if let Some((text, _)) = &self.toast {
            egui::Area::new(Id::new("toast"))
                .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -26.0))
                .order(Order::Foreground)
                .show(ctx, |ui| {
                    theme::popup_frame()
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                widgets::icon(ui, Icon::Info, 15.0, P.primary);
                                ui.label(
                                    RichText::new(charts::ellipsize(text, 78))
                                        .font(theme::ui(11.5))
                                        .color(P.text),
                                );
                            });
                        });
                });
        }
    }

    fn settings_modal(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let mut refresh = false;
        let mut export = false;
        let mut open_dir = false;
        let mut range_changed = false;
        let (dismissed, _) = modal_card(
            ctx,
            "settings-modal",
            "Settings",
            "Capture cadence, ranges, and storage.",
            440.0,
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Auto refresh")
                            .font(theme::ui(12.0))
                            .color(P.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::switch(ui, &mut self.auto_refresh);
                    });
                });
                ui.label(
                    RichText::new(format!("Currently every {} s", self.refresh_secs()))
                        .font(theme::ui(10.5))
                        .color(P.muted),
                );
                ui.add_space(10.0);
                setting_row(ui, "Custom range", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.custom_hours)
                                .range(1..=168)
                                .suffix(" h"),
                        )
                        .changed()
                    {
                        range_changed = true;
                    }
                });
                setting_row(ui, "Logger interval", |ui| {
                    if ui
                        .add(
                            egui::DragValue::new(&mut self.interval_sec)
                                .range(1..=300)
                                .suffix(" s"),
                        )
                        .changed()
                    {
                        self.capture.set_interval(self.interval_sec);
                    }
                });
                setting_row(ui, "Spike alert", |ui| {
                    let _ = ui.add(
                        egui::DragValue::new(&mut self.alert_limit_gb)
                            .range(0.2..=20.0)
                            .speed(0.1)
                            .suffix(" GB/h"),
                    );
                });
                ui.add_space(12.0);
                widgets::rule(ui, 120);
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Log directory")
                        .font(theme::ui(12.0))
                        .color(P.muted),
                );
                ui.label(
                    RichText::new(self.log_dir.to_string_lossy().to_string())
                        .font(theme::mono(11.5))
                        .color(P.text),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if widgets::secondary_button(ui, "Refresh now", None).clicked() {
                        refresh = true;
                    }
                    if widgets::secondary_button(ui, "Export report", Some(Icon::Download))
                        .clicked()
                    {
                        export = true;
                    }
                    if widgets::link(ui, "Open folder", None).clicked() {
                        open_dir = true;
                    }
                });
            },
        );
        close |= dismissed;
        if close {
            self.overlay = Overlay::None;
        }
        if range_changed {
            self.span = Span::Custom;
            self.request_refresh();
        }
        if refresh {
            self.request_refresh();
        }
        if export {
            self.export_report();
        }
        if open_dir {
            open_path(&self.log_dir);
        }
    }

    fn thresholds_modal(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let (dismissed, _) = modal_card(
            ctx,
            "thresholds-modal",
            "Alert Thresholds",
            "Choose when a write burst deserves attention.",
            420.0,
            |ui| {
                ui.label(
                    RichText::new("Hourly write spike")
                        .font(theme::ui(12.0))
                        .color(P.text),
                );
                ui.add_space(4.0);
                ui.scope(|ui| {
                    ui.spacing_mut().slider_width = ui.available_width() - 100.0;
                    ui.spacing_mut().slider_rail_height = 5.0;
                    ui.spacing_mut().interact_size.y = 22.0;
                    ui.visuals_mut().widgets.inactive.bg_fill = P.highest;
                    ui.visuals_mut().selection.bg_fill = P.primary;
                    ui.add(
                        egui::Slider::new(&mut self.alert_limit_gb, 0.2..=20.0)
                            .suffix(" GB/h")
                            .trailing_fill(true),
                    );
                });
                ui.label(
                    RichText::new("The bell counts hours that reach this write limit.")
                        .font(theme::ui(12.0))
                        .color(P.muted),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Show bell notifications")
                            .font(theme::ui(12.0))
                            .color(P.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::switch(ui, &mut self.spike_alerts);
                    });
                });
                ui.add_space(10.0);
                let count = self
                    .dash
                    .spikes
                    .iter()
                    .filter(|h| h.disk_bytes as f64 / GIB >= self.alert_limit_gb)
                    .count();
                badge(
                    ui,
                    &format!(
                        "{count} spike{} in the selected period",
                        if count == 1 { "" } else { "s" }
                    ),
                    if count > 0 { P.crimson } else { P.sage },
                );
            },
        );
        close |= dismissed;
        if close {
            self.overlay = Overlay::None;
        }
    }

    fn ignore_modal(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let (dismissed, _) = modal_card(
            ctx,
            "ignore-modal",
            "Ignore List",
            "Hide writers from process lists. Disk totals stay unchanged.",
            460.0,
            |ui| {
                ui.horizontal(|ui| {
                    let _ = ui.add(
                        egui::TextEdit::singleline(&mut self.ignore_draft)
                            .hint_text(if cfg!(target_os = "macos") {
                                "Process name, e.g. Safari"
                            } else {
                                "Process name, e.g. SearchIndexer.exe"
                            })
                            .font(theme::ui(13.0))
                            .margin(Margin::symmetric(10, 8))
                            .desired_width(360.0),
                    );
                    if widgets::secondary_button(ui, "Add", Some(Icon::Plus)).clicked()
                        && !self.ignore_draft.trim().is_empty()
                    {
                        self.ignore_list.insert(self.ignore_draft.trim().to_owned());
                        self.ignore_draft.clear();
                    }
                });
                ui.add_space(12.0);
                if self.ignore_list.is_empty() {
                    ui.label(
                        RichText::new("No ignored processes. All writers are visible.")
                            .font(theme::ui(11.0))
                            .color(P.muted),
                    );
                }
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        let mut remove = None;
                        for name in &self.ignore_list {
                            ui.horizontal(|ui| {
                                if let Some(id) = self.icons.get(name) {
                                    ui.image((id, Vec2::splat(18.0)));
                                } else {
                                    widgets::swatch(ui, P.crimson);
                                }
                                let width = ui.available_width() - 44.0;
                                ui.add_sized(
                                    [width, 32.0],
                                    egui::Label::new(
                                        RichText::new(name).font(theme::ui(13.0)).color(P.text),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(name);
                                if widgets::icon_button(ui, Icon::Close, "Remove", P.muted)
                                    .clicked()
                                {
                                    remove = Some(name.clone());
                                }
                            });
                            widgets::rule(ui, 70);
                        }
                        if let Some(name) = remove {
                            self.ignore_list.remove(&name);
                        }
                    });
            },
        );
        close |= dismissed;
        if close {
            self.overlay = Overlay::None;
        }
    }

    fn help_modal(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let (dismissed, _) = modal_card(
            ctx,
            "help-modal",
            "Help",
            "A quick reference for the monitor.",
            480.0,
            |ui| {
                for (keys, text) in [
                    (
                        if cfg!(target_os = "macos") {
                            "Cmd K"
                        } else {
                            "Ctrl K"
                        },
                        "Focus the global process filter",
                    ),
                    (
                        if cfg!(target_os = "macos") {
                            "Cmd ,"
                        } else {
                            "Ctrl ,"
                        },
                        "Open settings",
                    ),
                    ("1 – 5", "Jump between the five primary views"),
                    ("Esc", "Close the current dialog"),
                ] {
                    ui.horizontal(|ui| {
                        widgets::kbd(ui, keys);
                        ui.label(RichText::new(text).font(theme::ui(11.5)).color(P.muted));
                    });
                    ui.add_space(6.0);
                }
                ui.add_space(10.0);
                widgets::rule(ui, 120);
                ui.add_space(10.0);
                ui.label(
                    RichText::new(
                        "The chart shows physical disk writes. Process counts can differ because of buffering and system activity. Capture saves available command lines in the local logs.",
                    )
                    .font(theme::ui(11.0))
                    .color(P.muted),
                );
            },
        );
        close |= dismissed;
        if close {
            self.overlay = Overlay::None;
        }
    }

    fn resize_edges(&self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let edge = 5.0;
        let corner = 12.0;
        let dirs: [(Rect, ResizeDirection); 8] = [
            (
                Rect::from_min_max(
                    screen.min,
                    Pos2::new(screen.left() + corner, screen.top() + edge),
                ),
                ResizeDirection::NorthWest,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(screen.right() - corner, screen.top()),
                    Pos2::new(screen.right(), screen.top() + edge),
                ),
                ResizeDirection::NorthEast,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(screen.left(), screen.bottom() - edge),
                    Pos2::new(screen.left() + corner, screen.bottom()),
                ),
                ResizeDirection::SouthWest,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(screen.right() - corner, screen.bottom() - edge),
                    screen.max,
                ),
                ResizeDirection::SouthEast,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(screen.left(), screen.top() + edge),
                    Pos2::new(screen.left() + edge, screen.bottom() - edge),
                ),
                ResizeDirection::West,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(screen.right() - edge, screen.top() + edge),
                    Pos2::new(screen.right(), screen.bottom() - edge),
                ),
                ResizeDirection::East,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(screen.left() + corner, screen.top()),
                    Pos2::new(screen.right() - corner, screen.top() + edge),
                ),
                ResizeDirection::North,
            ),
            (
                Rect::from_min_max(
                    Pos2::new(screen.left() + corner, screen.bottom() - edge),
                    Pos2::new(screen.right() - corner, screen.bottom()),
                ),
                ResizeDirection::South,
            ),
        ];
        egui::Area::new(Id::new("resize-handles"))
            .fixed_pos(screen.min)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                for (index, (rect, dir)) in dirs.iter().enumerate() {
                    let response =
                        ui.interact(*rect, Id::new(("resize-edge", index)), Sense::drag());
                    if response.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::BeginResize(*dir));
                    }
                }
            });
    }
}

impl eframe::App for DiskWriteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.desktop.update(ctx);
        if matches!(
            self.desktop.state,
            WindowState::Hidden | WindowState::Exiting
        ) {
            return;
        }
        if let Some(path) = self.screenshot_path.clone() {
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = captured {
                let _ = write_bgra_bmp(&path, &image);
                self.screenshot_path = None;
                let _ = self.desktop.choose(ctx, Choice::Exit);
                return;
            }
            self.screenshot_frames = self.screenshot_frames.saturating_add(1);
            if self.screenshot_frames >= 5
                && !self.screenshot_requested
                && ((self.drive_ready && self.loading_started.is_none() && self.icons.settled())
                    || self.screenshot_frames >= 90)
            {
                self.screenshot_requested = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
            }
            ctx.request_repaint();
        }
        self.drain_control();
        self.drain_refresh(ctx);
        self.icons.drain();
        self.poll_drive();
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= Duration::from_secs(3))
        {
            self.toast = None;
        }
        if self.auto_refresh && self.last_load.elapsed() >= Duration::from_secs(self.refresh_secs())
        {
            self.request_refresh();
        }
        if self.task_state == TaskState::Running
            || self.toast.is_some()
            || self.command_pending
            || self.loading_started.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self.auto_refresh {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if self.desktop.state == WindowState::Prompt {
            self.overlay = Overlay::None;
        } else {
            self.keyboard_shortcuts(ctx);
        }
        self.paint_environment(ctx);
        self.sidebar(ctx);
        self.utility_bar(ctx);
        self.page(ctx);
        self.window_frame(ctx);
        self.resize_edges(ctx);
        if self.desktop.state == WindowState::Prompt {
            self.close_dialog(ctx);
        } else {
            self.overlays(ctx);
        }
    }
}

impl DiskWriteApp {
    fn keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K)) {
            ctx.memory_mut(|m| m.request_focus(Id::new("global-search")));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.overlay = Overlay::Settings;
        }
        if ctx.memory(|m| m.focused().is_none()) {
            if ctx.input(|i| i.key_pressed(egui::Key::Num1)) {
                self.page = Page::Overview;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Num2)) {
                self.page = Page::Processes;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Num3)) {
                self.page = Page::Drives;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Num4)) {
                self.page = Page::FileActivity;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Num5)) {
                self.page = Page::Snapshots;
            }
        }
    }
}

// ================= small components =================

fn live_dot(ui: &mut Ui, color: Color32, pulse: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
    let t = ui.input(|i| i.time) as f32;
    let glow = if pulse {
        (t * 2.4).sin() * 0.5 + 0.5
    } else {
        0.0
    };
    ui.painter()
        .circle_filled(rect.center(), 4.5 + glow * 1.4, alpha(color, 32));
    ui.painter().circle_filled(rect.center(), 2.6, color);
}

fn capture_pill(ui: &mut Ui, label: &str, color: Color32, pulse: bool) -> Response {
    let font = theme::ui(13.0);
    let width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), P.text)
        .size()
        .x;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width + 62.0, 32.0), Sense::hover());
    widgets::raised(ui.painter(), rect, 6, alpha(Color32::WHITE, 16));
    let center = rect.left_center();
    widgets::paint_icon(
        ui.painter(),
        Rect::from_center_size(center + Vec2::new(18.0, 0.0), Vec2::splat(19.0)),
        Icon::Clock,
        P.text,
    );
    ui.painter().text(
        center + Vec2::new(33.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        font,
        P.text,
    );
    let dot = rect.right_center() - Vec2::new(14.0, 0.0);
    if pulse {
        ui.painter().circle_filled(dot, 5.0, alpha(color, 32));
    }
    ui.painter().circle_filled(dot, 3.0, color);
    response
}

fn drive_pill(ui: &mut Ui, label: &str) -> Response {
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::ui(12.5), P.text);
    let width = (text.size().x + 54.0).clamp(118.0, 160.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    widgets::raised(
        ui.painter(),
        rect,
        6,
        alpha(Color32::WHITE, if response.hovered() { 32 } else { 16 }),
    );
    widgets::focus_ring(ui.painter(), &response);
    widgets::paint_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.left() + 18.0, rect.center().y),
            Vec2::splat(18.0),
        ),
        Icon::Drive,
        P.text,
    );
    widgets::text_line(
        ui.painter(),
        Pos2::new(rect.left() + 31.0, rect.center().y),
        rect.width() - 52.0,
        label,
        theme::ui(12.5),
        P.text,
    );
    widgets::paint_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.right() - 13.0, rect.center().y),
            Vec2::splat(11.0),
        ),
        Icon::ChevronRight,
        P.text,
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(label)
}

fn sidebar_nav(ui: &mut Ui, page: Page, active: bool, collapsed: bool) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
    let fill = if active {
        P.nav_active
    } else if response.hovered() {
        alpha(Color32::WHITE, 12)
    } else {
        Color32::TRANSPARENT
    };
    if active {
        ui.painter().add(
            egui::epaint::Shadow {
                offset: [0, 3],
                blur: 12,
                spread: 0,
                color: Color32::from_black_alpha(40),
            }
            .as_shape(rect, 10),
        );
    }
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    widgets::focus_ring(ui.painter(), &response);
    let icon_rect = if collapsed {
        Rect::from_center_size(rect.center(), Vec2::splat(22.0))
    } else {
        Rect::from_center_size(
            Pos2::new(rect.left() + 20.0, rect.center().y),
            Vec2::splat(22.0),
        )
    };
    widgets::paint_icon(
        ui.painter(),
        icon_rect,
        page.icon(),
        if active { P.text } else { P.outline },
    );
    if !collapsed {
        ui.painter().text(
            Pos2::new(rect.left() + 38.0, rect.center().y),
            Align2::LEFT_CENTER,
            page.label(),
            if active {
                theme::medium(14.0)
            } else {
                theme::ui(14.0)
            },
            if active {
                P.text
            } else {
                theme::tint(P.muted, 0.65)
            },
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if collapsed {
            response.clone().on_hover_text(page.label());
        }
    }
    response.clicked()
}

fn sidebar_footer(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    hint: Option<&str>,
    chevron: bool,
    collapsed: bool,
) -> bool {
    let height = (ui.ctx().screen_rect().height() * 0.041).clamp(34.0, 41.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    widgets::focus_ring(ui.painter(), &response);
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(7), alpha(P.high, 120));
    }
    let icon_rect = if collapsed {
        Rect::from_center_size(rect.center(), Vec2::splat(21.0))
    } else {
        Rect::from_center_size(
            Pos2::new(rect.left() + 20.0, rect.center().y),
            Vec2::splat(21.0),
        )
    };
    widgets::paint_icon(ui.painter(), icon_rect, icon, P.outline);
    if !collapsed {
        ui.painter().text(
            Pos2::new(rect.left() + 38.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            theme::ui(13.5),
            theme::tint(P.muted, 0.65),
        );
        if let Some(hint) = hint {
            let font = theme::ui(11.0);
            let galley = ui
                .painter()
                .layout_no_wrap(hint.to_owned(), font.clone(), P.faint);
            let hint_rect = Rect::from_min_size(
                Pos2::new(rect.right() - galley.size().x - 18.0, rect.center().y - 9.0),
                Vec2::new(galley.size().x + 10.0, 18.0),
            );
            widgets::raised(
                ui.painter(),
                hint_rect.expand(2.0),
                4,
                alpha(Color32::WHITE, 22),
            );
            ui.painter().text(
                hint_rect.center(),
                Align2::CENTER_CENTER,
                hint,
                font,
                P.text,
            );
        }
        if chevron {
            widgets::paint_icon(
                ui.painter(),
                Rect::from_center_size(
                    Pos2::new(rect.right() - 10.0, rect.center().y),
                    Vec2::splat(11.0),
                ),
                Icon::ChevronRight,
                P.faint,
            );
        }
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if collapsed {
            response.clone().on_hover_text(label);
        }
    }
    response.clicked()
}

fn offender_card(
    ui: &mut Ui,
    offender: &Offender,
    width: f32,
    icon: Option<egui::TextureId>,
) -> bool {
    widgets::process_card(
        ui,
        &offender.name,
        &format!("{} now", fmt_rate(offender.rate)),
        &format!("{} in session", fmt_bytes(offender.session_bytes)),
        width,
        icon,
    )
    .clicked()
}

fn kpi_strip(
    ui: &mut Ui,
    stats: &SessionStats,
    daily: &metrics::DailyWriteMetrics,
    lifespan: &metrics::LifespanEstimate,
    drive: &DriveInfo,
    width: f32,
) {
    let columns = if width >= 750.0 {
        5
    } else if width >= 620.0 {
        3
    } else {
        2
    };
    let gap = if width >= 950.0 { 16.0 } else { 10.0 };
    let card_w = (width + gap) / columns as f32 - gap;
    let (life_val, life_unit) = match lifespan.remaining_years {
        Some(y) if y >= 1.0 => (format!("{y:.1}"), "yrs".to_owned()),
        Some(_) => match lifespan.remaining_days {
            Some(d) => (format!("{d:.0}"), "days".to_owned()),
            None => ("—".to_owned(), String::new()),
        },
        None => ("—".to_owned(), String::new()),
    };
    let wear_val = drive
        .wear_percent
        .map(|w| format!("{w:.0}%"))
        .unwrap_or_else(|| drive.health_label().to_owned());
    let wear_sub = if drive.smart_available {
        drive
            .temperature_c
            .map(|t| format!("{}  •  {t:.0}°C", drive.health_label()))
            .unwrap_or_else(|| drive.health_label().to_owned())
    } else if drive.admin_needed_for_smart && !drive.is_admin {
        "Run as Admin for SMART".to_owned()
    } else {
        "SMART unavailable".to_owned()
    };
    let (span_val, span_unit) = split_bytes(stats.bytes);
    let est_today = stats.daily_gb.unwrap_or(daily.today_gb).max(daily.today_gb);
    let tiles = [
        (
            "Written this period",
            span_val,
            span_unit.to_owned(),
            format!("since {}", stats.started.format("%H:%M")),
        ),
        (
            "Estimated today",
            format!("{est_today:.2}"),
            "GB".to_owned(),
            "projected from current rate".to_owned(),
        ),
        (
            "Daily average",
            format!("{:.2}", daily.avg_daily_gb),
            "GB/day".to_owned(),
            format!("across {} active day(s)", daily.active_days),
        ),
        (
            "Est. SSD life",
            life_val,
            life_unit,
            lifespan.basis.to_owned(),
        ),
        (
            "SMART health",
            wear_val,
            if drive.wear_percent.is_some() {
                "used".to_owned()
            } else {
                String::new()
            },
            wear_sub,
        ),
    ];
    for (row, chunk) in tiles.chunks(columns).enumerate() {
        if row > 0 {
            ui.add_space(gap);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (label, value, unit, sub) in chunk {
                kpi_tile(ui, card_w, label, value, unit, sub);
            }
        });
    }
}

fn kpi_tile(ui: &mut Ui, width: f32, label: &str, value: &str, unit: &str, sub: &str) {
    let height = kpi_height(ui);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter();
    let step = if response.hovered() { 17 } else { 10 };
    widgets::raised(painter, rect, 8, alpha(Color32::WHITE, step));
    let pad = if width < 170.0 { 12.0 } else { 16.0 };
    let left = rect.left() + pad;
    let available = width - pad * 2.0;
    widgets::text_line(
        painter,
        Pos2::new(left, rect.top() + height * 0.28),
        available,
        label,
        theme::ui(12.0),
        P.muted,
    );
    let unit_width = if unit.is_empty() {
        0.0
    } else {
        painter
            .layout_no_wrap(unit.to_owned(), theme::ui(12.5), P.text)
            .size()
            .x
            + 7.0
    };
    let value_width = painter
        .layout_no_wrap(value.to_owned(), theme::ui(23.0), P.text)
        .size()
        .x;
    let scale = ((available - unit_width) / value_width.max(1.0)).clamp(0.6, 1.0);
    let value_pos = Pos2::new(left, rect.top() + height * 0.68);
    widgets::text_line(
        painter,
        value_pos,
        available - unit_width,
        value,
        theme::ui(23.0 * scale),
        P.text,
    );
    if !unit.is_empty() {
        painter.text(
            value_pos + Vec2::new((value_width * scale).min(available - unit_width) + 7.0, 3.0),
            Align2::LEFT_CENTER,
            unit,
            theme::ui(12.5),
            theme::tint(P.muted, 0.52),
        );
    }
    response.on_hover_text(format!("{label}: {value} {unit}\n{sub}"));
}

fn intensity_level(app: &AppRow) -> u8 {
    if app.share_pct >= 8.0 || app.avg_rate >= 5.0 * MIB {
        2
    } else if app.avg_rate >= 0.2 * MIB {
        1
    } else {
        0
    }
}

fn intensity_color(app: &AppRow) -> Color32 {
    match intensity_level(app) {
        2 => P.crimson,
        1 => P.blue,
        _ => P.sage,
    }
}

fn intensity_badge(ui: &mut Ui, label: &str, count: usize, color: Color32) {
    let text = format!("{label}  {count}");
    let font = theme::ui(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.clone(), font.clone(), color);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 16.0, 24.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(7), alpha(color, 56));
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        theme::tint(color, 0.40),
    );
}

fn error_banner(ui: &mut Ui, error: &str) -> bool {
    let mut open_settings = false;
    Frame::new()
        .fill(alpha(P.crimson, 18))
        .stroke(Stroke::new(1.0_f32, alpha(P.crimson, 80)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                widgets::icon(ui, Icon::Info, 15.0, P.crimson);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Log source unavailable")
                            .font(theme::medium(11.5))
                            .color(P.text),
                    );
                    ui.label(
                        RichText::new(charts::ellipsize(error, 120))
                            .font(theme::ui(10.5))
                            .color(P.muted),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::secondary_button(ui, "Settings", Some(Icon::Settings)).clicked() {
                        open_settings = true;
                    }
                });
            });
        });
    open_settings
}

fn page_title(title: &str) -> RichText {
    RichText::new(title)
        .font(theme::ui(32.0))
        .extra_letter_spacing(-1.0)
        .color(P.text)
}

fn page_heading(ui: &mut Ui, title: &str, subtitle: &str, right: impl FnOnce(&mut Ui)) {
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(page_title(title));
            ui.add_space(6.0);
            ui.label(RichText::new(subtitle).font(theme::ui(12.5)).color(P.muted));
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| right(ui));
    });
}

fn table_panel(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    widgets::glass_panel(ui, Margin::ZERO, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        contents(ui);
    });
}

fn table_footer(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    Frame::NONE
        .fill(alpha(P.recessed, 120))
        .corner_radius(CornerRadius {
            sw: 9,
            se: 9,
            ..Default::default()
        })
        .inner_margin(Margin::symmetric(18, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

fn table_heading(ui: &mut Ui, width: f32, at_top: bool) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::hover());
    let radius = if at_top { 9 } else { 0 };
    ui.painter().rect_filled(
        rect,
        CornerRadius {
            nw: radius,
            ne: radius,
            ..Default::default()
        },
        alpha(P.recessed, 100),
    );
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 18)),
    );
    rect
}

fn table_row(ui: &mut Ui, width: f32, height: f32, alternate: bool, sense: Sense) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    if response.hovered() {
        ui.painter().rect_filled(rect, 0, alpha(Color32::WHITE, 13));
    } else if alternate {
        ui.painter().rect_filled(rect, 0, alpha(P.recessed, 44));
    }
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0_f32, alpha(Color32::WHITE, 12)),
    );
    widgets::focus_ring(ui.painter(), &response);
    response
}

struct ProcessColumns {
    x: [f32; 6],
    w: [f32; 6],
}

fn process_columns(table_w: f32) -> ProcessColumns {
    let share_width = (table_w * 0.16).clamp(120.0, 178.0);
    let fixed = [0.0f32, 80.0, 112.0, 112.0, 96.0, share_width];
    let name_w = table_w - fixed.iter().sum::<f32>() - 36.0;
    let mut w = fixed;
    w[0] = name_w;
    let mut x = [0.0f32; 6];
    let mut cursor = 18.0;
    for i in 0..6 {
        x[i] = cursor;
        cursor += w[i];
    }
    ProcessColumns { x, w }
}

fn process_header(
    ui: &mut Ui,
    table_w: f32,
    cols: &ProcessColumns,
    active: SortCol,
    desc: bool,
    change: &mut Option<(SortCol, bool)>,
) {
    let rect = table_heading(ui, table_w, false);
    let labels = [
        ("Process / App", SortCol::Process, Align2::LEFT_CENTER),
        ("PID", SortCol::Pid, Align2::RIGHT_CENTER),
        ("Write Rate", SortCol::Speed, Align2::RIGHT_CENTER),
        ("Total Written", SortCol::Written, Align2::RIGHT_CENTER),
        ("Write Ops", SortCol::Ops, Align2::RIGHT_CENTER),
        ("Share %", SortCol::Share, Align2::RIGHT_CENTER),
    ];
    for (i, (label, col, align)) in labels.iter().enumerate() {
        let x = if *align == Align2::LEFT_CENTER {
            rect.left() + cols.x[i] + 4.0
        } else {
            rect.left() + cols.x[i] + cols.w[i] - 4.0
        };
        let color = if active == *col {
            P.text
        } else {
            theme::tint(P.muted, 0.6)
        };
        let title = ui.painter().text(
            Pos2::new(x, rect.center().y),
            *align,
            label,
            theme::medium(12.0),
            color,
        );
        if active == *col {
            let arrow_x = if *align == Align2::LEFT_CENTER {
                title.right() + 8.0
            } else {
                title.left() - 8.0
            };
            ui.painter().text(
                Pos2::new(arrow_x, rect.center().y),
                Align2::CENTER_CENTER,
                if desc { "↓" } else { "↑" },
                theme::ui(12.0),
                P.primary,
            );
        }
        let hit = Rect::from_min_size(
            Pos2::new(rect.left() + cols.x[i], rect.top()),
            Vec2::new(cols.w[i], rect.height()),
        );
        let response = ui.interact(hit, Id::new(("sort-proc", label)), Sense::click());
        widgets::focus_ring(ui.painter(), &response);
        if response.clicked() {
            let next_desc = if active == *col { !desc } else { true };
            *change = Some((*col, next_desc));
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

fn process_row(
    ui: &mut Ui,
    app: &AppRow,
    table_w: f32,
    cols: &ProcessColumns,
    icon: Option<egui::TextureId>,
) -> bool {
    let response = table_row(ui, table_w, 54.0, false, Sense::click());
    let rect = response.rect;
    let color = row_color(app.category);
    let center = Pos2::new(rect.left() + cols.x[0] + 12.0, rect.center().y);
    if let Some(id) = icon {
        widgets::process_icon(ui.painter(), id, center, 24.0);
    } else {
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(center, Vec2::splat(20.0)),
            Icon::Processes,
            color,
        );
    }
    widgets::text_line(
        ui.painter(),
        Pos2::new(rect.left() + cols.x[0] + 35.0, rect.center().y - 8.0),
        cols.w[0] - 46.0,
        &app.name,
        theme::medium(13.0),
        P.text,
    );
    widgets::text_line(
        ui.painter(),
        Pos2::new(rect.left() + cols.x[0] + 35.0, rect.center().y + 9.0),
        cols.w[0] - 46.0,
        app.category.description(),
        theme::ui(11.5),
        theme::tint(P.muted, 0.8),
    );
    let cells: [(usize, String, Color32); 5] = [
        (1, format!("{}", app.top_pid), P.muted),
        (
            2,
            fmt_rate(app.avg_rate),
            if intensity_level(app) == 2 {
                P.crimson
            } else {
                P.text
            },
        ),
        (3, fmt_bytes(app.bytes), P.text),
        (4, fmt_ops(app.write_ops), P.muted),
        (5, format!("{:.1}%", app.share_pct), P.text),
    ];
    for (col, text, text_color) in cells {
        ui.painter().text(
            Pos2::new(
                rect.left() + cols.x[col] + cols.w[col] - 4.0,
                rect.center().y,
            ),
            Align2::RIGHT_CENTER,
            text,
            theme::ui(12.5),
            text_color,
        );
    }
    let bar_w = (cols.w[5] - 62.0).max(40.0);
    let bar = Rect::from_min_size(
        Pos2::new(rect.left() + cols.x[5] + 8.0, rect.center().y - 2.5),
        Vec2::new(bar_w, 5.0),
    );
    ui.painter().rect_filled(bar, CornerRadius::same(3), P.high);
    let fill = Rect::from_min_size(
        bar.min,
        Vec2::new(
            bar.width() * (app.share_pct / 100.0).clamp(0.0, 1.0) as f32,
            bar.height(),
        ),
    );
    ui.painter().rect_filled(fill, CornerRadius::same(3), color);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(rect.right() - 11.0, rect.center().y),
                Vec2::splat(12.0),
            ),
            Icon::ArrowRight,
            P.primary,
        );
    }
    response.on_hover_text(&app.name).clicked()
}

fn activity_columns(rect: Rect) -> [f32; 6] {
    [
        rect.left() + 18.0,
        rect.left() + 98.0,
        rect.left() + (rect.width() * 0.32).clamp(254.0, 390.0),
        rect.right() - 228.0,
        rect.right() - 128.0,
        rect.right() - 18.0,
    ]
}

fn activity_header(ui: &mut Ui, table_w: f32) {
    let rect = table_heading(ui, table_w, true);
    let labels = [
        "Time",
        "Process",
        "Command / Path",
        "PID",
        "Written",
        "Rate",
    ];
    for (i, x) in activity_columns(rect).into_iter().enumerate() {
        ui.painter().text(
            Pos2::new(x, rect.center().y),
            if i < 3 {
                Align2::LEFT_CENTER
            } else {
                Align2::RIGHT_CENTER
            },
            labels[i],
            theme::medium(12.0),
            theme::tint(P.muted, 0.6),
        );
    }
}

fn activity_row(
    ui: &mut Ui,
    write: &logs::ProcWrite,
    table_w: f32,
    index: usize,
    interval: f64,
    command: &str,
    icon: Option<egui::TextureId>,
) {
    let response = table_row(ui, table_w, 44.0, index % 2 == 1, Sense::hover());
    if !ui.is_rect_visible(response.rect) {
        return;
    }
    let [time, process, path, pid, written, rate] = activity_columns(response.rect);
    let y = response.rect.center().y;
    let muted = theme::tint(P.muted, 0.7);
    let painter = ui.painter();
    painter.text(
        Pos2::new(time, y),
        Align2::LEFT_CENTER,
        write.ts_local.format("%H:%M:%S"),
        theme::ui(12.0),
        muted,
    );
    let center = Pos2::new(process + 9.0, y);
    if let Some(id) = icon {
        widgets::process_icon(painter, id, center, 18.0);
    } else {
        widgets::paint_icon(
            painter,
            Rect::from_center_size(center, Vec2::splat(16.0)),
            Icon::Processes,
            P.muted,
        );
    }
    widgets::text_line(
        painter,
        Pos2::new(process + 25.0, y),
        path - process - 39.0,
        &write.name,
        theme::medium(12.5),
        P.text,
    );
    widgets::text_line(
        painter,
        Pos2::new(path, y),
        pid - path - 90.0,
        command,
        theme::mono(11.0),
        muted,
    );
    for (x, text, color) in [
        (pid, write.pid.to_string(), muted),
        (written, fmt_bytes(write.bytes), P.text),
        (rate, fmt_rate(write.bytes as f64 / interval), P.sage),
    ] {
        painter.text(
            Pos2::new(x, y),
            Align2::RIGHT_CENTER,
            text,
            theme::ui(12.5),
            color,
        );
    }
    response.on_hover_ui(|ui| {
        ui.set_max_width(480.0);
        ui.label(&write.name);
        ui.label(
            RichText::new(command)
                .font(theme::mono(11.5))
                .color(P.muted),
        );
    });
}

struct DriveStat {
    label: &'static str,
    value: String,
    unit: &'static str,
    sub: String,
    accent: Color32,
}

fn stat_card(
    ui: &mut Ui,
    label: &str,
    value: &str,
    unit: &str,
    sub: &str,
    accent: Option<Color32>,
) {
    widgets::glass_panel(ui, Margin::same(16), |ui| {
        ui.set_width(ui.available_width());
        let muted = theme::tint(P.muted, 0.75);
        let label = ui.label(RichText::new(label).font(theme::ui(12.5)).color(muted));
        if let Some(color) = accent {
            ui.painter().circle_filled(
                Pos2::new(ui.max_rect().right() - 4.0, label.rect.center().y),
                3.5,
                color,
            );
        }
        ui.add_space(8.0);
        let text = if unit.is_empty() {
            value.to_owned()
        } else {
            format!("{value} {unit}")
        };
        ui.add(
            egui::Label::new(RichText::new(&text).font(theme::ui(23.0)).color(P.text)).truncate(),
        )
        .on_hover_text(text);
        ui.add_space(7.0);
        ui.add(egui::Label::new(RichText::new(sub).font(theme::ui(12.0)).color(muted)).truncate())
            .on_hover_text(sub);
    });
}

fn snapshot_header(ui: &mut Ui) {
    let rect = table_heading(ui, ui.available_width(), true);
    for (x, align, text) in [
        (18.0, Align2::LEFT_CENTER, "Snapshot"),
        (rect.width() - 320.0, Align2::LEFT_CENTER, "Type"),
        (rect.width() - 150.0, Align2::RIGHT_CENTER, "Size"),
        (rect.width() - 18.0, Align2::RIGHT_CENTER, "Modified"),
    ] {
        ui.painter().text(
            Pos2::new(rect.left() + x, rect.center().y),
            align,
            text,
            theme::medium(12.0),
            theme::tint(P.muted, 0.6),
        );
    }
}

fn snapshot_row(ui: &mut Ui, file: &SnapshotFile, index: usize) -> bool {
    let width = ui.available_width();
    let response = table_row(ui, width, 56.0, index % 2 == 1, Sense::click());
    let rect = response.rect;
    widgets::paint_icon(
        ui.painter(),
        Rect::from_center_size(
            Pos2::new(rect.left() + 26.0, rect.center().y),
            Vec2::splat(20.0),
        ),
        Icon::Snapshot,
        P.primary,
    );
    widgets::text_line(
        ui.painter(),
        Pos2::new(rect.left() + 46.0, rect.center().y - 9.0),
        width - 382.0,
        &file.name,
        theme::medium(13.0),
        P.text,
    );
    let path_text = file.path.to_string_lossy();
    widgets::text_line(
        ui.painter(),
        Pos2::new(rect.left() + 46.0, rect.center().y + 9.0),
        width - 382.0,
        &path_text,
        theme::ui(11.5),
        theme::tint(P.muted, 0.7),
    );
    ui.painter().text(
        Pos2::new(rect.right() - 320.0, rect.center().y),
        Align2::LEFT_CENTER,
        file.kind,
        theme::medium(12.0),
        match file.kind {
            "Report" => theme::tint(P.primary, 0.67),
            "Chart CSV" => P.sage,
            _ => P.blue,
        },
    );
    ui.painter().text(
        Pos2::new(rect.right() - 150.0, rect.center().y),
        Align2::RIGHT_CENTER,
        fmt_bytes(file.size),
        theme::ui(12.5),
        P.text,
    );
    ui.painter().text(
        Pos2::new(rect.right() - 18.0, rect.center().y),
        Align2::RIGHT_CENTER,
        &file.modified,
        theme::ui(12.5),
        theme::tint(P.muted, 0.65),
    );
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.on_hover_text(path_text.as_ref()).clicked()
}

fn setting_row(ui: &mut Ui, label: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(theme::ui(12.0)).color(P.text));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| right(ui));
    });
}

fn modal_card(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    subtitle: &str,
    width: f32,
    add: impl FnOnce(&mut Ui),
) -> (bool, ()) {
    let screen = ctx.screen_rect();
    let mut outside = false;
    egui::Area::new(Id::new((id, "dim")))
        .fixed_pos(screen.min)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(135));
            if response.clicked() {
                outside = true;
            }
        });
    let mut close = false;
    egui::Area::new(Id::new((id, "card")))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .order(Order::Foreground)
        .show(ctx, |ui| {
            theme::popup_frame()
                .inner_margin(Margin::same(22))
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(title)
                                    .font(theme::ui(21.0))
                                    .extra_letter_spacing(-0.5)
                                    .color(P.text),
                            );
                            ui.label(RichText::new(subtitle).font(theme::ui(12.0)).color(P.muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::icon_button(ui, Icon::Close, "Close", P.muted).clicked() {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(12.0);
                    widgets::rule(ui, 140);
                    ui.add_space(12.0);
                    add(ui);
                });
        });
    (close || outside, ())
}

fn row_color(category: metrics::Category) -> Color32 {
    match category {
        metrics::Category::Browser => P.primary,
        metrics::Category::Search => P.crimson,
        metrics::Category::System => P.outline,
        metrics::Category::Service => P.blue,
        metrics::Category::Developer => P.sage,
        metrics::Category::Virtual => P.sage,
        metrics::Category::Other => P.muted,
    }
}

fn fmt_ops(value: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        "0".to_owned()
    } else if value < 1.0 {
        "<1".to_owned()
    } else if value < 1000.0 {
        format!("{value:.0}")
    } else {
        format!("{:.1}k", value / 1000.0)
    }
}

fn open_path(path: &std::path::Path) {
    // Only open the exports produced by the app or a directory, never an
    // arbitrary executable found alongside the snapshots.
    if !path.is_dir()
        && !matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("csv" | "html")
        )
    {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // This is an explicit user action. The OS chooses the default viewer.
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                windows_sys::core::w!("open"),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSWorkspace;
        use objc2_foundation::{NSString, NSURL};
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

trait IfEmpty {
    fn if_empty(&self, fallback: &'static str) -> String;
}

impl IfEmpty for String {
    fn if_empty(&self, fallback: &'static str) -> String {
        if self.trim().is_empty() {
            fallback.to_owned()
        } else {
            self.clone()
        }
    }
}

trait CategoryLine {
    fn category_line(&self) -> String;
}

impl CategoryLine for logs::ProcWrite {
    fn category_line(&self) -> String {
        format!("{} write event", metrics::classify(&self.name, "").label())
    }
}

fn write_bgra_bmp(path: &str, image: &egui::ColorImage) -> std::io::Result<()> {
    use std::io::Write;
    let w = image.width() as u32;
    let h = image.height() as u32;
    let pixel_bytes = w * h * 4;
    let file_size = 54 + pixel_bytes;
    let mut file = std::fs::File::create(path)?;
    // BITMAPFILEHEADER (14 bytes)
    file.write_all(b"BM")?;
    file.write_all(&file_size.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&54u32.to_le_bytes())?;
    // BITMAPINFOHEADER (40 bytes) — negative height for top-down rows
    file.write_all(&40u32.to_le_bytes())?;
    file.write_all(&(w as i32).to_le_bytes())?;
    file.write_all(&(-(h as i32)).to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&32u16.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&pixel_bytes.to_le_bytes())?;
    file.write_all(&0i32.to_le_bytes())?;
    file.write_all(&0i32.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    file.write_all(&0u32.to_le_bytes())?;
    let mut row = Vec::with_capacity((w * 4) as usize);
    for y in 0..h as usize {
        row.clear();
        let start = y * w as usize;
        for px in &image.pixels[start..start + w as usize] {
            row.push(px.b());
            row.push(px.g());
            row.push(px.r());
            row.push(px.a());
        }
        file.write_all(&row)?;
    }
    Ok(())
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn nvme_volume_fits_in_drive_button() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let title = "NVMe0 (C:)";
                let width = ui
                    .painter()
                    .layout_no_wrap(title.into(), theme::ui(12.5), P.text)
                    .size()
                    .x;
                let button = drive_pill(ui, title);
                assert!(button.rect.width() >= width + 52.0);
            });
        });
    }

    #[test]
    fn long_paths_leave_room_for_all_six_activity_columns() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let write = logs::ProcWrite {
            ts_utc: NaiveDateTime::default(),
            ts_local: NaiveDateTime::default(),
            pid: u32::MAX,
            name: "WideWriter".repeat(16),
            start: String::new(),
            bytes: 12 << 30,
        };
        let width = 814.0; // 1080 minus the sidebar and page margins.
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 720.0))),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| {
                    activity_row(
                        ui,
                        &write,
                        width,
                        0,
                        1.0,
                        &"Very long path ".repeat(20),
                        Some(egui::TextureId::User(1)),
                    );
                });
        });
        let mut cells: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.visual_bounding_rect()),
                _ => None,
            })
            .collect();
        cells.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert_eq!(cells.len(), 6);
        for pair in cells.windows(2) {
            assert!(pair[0].right() + 6.0 <= pair[1].left(), "{pair:?}");
        }
        assert!(cells[5].right() < width);
    }

    #[test]
    fn five_metrics_fit_one_row_at_minimum_window_width_without_smart() {
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);
        let stats = SessionStats {
            active_writers: 0,
            bytes: 0,
            avg_rate: 0.0,
            peak_rate: 0.0,
            peak_at: None,
            daily_gb: None,
            started: NaiveDateTime::default(),
        };
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(782.0, 720.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| {
                    let life = metrics::estimate_ssd_lifespan(None, None, None, None, 0.0);
                    let width = ui.available_width();
                    let strip = ui
                        .scope(|ui| {
                            kpi_strip(
                                ui,
                                &stats,
                                &Default::default(),
                                &life,
                                &DriveInfo::default(),
                                width,
                            );
                        })
                        .response
                        .rect;
                    assert!(strip.width() <= width + 1.0, "{strip:?}");
                    assert!(strip.height() <= 90.0, "{strip:?}");
                });
        });
    }
}
