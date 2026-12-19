use crate::logs::LogSet;
use chrono::{NaiveDateTime, Timelike};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Browser,
    Search,
    System,
    Service,
    Developer,
    Virtual,
    Other,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Self::Browser => "Browser",
            Self::Search => "Search",
            Self::System => "System",
            Self::Service => "Service",
            Self::Developer => "Developer",
            Self::Virtual => "Virtual",
            Self::Other => "App",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Browser => "Browser cache & tabs",
            Self::Search => "Search indexing",
            Self::System => "System file activity",
            Self::Service => "Background service",
            Self::Developer => "Editor & build cache",
            Self::Virtual => "Virtual machine disk",
            Self::Other => "Application writes",
        }
    }

    pub fn donut(self) -> DonutGroup {
        match self {
            Self::Browser => DonutGroup::Browsers,
            Self::Search => DonutGroup::Search,
            Self::System | Self::Service | Self::Virtual => DonutGroup::System,
            Self::Developer => DonutGroup::Developer,
            Self::Other => DonutGroup::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DonutGroup {
    Browsers,
    Search,
    System,
    Developer,
    Other,
}

impl DonutGroup {
    pub const ALL: [Self; 5] = [
        Self::Browsers,
        Self::Search,
        Self::System,
        Self::Developer,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Browsers => "Web Browsers",
            Self::Search => "Search Indexing",
            Self::System => "System Services",
            Self::Developer => "Developer Tools",
            Self::Other => "Other",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    High,
    Moderate,
    Low,
    System,
}

pub fn classify(name: &str, command: &str) -> Category {
    let n = name.to_ascii_lowercase();
    match n.as_str() {
        "mds" | "mds_stores" | "mdworker" | "mdworker_shared" => return Category::Search,
        "kernel_task" | "windowserver" | "fseventsd" => return Category::System,
        "launchd" | "logd" | "backupd" | "cloudd" => return Category::Service,
        "xcode" | "code" | "node" | "git" | "swift-frontend" => return Category::Developer,
        "arc"
        | "microsoft edge"
        | "com.apple.webkit.webcontent"
        | "com.apple.webkit.networking" => return Category::Browser,
        _ => {}
    }
    let c = command.to_ascii_lowercase();
    let hay = format!("{n} {c}");

    if ["searchindexer", "searchprotocolhost", "searchfilterhost"]
        .iter()
        .any(|v| n.contains(v))
    {
        return Category::Search;
    }
    if ["vmmem", "wsl", "vmware", "virtualbox", "qemu", "hyper-v"]
        .iter()
        .any(|v| hay.contains(v))
    {
        return Category::Virtual;
    }
    if [
        "chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "safari", "arc.exe", "webview",
        "electron",
    ]
    .iter()
    .any(|v| n.contains(v))
    {
        return Category::Browser;
    }
    if [
        "code.exe",
        "cursor",
        "devenv",
        "antigravity",
        "idea",
        "pycharm",
        "webstorm",
        "rustc",
        "cargo",
        "node.exe",
        "python",
        "git.exe",
        "docker",
    ]
    .iter()
    .any(|v| n.contains(v))
    {
        return Category::Developer;
    }
    if [
        "system",
        "ntoskrnl",
        "registry",
        "memory compression",
        "smss",
        "csrss",
        "wininit",
        "services.exe",
        "lsass",
        "winlogon",
        "fontdrvhost",
        "dwm.exe",
    ]
    .iter()
    .any(|v| n == *v || n.contains(v))
    {
        return Category::System;
    }
    if [
        "svchost",
        "diagtrack",
        "compattelrunner",
        "esrv_svc",
        "msmpeng",
        "tiworker",
        "trustedinstaller",
        "sppsvc",
        "wuauserv",
        "crashpad",
        "searchhost",
    ]
    .iter()
    .any(|v| n.contains(v))
    {
        return Category::Service;
    }
    Category::Other
}

pub fn impact(share_pct: f64, category: Category) -> Impact {
    match category {
        Category::System => Impact::System,
        Category::Search if share_pct >= 8.0 => Impact::High,
        Category::Search => Impact::Moderate,
        Category::Browser | Category::Service | Category::Virtual if share_pct >= 8.0 => {
            Impact::Moderate
        }
        Category::Browser | Category::Service | Category::Virtual => Impact::Low,
        Category::Developer | Category::Other => Impact::Low,
    }
}

#[derive(Clone, Debug)]
pub struct Summary {
    pub proc_total: u64,
    pub disk_total: u64,
    pub unattributed: i64,
    pub covered_hours: f64,
    pub can_scale: bool,
    pub gb_per_day: Option<f64>,
    pub peak_rate: f64,
    pub peak_at: Option<NaiveDateTime>,
    pub avg_rate: f64,
    pub usual_rate: f64,
    pub latest_ts: Option<NaiveDateTime>,
    pub sample_count: usize,
}

impl Summary {
    pub fn tracked_pct(&self) -> f64 {
        if self.disk_total == 0 {
            0.0
        } else {
            (100.0 * self.proc_total as f64 / self.disk_total as f64).clamp(0.0, 100.0)
        }
    }

    pub fn multiplier(&self) -> Option<f64> {
        if self.proc_total == 0 {
            None
        } else {
            Some(self.disk_total as f64 / self.proc_total as f64)
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProcessTotal {
    pub name: String,
    pub bytes: u64,
    pub pct: f64,
}

#[derive(Clone, Debug)]
pub struct HourBucket {
    pub hour_local: NaiveDateTime,
    pub disk_bytes: u64,
    pub proc_bytes: u64,
    pub top_process: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AppRow {
    pub name: String,
    pub bytes: u64,
    pub share_pct: f64,
    pub peak_rate: f64,
    pub avg_rate: f64,
    /// Estimated write operations per second at a 32 KiB average write size.
    pub write_ops: f64,
    pub top_pid: u32,
    pub instances: usize,
    pub category: Category,
}

#[derive(Clone, Debug)]
pub struct ChartPoint {
    pub ts_local: NaiveDateTime,
    pub physical: f64,
    pub process: f64,
    pub physical_bytes: u64,
    pub process_bytes: u64,
    pub top_process: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CategorySlice {
    pub group: DonutGroup,
    pub label: &'static str,
    pub bytes: u64,
    pub pct: f64,
}

#[derive(Clone, Debug, Default)]
pub struct FilterCounts {
    pub all: usize,
    pub services: usize,
    pub apps: usize,
    pub system: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Dashboard {
    pub summary: Summary,
    pub apps: Vec<AppRow>,
    pub points: Vec<ChartPoint>,
    pub spikes: Vec<HourBucket>,
    pub categories: Vec<CategorySlice>,
    pub rhythm: [u64; 24],
    pub rhythm_peak_hour: usize,
    pub rhythm_peak_process: Option<String>,
    pub active_app: Option<(String, f64)>,
    pub peak_processes: Vec<String>,
    pub counts: FilterCounts,
    pub browser_bytes: u64,
    pub search_bytes: u64,
    pub telemetry_bytes: u64,
    pub bad_rows: usize,
}

impl Default for Summary {
    fn default() -> Self {
        Self {
            proc_total: 0,
            disk_total: 0,
            unattributed: 0,
            covered_hours: 0.0,
            can_scale: false,
            gb_per_day: None,
            peak_rate: 0.0,
            peak_at: None,
            avg_rate: 0.0,
            usual_rate: 0.0,
            latest_ts: None,
            sample_count: 0,
        }
    }
}

fn truncate_hour(ts: NaiveDateTime) -> NaiveDateTime {
    ts.date().and_hms_opt(ts.time().hour(), 0, 0).unwrap()
}

fn physical_rate(sample: &crate::logs::Sample) -> f64 {
    let interval = if sample.interval_sec > 0.0 {
        sample.interval_sec
    } else {
        1.0
    };
    sample
        .disk_rate
        .map(|v| v as f64)
        .or_else(|| sample.disk_bytes.map(|v| v as f64 / interval))
        .unwrap_or(0.0)
}

fn process_rate(sample: &crate::logs::Sample) -> f64 {
    let interval = if sample.interval_sec > 0.0 {
        sample.interval_sec
    } else {
        1.0
    };
    sample.proc_bytes as f64 / interval
}

pub fn summarize(set: &LogSet) -> Summary {
    let proc_total: u64 = set.writes.iter().map(|w| w.bytes).sum();
    let disk_total: u64 = set.samples.iter().filter_map(|s| s.disk_bytes).sum();
    let reference: Vec<_> = set
        .samples
        .iter()
        .filter(|s| s.disk_bytes.is_some())
        .collect();
    let mut covered_hours = 0.0;
    let mut can_scale = false;
    let mut gb_per_day = None;
    if !reference.is_empty() {
        let first = reference.iter().map(|s| s.ts_utc).min().unwrap();
        let last = reference.iter().map(|s| s.ts_utc).max().unwrap();
        let intervals: Vec<f64> = reference
            .iter()
            .map(|s| s.interval_sec)
            .filter(|v| *v > 0.0)
            .collect();
        let mean_interval = if intervals.is_empty() {
            0.0
        } else {
            intervals.iter().sum::<f64>() / intervals.len() as f64
        };
        covered_hours = (last - first).num_seconds() as f64 / 3600.0 + mean_interval / 3600.0;
        can_scale = covered_hours >= 0.5;
        if can_scale {
            gb_per_day = Some(disk_total as f64 * 24.0 / covered_hours / (1u64 << 30) as f64);
        }
    }

    let mut peak_rate = 0.0;
    let mut peak_at = None;
    let mut latest_ts = None;
    for sample in &set.samples {
        let rate = physical_rate(sample);
        if rate > peak_rate {
            peak_rate = rate;
            peak_at = Some(sample.ts_local);
        }
        if sample.disk_bytes.is_some() {
            latest_ts = Some(sample.ts_local);
        }
    }
    let avg_rate = if covered_hours > 0.0 {
        disk_total as f64 / (covered_hours * 3600.0)
    } else {
        0.0
    };

    let mut hour_rates: Vec<f64> = by_hour(set)
        .into_iter()
        .filter(|h| h.disk_bytes > 0)
        .map(|h| h.disk_bytes as f64 / 3600.0)
        .collect();
    hour_rates.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let usual_rate = if hour_rates.is_empty() {
        avg_rate
    } else {
        hour_rates[hour_rates.len() / 2]
    };

    Summary {
        proc_total,
        disk_total,
        unattributed: disk_total as i64 - proc_total as i64,
        covered_hours,
        can_scale,
        gb_per_day,
        peak_rate,
        peak_at,
        avg_rate,
        usual_rate,
        latest_ts,
        sample_count: set.samples.len(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct DailyWriteMetrics {
    pub today_gb: f64,
    pub total_gb: f64,
    pub avg_daily_gb: f64,
    pub active_days: usize,
}

/// Computes today's GB written, total GB written, and average daily GB written
/// from the logged physical disk samples (falling back to process writes if no
/// physical disk samples exist).
pub fn daily_write_metrics(set: &LogSet) -> DailyWriteMetrics {
    let mut by_day: BTreeMap<chrono::NaiveDate, u64> = BTreeMap::new();
    let mut has_disk = false;
    for sample in &set.samples {
        if let Some(bytes) = sample.disk_bytes {
            has_disk = true;
            *by_day.entry(sample.ts_local.date()).or_insert(0) += bytes;
        }
    }
    if !has_disk {
        for write in &set.writes {
            *by_day.entry(write.ts_local.date()).or_insert(0) += write.bytes;
        }
    }

    let bytes_per_gb = (1u64 << 30) as f64;
    let total_bytes: u64 = by_day.values().sum();
    let total_gb = total_bytes as f64 / bytes_per_gb;
    let today = chrono::Local::now().date_naive();
    let today_gb = by_day.get(&today).copied().unwrap_or(0) as f64 / bytes_per_gb;
    let active_days = by_day.len();
    let avg_daily_gb = if active_days > 0 {
        total_gb / active_days as f64
    } else {
        0.0
    };

    DailyWriteMetrics {
        today_gb,
        total_gb,
        avg_daily_gb,
        active_days,
    }
}

#[derive(Clone, Debug, Default)]
pub struct LifespanEstimate {
    pub remaining_years: Option<f64>,
    pub remaining_days: Option<f64>,
    pub remaining_tbw: Option<f64>,
    pub basis: &'static str,
}

/// Estimates remaining SSD lifespan using SMART wear/endurance and average daily GB written.
pub fn estimate_ssd_lifespan(
    wear_percent: Option<f64>,
    power_on_hours: Option<f64>,
    total_host_writes_bytes: Option<u64>,
    rated_tbw_tb: Option<f64>,
    avg_daily_gb: f64,
) -> LifespanEstimate {
    let bytes_per_tb = (1u64 << 40) as f64;
    let written_tb = total_host_writes_bytes.map(|b| b as f64 / bytes_per_tb);

    let effective_rated_tbw = rated_tbw_tb.or_else(|| {
        let w = wear_percent?;
        let wt = written_tb?;
        if w > 0.0 && w < 100.0 && wt > 0.0 {
            Some(wt / (w / 100.0))
        } else {
            None
        }
    });

    if let (Some(rated), Some(wt)) = (effective_rated_tbw, written_tb) {
        let remaining_tbw = (rated - wt).max(0.0);
        if avg_daily_gb > 0.0 {
            let remaining_days = (remaining_tbw * 1024.0) / avg_daily_gb;
            return LifespanEstimate {
                remaining_years: Some(remaining_days / 365.25),
                remaining_days: Some(remaining_days),
                remaining_tbw: Some(remaining_tbw),
                basis: "TBW & daily write rate",
            };
        }
        return LifespanEstimate {
            remaining_years: None,
            remaining_days: None,
            remaining_tbw: Some(remaining_tbw),
            basis: "TBW remaining (no daily write rate)",
        };
    }

    if let (Some(wear), Some(hours)) = (wear_percent, power_on_hours) {
        if wear > 0.0 && wear < 100.0 && hours > 0.0 {
            let total_life_hours = hours / (wear / 100.0);
            let remaining_hours = (total_life_hours - hours).max(0.0);
            return LifespanEstimate {
                remaining_years: Some(remaining_hours / 8760.0),
                remaining_days: Some(remaining_hours / 24.0),
                remaining_tbw: None,
                basis: "SMART wear & power-on hours",
            };
        }
    }

    LifespanEstimate {
        remaining_years: None,
        remaining_days: None,
        remaining_tbw: None,
        basis: "Insufficient SMART or write data",
    }
}

#[cfg(test)]
pub fn by_process(set: &LogSet, top: usize) -> Vec<ProcessTotal> {
    let mut totals: BTreeMap<&str, u64> = BTreeMap::new();
    for write in &set.writes {
        *totals.entry(&write.name).or_default() += write.bytes;
    }
    let grand: u64 = totals.values().sum();
    let mut rows: Vec<ProcessTotal> = totals
        .into_iter()
        .map(|(name, bytes)| ProcessTotal {
            name: name.to_owned(),
            pct: if grand > 0 {
                100.0 * bytes as f64 / grand as f64
            } else {
                0.0
            },
            bytes,
        })
        .collect();
    rows.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    rows.truncate(top);
    rows
}

pub fn by_hour(set: &LogSet) -> Vec<HourBucket> {
    let mut hours: BTreeMap<NaiveDateTime, HourBucket> = BTreeMap::new();
    for sample in &set.samples {
        let hour = truncate_hour(sample.ts_local);
        let bucket = hours.entry(hour).or_insert_with(|| HourBucket {
            hour_local: hour,
            disk_bytes: 0,
            proc_bytes: 0,
            top_process: None,
        });
        bucket.disk_bytes += sample.disk_bytes.unwrap_or(0);
    }
    let mut by_name: BTreeMap<NaiveDateTime, BTreeMap<&str, u64>> = BTreeMap::new();
    for write in &set.writes {
        let hour = truncate_hour(write.ts_local);
        let bucket = hours.entry(hour).or_insert_with(|| HourBucket {
            hour_local: hour,
            disk_bytes: 0,
            proc_bytes: 0,
            top_process: None,
        });
        bucket.proc_bytes += write.bytes;
        *by_name
            .entry(hour)
            .or_default()
            .entry(&write.name)
            .or_default() += write.bytes;
    }
    for (hour, bucket) in hours.iter_mut() {
        bucket.top_process = by_name.get(hour).and_then(|names| {
            names
                .iter()
                .max_by_key(|(_, bytes)| **bytes)
                .map(|(name, _)| (*name).to_owned())
        });
    }
    hours.into_values().collect()
}

fn command_for(set: &LogSet, pid: u32, start: &str) -> String {
    set.commands
        .get(&format!("{pid}|{start}"))
        .cloned()
        .unwrap_or_default()
}

pub fn build(set: &LogSet) -> Dashboard {
    let summary = summarize(set);
    let covered_seconds = (summary.covered_hours * 3600.0).max(1.0);

    let intervals: HashMap<NaiveDateTime, f64> = set
        .samples
        .iter()
        .map(|s| {
            (
                s.ts_utc,
                if s.interval_sec > 0.0 {
                    s.interval_sec
                } else {
                    1.0
                },
            )
        })
        .collect();

    let mut points: Vec<ChartPoint> = Vec::new();
    let mut peak_processes = Vec::new();
    for sample in &set.samples {
        let physical = physical_rate(sample);
        let process = process_rate(sample);
        if sample.disk_bytes.is_some() || sample.proc_bytes > 0 {
            let top_process = sample
                .proc_rows
                .iter()
                .max_by_key(|w| w.bytes)
                .map(|w| w.name.clone());
            points.push(ChartPoint {
                ts_local: sample.ts_local,
                physical,
                process,
                physical_bytes: sample.disk_bytes.unwrap_or(0),
                process_bytes: sample.proc_bytes,
                top_process,
            });
        }
    }
    if let Some(peak_ts) = summary.peak_at {
        if let Some(sample) = set.samples.iter().find(|s| s.ts_local == peak_ts) {
            let mut rows: Vec<&crate::logs::ProcWrite> = sample.proc_rows.iter().collect();
            rows.sort_by_key(|row| std::cmp::Reverse(row.bytes));
            peak_processes = rows
                .iter()
                .take(3)
                .map(|w| w.name.clone())
                .collect::<Vec<_>>();
            peak_processes.dedup();
        }
    }

    struct AppAgg {
        name: String,
        bytes: u64,
        peak_rate: f64,
        instances: std::collections::HashSet<(u32, String)>,
        top_pid: u32,
        top_bytes: u64,
        category: Category,
    }
    let mut app_map: HashMap<String, AppAgg> = HashMap::new();
    for write in &set.writes {
        let interval = intervals.get(&write.ts_utc).copied().unwrap_or(1.0);
        let rate = write.bytes as f64 / interval;
        let command = command_for(set, write.pid, &write.start);
        let category = classify(&write.name, &command);
        let entry = app_map.entry(write.name.clone()).or_insert_with(|| AppAgg {
            name: write.name.clone(),
            bytes: 0,
            peak_rate: 0.0,
            instances: std::collections::HashSet::new(),
            top_pid: write.pid,
            top_bytes: 0,
            category,
        });
        entry.bytes += write.bytes;
        entry.peak_rate = entry.peak_rate.max(rate);
        entry.instances.insert((write.pid, write.start.clone()));
        if write.bytes > entry.top_bytes {
            entry.top_bytes = write.bytes;
            entry.top_pid = write.pid;
        }
        entry.category = category;
    }
    let mut apps: Vec<AppRow> = app_map
        .into_values()
        .map(|app| AppRow {
            category: app.category,
            name: app.name,
            bytes: app.bytes,
            share_pct: if summary.proc_total > 0 {
                100.0 * app.bytes as f64 / summary.proc_total as f64
            } else {
                0.0
            },
            peak_rate: app.peak_rate,
            avg_rate: app.bytes as f64 / covered_seconds,
            write_ops: app.bytes as f64 / covered_seconds / (32.0 * 1024.0),
            top_pid: app.top_pid,
            instances: app.instances.len(),
        })
        .collect();
    apps.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));

    let mut category_bytes: HashMap<DonutGroup, u64> = HashMap::new();
    let mut browser_bytes = 0;
    let mut search_bytes = 0;
    let mut telemetry_bytes = 0;
    for app in &apps {
        *category_bytes.entry(app.category.donut()).or_default() += app.bytes;
        match app.category {
            Category::Browser => browser_bytes += app.bytes,
            Category::Search => search_bytes += app.bytes,
            _ => {}
        }
        let n = app.name.to_ascii_lowercase();
        if n.contains("diagtrack") || n.contains("compattelrunner") {
            telemetry_bytes += app.bytes;
        }
    }
    let categories = DonutGroup::ALL
        .iter()
        .map(|group| {
            let bytes = category_bytes.get(group).copied().unwrap_or(0);
            CategorySlice {
                group: *group,
                label: group.label(),
                bytes,
                pct: if summary.proc_total > 0 {
                    100.0 * bytes as f64 / summary.proc_total as f64
                } else {
                    0.0
                },
            }
        })
        .collect();

    let hours = by_hour(set);
    let mut spikes = hours.clone();
    if spikes.len() > 24 {
        spikes = spikes.split_off(spikes.len() - 24);
    }

    let mut rhythm = [0u64; 24];
    let mut hour_top: [Option<(String, u64)>; 24] = std::array::from_fn(|_| None);
    for hour in &hours {
        let h = hour.hour_local.hour() as usize;
        rhythm[h] += hour.disk_bytes.max(hour.proc_bytes);
        if let Some(proc) = &hour.top_process {
            let bytes = hour.proc_bytes;
            let slot = &mut hour_top[h];
            if slot.as_ref().map(|(_, b)| bytes > *b).unwrap_or(true) {
                *slot = Some((proc.clone(), bytes));
            }
        }
    }
    let rhythm_peak_hour = rhythm
        .iter()
        .enumerate()
        .max_by_key(|(_, v)| **v)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let rhythm_peak_process = hour_top[rhythm_peak_hour].as_ref().map(|(n, _)| n.clone());

    let counts = FilterCounts {
        all: apps.len(),
        services: apps
            .iter()
            .filter(|a| {
                matches!(
                    a.category,
                    Category::Service | Category::Search | Category::Virtual
                )
            })
            .count(),
        apps: apps
            .iter()
            .filter(|a| {
                matches!(
                    a.category,
                    Category::Browser | Category::Developer | Category::Other
                )
            })
            .count(),
        system: apps
            .iter()
            .filter(|a| a.category == Category::System)
            .count(),
    };

    let active_app = set
        .samples
        .iter()
        .rev()
        .find(|s| !s.proc_rows.is_empty())
        .and_then(|sample| {
            let interval = if sample.interval_sec > 0.0 {
                sample.interval_sec
            } else {
                1.0
            };
            sample
                .proc_rows
                .iter()
                .max_by_key(|w| w.bytes)
                .map(|w| (w.name.clone(), w.bytes as f64 / interval))
        });

    Dashboard {
        summary,
        apps,
        points,
        spikes,
        categories,
        rhythm,
        rhythm_peak_hour,
        rhythm_peak_process,
        active_app,
        peak_processes,
        counts,
        browser_bytes,
        search_bytes,
        telemetry_bytes,
        bad_rows: set.bad_rows,
    }
}

pub fn fmt_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * KIB;
    const GIB: f64 = 1024.0 * MIB;
    const TIB: f64 = 1024.0 * GIB;
    let b = bytes as f64;
    if b >= TIB {
        format!("{:.2} TB", b / TIB)
    } else if b >= GIB {
        format!("{:.2} GB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn split_bytes(bytes: u64) -> (String, &'static str) {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * KIB;
    const GIB: f64 = 1024.0 * MIB;
    const TIB: f64 = 1024.0 * GIB;
    let b = bytes as f64;
    if b >= TIB {
        (format!("{:.2}", b / TIB), "TB")
    } else if b >= GIB {
        (format!("{:.2}", b / GIB), "GB")
    } else if b >= MIB {
        (format!("{:.1}", b / MIB), "MB")
    } else if b >= KIB {
        (format!("{:.0}", b / KIB), "KB")
    } else {
        (format!("{bytes}"), "B")
    }
}

pub fn split_rate(rate: f64) -> (String, &'static str) {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * KIB;
    if !rate.is_finite() || rate <= 0.0 {
        ("0".to_owned(), "B/s")
    } else if rate >= MIB {
        let value = rate / MIB;
        (
            if value >= 10.0 {
                format!("{value:.1}")
            } else {
                format!("{value:.2}")
            },
            "MB/s",
        )
    } else if rate >= KIB {
        (format!("{:.1}", rate / KIB), "KB/s")
    } else {
        (format!("{rate:.0}"), "B/s")
    }
}

pub fn fmt_rate_precise(rate: f64) -> String {
    let (value, unit) = split_rate(rate);
    format!("{value} {unit}")
}

pub fn fmt_rate(rate: f64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * KIB;
    if rate >= MIB {
        let value = rate / MIB;
        if value >= 100.0 {
            format!("{value:.0} MB/s")
        } else {
            fmt_rate_precise(rate)
        }
    } else if rate >= KIB {
        let value = rate / KIB;
        if value >= 100.0 {
            format!("{value:.0} KB/s")
        } else {
            fmt_rate_precise(rate)
        }
    } else {
        fmt_rate_precise(rate)
    }
}

pub fn fmt_duration(hours: f64) -> String {
    if hours >= 1.0 {
        format!("{hours:.1} h")
    } else {
        format!("{:.0} min", hours * 60.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logs::{ProcWrite, Sample};
    use chrono::NaiveDateTime;

    fn ts(minute: u32) -> NaiveDateTime {
        NaiveDateTime::parse_from_str("2026-11-30 10:00:00", "%Y-%m-%d %H:%M:%S").unwrap()
            + chrono::Duration::minutes(minute as i64)
    }

    fn sample(minute: u32, disk: Option<u64>, proc: u64, interval: f64) -> Sample {
        Sample {
            ts_utc: ts(minute),
            ts_local: ts(minute),
            interval_sec: interval,
            disk_bytes: disk,
            disk_rate: disk.map(|b| (b as f64 / interval) as u64),
            proc_bytes: proc,
            unattributed: disk.map(|b| b as i64 - proc as i64),
            proc_rows: Vec::new(),
        }
    }

    fn write(minute: u32, name: &str, bytes: u64) -> ProcWrite {
        ProcWrite {
            ts_utc: ts(minute),
            ts_local: ts(minute),
            pid: 1,
            name: name.to_owned(),
            start: "2026-11-29 00:00:00".to_owned(),
            bytes,
        }
    }

    fn set(samples: Vec<Sample>, writes: Vec<ProcWrite>) -> LogSet {
        LogSet {
            samples,
            writes,
            commands: Default::default(),
            bad_rows: 0,
        }
    }

    #[test]
    fn disk_and_process_totals_match_fixture() {
        let data = set(
            vec![
                sample(0, Some(100), 40, 10.0),
                sample(1, Some(200), 60, 10.0),
            ],
            vec![write(0, "a.exe", 40), write(1, "b.exe", 60)],
        );
        let s = summarize(&data);
        assert_eq!(s.disk_total, 300);
        assert_eq!(s.proc_total, 100);
        assert_eq!(s.unattributed, 200);
    }

    #[test]
    fn writer_shares_use_process_bytes_even_when_physical_writes_differ() {
        for disk in [None, Some(0), Some(25), Some(500)] {
            let dashboard = build(&set(
                vec![sample(0, disk, 100, 10.0)],
                vec![write(0, "a", 60), write(0, "b", 40)],
            ));
            assert_eq!(dashboard.summary.proc_total, 100);
            assert_eq!(dashboard.apps[0].share_pct, 60.0);
            assert_eq!(dashboard.apps[1].share_pct, 40.0);
        }
    }

    #[test]
    fn no_extrapolation_under_thirty_minutes() {
        let data = set(
            vec![
                sample(0, Some(100), 50, 10.0),
                sample(10, Some(200), 50, 10.0),
            ],
            vec![],
        );
        let s = summarize(&data);
        assert!(!s.can_scale);
        assert_eq!(s.gb_per_day, None);
    }

    #[test]
    fn coverage_uses_disk_timestamps_plus_one_interval() {
        let data = set(
            vec![
                sample(0, Some(100), 10, 600.0),
                sample(60, None, 10, 600.0),
                sample(120, Some(200), 10, 600.0),
            ],
            vec![],
        );
        let s = summarize(&data);
        assert!((s.covered_hours - (2.0 + 600.0 / 3600.0)).abs() < 1e-9);
    }

    #[test]
    fn hour_buckets_use_local_time_and_pick_top_process() {
        let data = set(
            vec![
                sample(0, Some(100), 100, 10.0),
                sample(60, Some(200), 200, 10.0),
            ],
            vec![
                write(0, "a.exe", 40),
                write(5, "b.exe", 60),
                write(60, "c.exe", 200),
            ],
        );
        let hours = by_hour(&data);
        assert_eq!(hours.len(), 2);
        assert_eq!(hours[0].top_process.as_deref(), Some("b.exe"));
        assert_eq!(hours[0].disk_bytes, 100);
        assert_eq!(hours[1].top_process.as_deref(), Some("c.exe"));
    }

    #[test]
    fn proc_only_rows_do_not_scale() {
        let data = set(
            vec![sample(0, None, 400, 10.0), sample(10, None, 600, 10.0)],
            vec![write(0, "a.exe", 400)],
        );
        let s = summarize(&data);
        assert_eq!(s.covered_hours, 0.0);
        assert!(!s.can_scale);
        assert_eq!(s.gb_per_day, None);
        assert_eq!(s.disk_total, 0);
        assert_eq!(s.proc_total, 400);
    }

    #[test]
    fn by_process_sorts_descending_and_limits() {
        let data = set(
            vec![],
            vec![
                write(0, "a.exe", 100),
                write(1, "b.exe", 300),
                write(2, "c.exe", 200),
            ],
        );
        let top = by_process(&data, 2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].name, "b.exe");
        assert_eq!(top[0].bytes, 300);
        assert!((top[0].pct - 50.0).abs() < 1e-9);
    }

    #[test]
    fn categories_are_stable() {
        assert_eq!(classify("chrome.exe", ""), Category::Browser);
        assert_eq!(classify("SearchIndexer.exe", ""), Category::Search);
        assert_eq!(classify("System", ""), Category::System);
        assert_eq!(classify("DiagTrack", ""), Category::Service);
        assert_eq!(classify("Code.exe", ""), Category::Developer);
        assert_eq!(classify("vmmemWSL", ""), Category::Virtual);
    }

    #[test]
    fn macos_processes_use_the_same_dashboard_categories() {
        assert_eq!(
            classify("Google Chrome Helper (Renderer)", ""),
            Category::Browser
        );
        assert_eq!(
            classify("com.apple.WebKit.WebContent", ""),
            Category::Browser
        );
        assert_eq!(classify("mdworker_shared", ""), Category::Search);
        assert_eq!(classify("kernel_task", ""), Category::System);
        assert_eq!(classify("launchd", ""), Category::Service);
        assert_eq!(classify("Xcode", ""), Category::Developer);
        assert_eq!(classify("node", ""), Category::Developer);
    }

    #[test]
    fn dashboard_rows_and_peak() {
        let mut data = set(
            vec![
                sample(0, Some(100), 40, 10.0),
                sample(1, Some(200), 60, 10.0),
            ],
            vec![
                write(0, "chrome.exe", 40),
                write(1, "SearchIndexer.exe", 60),
            ],
        );
        let dash = build(&data);
        assert_eq!(dash.apps.len(), 2);
        assert_eq!(dash.summary.peak_rate, 20.0);
        assert_eq!(dash.rhythm.iter().sum::<u64>(), 300);
        let _ = &mut data.commands;
    }
}
