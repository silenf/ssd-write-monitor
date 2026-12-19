use crate::logs::LogSet;
use crate::metrics::{build, fmt_bytes, fmt_rate, split_bytes};
use chrono::Local;
use std::fs;
use std::path::{Path, PathBuf};

fn stamp() -> String {
    Local::now().format("%Y%m%d-%H%M%S").to_string()
}

fn export_dir(log_dir: &Path) -> Result<PathBuf, String> {
    let dir = log_dir.join("exports");
    fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    Ok(dir)
}

pub fn export_series(set: &LogSet, log_dir: &Path) -> Result<PathBuf, String> {
    let dir = export_dir(log_dir)?;
    let path = dir.join(format!("observatory-chart-{}.csv", stamp()));
    let mut out = String::from(
        "timestamp_local,physical_bytes,process_bytes,interval_sec,physical_bytes_per_sec,process_bytes_per_sec\n",
    );
    for sample in &set.samples {
        let interval = if sample.interval_sec > 0.0 {
            sample.interval_sec
        } else {
            1.0
        };
        let physical = sample
            .disk_rate
            .map(|v| v as f64)
            .or_else(|| sample.disk_bytes.map(|v| v as f64 / interval))
            .unwrap_or(0.0);
        out.push_str(&format!(
            "{},{},{},{:.3},{:.3},{:.3}\n",
            sample.ts_local.format("%Y-%m-%d %H:%M:%S"),
            sample.disk_bytes.unwrap_or(0),
            sample.proc_bytes,
            interval,
            physical,
            sample.proc_bytes as f64 / interval
        ));
    }
    fs::write(&path, out).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(path)
}

pub fn export_log(set: &LogSet, log_dir: &Path) -> Result<PathBuf, String> {
    let dir = export_dir(log_dir)?;
    let path = dir.join(format!("observatory-log-{}.csv", stamp()));
    let mut out = String::from("kind,timestamp_local,pid,name,start,bytes,interval_sec\n");
    for sample in &set.samples {
        out.push_str(&format!(
            "sample,{},,,,{},{:.3}\n",
            sample.ts_local.format("%Y-%m-%d %H:%M:%S"),
            sample.disk_bytes.unwrap_or(0),
            sample.interval_sec
        ));
    }
    for write in &set.writes {
        out.push_str(&format!(
            "process,{},{},{},{},{},0\n",
            write.ts_local.format("%Y-%m-%d %H:%M:%S"),
            write.pid,
            write.name.replace(',', " "),
            write.start.replace(',', " "),
            write.bytes
        ));
    }
    fs::write(&path, out).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(path)
}

pub fn export_report(set: &LogSet, log_dir: &Path) -> Result<PathBuf, String> {
    let dir = export_dir(log_dir)?;
    let path = dir.join(format!("observatory-report-{}.html", stamp()));
    let dash = build(set);
    let mut rows = String::new();
    for app in dash.apps.iter().take(24) {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{:.1}%</td><td>{}</td></tr>",
            html(&app.name),
            html(app.category.label()),
            app.share_pct,
            fmt_bytes(app.bytes)
        ));
    }
    let mut cats = String::new();
    for slice in &dash.categories {
        cats.push_str(&format!(
            "<tr><td>{}</td><td>{:.1}%</td><td>{}</td></tr>",
            html(slice.label),
            slice.pct,
            fmt_bytes(slice.bytes)
        ));
    }
    let (total_value, total_unit) = split_bytes(dash.summary.disk_total);
    let html_doc = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Observatory report</title><style>\
body{{background:#051424;color:#d4e4fa;font:13px Inter,Arial,sans-serif;margin:32px;}}\
h1{{font-size:24px;margin:0 0 4px}}p{{color:#87929a}}\
.cards{{display:grid;grid-template-columns:repeat(4,1fr);gap:16px;margin:24px 0}}\
.card{{background:#0d1c2d;border:1px solid #3e484f;border-radius:8px;padding:16px}}\
.card span{{color:#87929a;font-size:11px;text-transform:uppercase}}\
.card b{{display:block;font:500 28px 'JetBrains Mono',monospace;margin-top:8px}}\
table{{width:100%;border-collapse:collapse;background:#0d1c2d;border:1px solid #3e484f;margin:12px 0 24px}}\
th,td{{text-align:left;padding:9px 12px;border-bottom:1px solid #1c2b3c}}\
th{{color:#87929a;font-size:11px;text-transform:uppercase}}td:last-child{{text-align:right;font-family:'JetBrains Mono',monospace}}\
</style></head><body><h1>Observatory report</h1><p>Generated {} — SSD wear &amp; telemetry</p>\
<div class=\"cards\"><div class=\"card\"><span>Total written</span><b>{} {}</b></div>\
<div class=\"card\"><span>Process writes</span><b>{}</b></div>\
<div class=\"card\"><span>Peak speed</span><b>{}</b></div>\
<div class=\"card\"><span>Daily projection</span><b>{}</b></div></div>\
<h2>Top writers</h2><table><tr><th>Application</th><th>Category</th><th>Share</th><th>Written</th></tr>{}</table>\
<h2>Write breakdown</h2><table><tr><th>Category</th><th>Share</th><th>Bytes</th></tr>{}</table>\
<h2>Processes</h2><table><tr><th>Process</th><th>PID</th><th>Speed</th><th>Written</th></tr>{}</table>\
<p>Coverage {:.1} h · {} samples · generated from {}.</p></body></html>",
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        total_value,
        total_unit,
        fmt_bytes(dash.summary.proc_total),
        fmt_rate(dash.summary.peak_rate),
        dash.summary
            .gb_per_day
            .map(|v| format!("{v:.1} GB/day"))
            .unwrap_or_else(|| "—".to_owned()),
        rows,
        cats,
        dash.apps
            .iter()
            .take(40)
            .map(|r| format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                html(&r.name),
                r.top_pid,
                fmt_rate(r.avg_rate),
                fmt_bytes(r.bytes)
            ))
            .collect::<String>(),
        dash.summary.covered_hours,
        dash.summary.sample_count,
        html(&set.samples.first().map(|s| s.ts_local.format("%Y-%m-%d").to_string()).unwrap_or_else(|| "no data".to_owned()))
    );
    fs::write(&path, html_doc).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(path)
}

fn html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
