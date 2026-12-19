use chrono::NaiveDateTime;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct ProcWrite {
    pub ts_utc: NaiveDateTime,
    pub ts_local: NaiveDateTime,
    pub pid: u32,
    pub name: String,
    pub start: String,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct Sample {
    pub ts_utc: NaiveDateTime,
    pub ts_local: NaiveDateTime,
    pub interval_sec: f64,
    pub disk_bytes: Option<u64>,
    pub disk_rate: Option<u64>,
    pub proc_bytes: u64,
    #[allow(dead_code)]
    pub unattributed: Option<i64>,
    pub proc_rows: Vec<ProcWrite>,
}

#[derive(Clone, Debug, Default)]
pub struct LogSet {
    pub samples: Vec<Sample>,
    pub writes: Vec<ProcWrite>,
    pub commands: HashMap<String, String>,
    pub bad_rows: usize,
}

#[derive(Debug)]
pub enum LoadError {
    Io(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for LoadError {}

fn parse_ts(value: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").ok()
}

fn median_positive_interval(samples: &[Sample]) -> f64 {
    let mut intervals: Vec<f64> = samples
        .iter()
        .map(|s| s.interval_sec)
        .filter(|v| *v > 0.0)
        .collect();
    if intervals.is_empty() {
        return 1.0;
    }
    intervals.sort_by(|a, b| a.partial_cmp(b).expect("positive finite interval"));
    let mid = intervals.len() / 2;
    if intervals.len().is_multiple_of(2) {
        (intervals[mid - 1] + intervals[mid]) / 2.0
    } else {
        intervals[mid]
    }
}

fn matching_files(dir: &Path, prefix: &str) -> Result<Vec<std::path::PathBuf>, LoadError> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| LoadError::Io(e.to_string()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".csv"))
        })
        .collect();
    files.sort();
    Ok(files)
}

pub fn latest_log_file(dir: &Path) -> Option<std::path::PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    (n.starts_with("disk-") || n.starts_with("proc-")) && n.ends_with(".csv")
                })
        })
        .collect();
    files.sort();
    files.pop()
}

pub fn load_logs(dir: &Path, since: NaiveDateTime) -> Result<LogSet, LoadError> {
    let mut set = LogSet::default();

    for path in matching_files(dir, "disk-")? {
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(true)
            .flexible(true)
            .trim(csv::Trim::All)
            .from_path(&path)
            .map_err(|e| LoadError::Io(e.to_string()))?;
        for record in reader.records() {
            let row = match record {
                Ok(row) => row,
                Err(_) => {
                    set.bad_rows += 1;
                    continue;
                }
            };
            if row.len() < 7 {
                set.bad_rows += 1;
                continue;
            }
            let Some(ts_utc) = parse_ts(&row[0]) else {
                set.bad_rows += 1;
                continue;
            };
            if ts_utc < since {
                continue;
            }
            let Ok(disk_bytes) = row[3].parse::<u64>() else {
                set.bad_rows += 1;
                continue;
            };
            let Ok(interval_sec) = row[2].parse::<f64>() else {
                set.bad_rows += 1;
                continue;
            };
            set.samples.push(Sample {
                ts_utc,
                ts_local: parse_ts(&row[1]).unwrap_or(ts_utc),
                interval_sec,
                disk_bytes: Some(disk_bytes),
                disk_rate: row[4].parse::<u64>().ok(),
                proc_bytes: row[5].parse::<u64>().unwrap_or(0),
                unattributed: row[6].parse::<i64>().ok(),
                proc_rows: Vec::new(),
            });
        }
    }

    for path in matching_files(dir, "proc-")? {
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(true)
            .flexible(true)
            .trim(csv::Trim::All)
            .from_path(&path)
            .map_err(|e| LoadError::Io(e.to_string()))?;
        for record in reader.records() {
            let row = match record {
                Ok(row) => row,
                Err(_) => {
                    set.bad_rows += 1;
                    continue;
                }
            };
            if row.len() < 7 {
                set.bad_rows += 1;
                continue;
            }
            let Some(ts_utc) = parse_ts(&row[0]) else {
                set.bad_rows += 1;
                continue;
            };
            if ts_utc < since {
                continue;
            }
            let Ok(pid) = row[3].parse::<u32>() else {
                set.bad_rows += 1;
                continue;
            };
            let Ok(bytes) = row[6].parse::<u64>() else {
                set.bad_rows += 1;
                continue;
            };
            if bytes == 0 {
                continue;
            }
            set.writes.push(ProcWrite {
                ts_utc,
                ts_local: parse_ts(&row[1]).unwrap_or(ts_utc),
                pid,
                name: row[4].to_owned(),
                start: row[5].to_owned(),
                bytes,
            });
        }
    }

    for path in matching_files(dir, "procs-")? {
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(true)
            .flexible(true)
            .trim(csv::Trim::All)
            .from_path(&path)
            .map_err(|e| LoadError::Io(e.to_string()))?;
        for record in reader.records() {
            let row = match record {
                Ok(row) => row,
                Err(_) => {
                    set.bad_rows += 1;
                    continue;
                }
            };
            if row.len() < 5 {
                set.bad_rows += 1;
                continue;
            }
            let key = format!("{}|{}", &row[1], &row[3]);
            set.commands.insert(key, row[4].to_owned());
        }
    }

    set.samples.sort_by_key(|s| s.ts_utc);
    let mut by_ts: HashMap<NaiveDateTime, usize> = HashMap::new();
    for (i, sample) in set.samples.iter().enumerate() {
        by_ts.insert(sample.ts_utc, i);
    }
    let proc_only_interval = median_positive_interval(&set.samples);
    let mut touched = HashSet::new();
    for write in &set.writes {
        let index = match by_ts.get(&write.ts_utc) {
            Some(index) => *index,
            None => {
                let index = set.samples.len();
                by_ts.insert(write.ts_utc, index);
                set.samples.push(Sample {
                    ts_utc: write.ts_utc,
                    ts_local: write.ts_local,
                    interval_sec: proc_only_interval,
                    disk_bytes: None,
                    disk_rate: None,
                    proc_bytes: 0,
                    unattributed: None,
                    proc_rows: Vec::new(),
                });
                index
            }
        };
        if touched.insert(index) {
            set.samples[index].proc_bytes = 0;
        }
        set.samples[index].proc_bytes += write.bytes;
        set.samples[index].proc_rows.push(write.clone());
    }
    set.samples.sort_by_key(|s| s.ts_utc);

    Ok(set)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDateTime;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    fn fixture_dir() -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("dwgui-test-{stamp}-{seq}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    fn ts(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    const DISK_HEAD: &str =
        "ts_utc,ts_local,interval_sec,disk_bytes_window,disk_bytes_per_sec,proc_bytes_window,unattributed_bytes\n";
    const PROC_HEAD: &str =
        "ts_utc,ts_local,interval_sec,pid,name,start,bytes_window,lifetime_bytes\n";
    const CMD_HEAD: &str = "ts_utc,pid,name,start,cmdline\n";

    #[test]
    fn parses_matching_rows_and_ignores_partial_last_line() {
        let dir = fixture_dir();
        fs::write(
            dir.join("disk-2026-11-30.csv"),
            format!(
                "{DISK_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,104857600,10485760,52428800,52428800\n\
                 2026-11-30 10:00:10,2026-11-30 11:00:10,10,209715200,20971520,104857600,104857600\n\
                 2026-11-30 10:00:20,2026-11-30 11:00:20,10,123"
            ),
        )
        .unwrap();
        let since = ts("2026-11-30 00:00:00");
        let set = load_logs(&dir, since).unwrap();
        assert_eq!(set.samples.len(), 2);
        assert_eq!(set.bad_rows, 1);
        assert_eq!(set.samples[1].disk_bytes, Some(209_715_200));
        cleanup(&dir);
    }

    #[test]
    fn keeps_missing_disk_rows_as_none() {
        let dir = fixture_dir();
        fs::write(
            dir.join("proc-2026-11-30.csv"),
            format!("{PROC_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,42,chrome.exe,2026-11-29 09:00:00,4096,999999\n"),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        assert_eq!(set.samples.len(), 1);
        assert_eq!(set.samples[0].disk_bytes, None);
        assert_eq!(set.samples[0].proc_bytes, 4096);
        cleanup(&dir);
    }

    #[test]
    fn filters_by_utc_window_and_sorts_across_daily_files() {
        let dir = fixture_dir();
        fs::write(
            dir.join("disk-2026-11-30.csv"),
            format!(
                "{DISK_HEAD}2026-11-30 10:00:10,2026-11-30 11:00:10,10,300,30,100,200\n\
                 2026-11-30 10:00:00,2026-11-30 11:00:00,10,200,20,100,100"
            ),
        )
        .unwrap();
        fs::write(
            dir.join("disk-2026-12-01.csv"),
            format!("{DISK_HEAD}2026-12-01 01:00:00,2026-12-01 02:00:00,10,100,10,50,50\n"),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-12-01 00:00:00")).unwrap();
        assert_eq!(set.samples.len(), 1);
        assert_eq!(set.samples[0].ts_utc, ts("2026-12-01 01:00:00"));
        cleanup(&dir);
    }

    #[test]
    fn handles_pid_reuse_as_distinct_keys() {
        let dir = fixture_dir();
        fs::write(
            dir.join("proc-2026-11-30.csv"),
            format!(
                "{PROC_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,7,old.exe,2026-11-29 08:00:00,100,500\n\
                 2026-11-30 10:00:00,2026-11-30 11:00:00,10,7,new.exe,2026-11-30 09:30:00,200,200"
            ),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        assert_eq!(set.writes.len(), 2);
        assert_ne!(set.writes[0].start, set.writes[1].start);
        cleanup(&dir);
    }

    #[test]
    fn malformed_number_is_skipped_not_fatal() {
        let dir = fixture_dir();
        fs::write(
            dir.join("proc-2026-11-30.csv"),
            format!(
                "{PROC_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,1,bad.exe,0,not-a-number,9\n\
                 2026-11-30 10:00:00,2026-11-30 11:00:00,10,2,good.exe,0,2048,2048"
            ),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        assert_eq!(set.writes.len(), 1);
        assert_eq!(set.writes[0].name, "good.exe");
        assert_eq!(set.bad_rows, 1);
        cleanup(&dir);
    }

    #[test]
    fn proc_only_sample_uses_write_local_time_and_median_interval() {
        let dir = fixture_dir();
        fs::write(
            dir.join("disk-2026-11-30.csv"),
            format!(
                "{DISK_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,100,10,50,50\n\
                 2026-11-30 10:00:20,2026-11-30 11:00:20,20,200,20,100,100\n"
            ),
        )
        .unwrap();
        fs::write(
            dir.join("proc-2026-11-30.csv"),
            format!("{PROC_HEAD}2026-11-30 10:00:10,2026-11-30 11:00:10,10,42,chrome.exe,2026-11-29 09:00:00,4096,999999\n"),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        let proc_only = set
            .samples
            .iter()
            .find(|s| s.ts_utc == ts("2026-11-30 10:00:10"))
            .unwrap();
        assert_eq!(proc_only.disk_bytes, None);
        assert_eq!(proc_only.ts_local, ts("2026-11-30 11:00:10"));
        assert_eq!(proc_only.interval_sec, 15.0);
        cleanup(&dir);
    }

    #[test]
    fn proc_only_sample_falls_back_to_one_second_interval() {
        let dir = fixture_dir();
        fs::write(
            dir.join("proc-2026-11-30.csv"),
            format!("{PROC_HEAD}2026-11-30 10:00:10,2026-11-30 11:00:10,10,42,chrome.exe,2026-11-29 09:00:00,4096,999999\n"),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        assert_eq!(set.samples.len(), 1);
        assert_eq!(set.samples[0].ts_local, ts("2026-11-30 11:00:10"));
        assert_eq!(set.samples[0].interval_sec, 1.0);
        cleanup(&dir);
    }

    #[test]
    fn samples_stay_chronological_when_proc_only_tick_inserted_mid_window() {
        let dir = fixture_dir();
        fs::write(
            dir.join("disk-2026-11-30.csv"),
            format!(
                "{DISK_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,100,10,50,50\n\
                 2026-11-30 10:00:20,2026-11-30 11:00:20,10,200,20,100,100\n"
            ),
        )
        .unwrap();
        fs::write(
            dir.join("proc-2026-11-30.csv"),
            format!("{PROC_HEAD}2026-11-30 10:00:10,2026-11-30 11:00:10,10,42,chrome.exe,2026-11-29 09:00:00,4096,999999\n"),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        let stamps: Vec<_> = set.samples.iter().map(|s| s.ts_utc).collect();
        assert_eq!(
            stamps,
            vec![
                ts("2026-11-30 10:00:00"),
                ts("2026-11-30 10:00:10"),
                ts("2026-11-30 10:00:20"),
            ]
        );
        cleanup(&dir);
    }

    #[test]
    fn malformed_pid_is_skipped_and_counted() {
        let dir = fixture_dir();
        fs::write(
            dir.join("proc-2026-11-30.csv"),
            format!(
                "{PROC_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,not-a-pid,bad.exe,0,100,100\n\
                 2026-11-30 10:00:00,2026-11-30 11:00:00,10,5,good.exe,0,200,200\n"
            ),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        assert_eq!(set.writes.len(), 1);
        assert_eq!(set.writes[0].pid, 5);
        assert_eq!(set.bad_rows, 1);
        cleanup(&dir);
    }

    #[test]
    fn command_map_uses_pid_and_start_key() {
        let dir = fixture_dir();
        fs::write(
            dir.join("procs-2026-11-30.csv"),
            format!("{CMD_HEAD}2026-11-30 10:00:00,42,svchost.exe,2026-11-29 00:00:00,\"C:\\Windows\\svchost.exe -k net [services: Dhcp]\"\n"),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        assert_eq!(
            set.commands["42|2026-11-29 00:00:00"],
            "C:\\Windows\\svchost.exe -k net [services: Dhcp]"
        );
        cleanup(&dir);
    }

    #[test]
    fn proc_rows_replace_disk_proc_total() {
        let dir = fixture_dir();
        fs::write(
            dir.join("disk-2026-11-30.csv"),
            format!("{DISK_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,2048,204,1000,1000\n"),
        )
        .unwrap();
        fs::write(
            dir.join("proc-2026-11-30.csv"),
            format!(
                "{PROC_HEAD}2026-11-30 10:00:00,2026-11-30 11:00:00,10,42,chrome.exe,2026-11-29 09:00:00,400,400\n"
            ),
        )
        .unwrap();
        let set = load_logs(&dir, ts("2026-11-30 00:00:00")).unwrap();
        assert_eq!(set.samples.len(), 1);
        assert_eq!(set.samples[0].proc_bytes, 400);
        cleanup(&dir);
    }
}
