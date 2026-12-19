use super::*;
use crate::counters::Process;

fn snapshot(start: &str, bytes: u64, disk: Option<u64>) -> Snapshot {
    Snapshot {
        disk: disk.map(|bytes| DiskCounter {
            bytes,
            ..Default::default()
        }),
        processes: vec![Process {
            pid: 7,
            start: start.to_owned(),
            name: "Writer, App".to_owned(),
            bytes,
            command: r#""C:\My App\Writer, App" --test"#.to_owned(),
        }],
    }
}

#[test]
fn native_csv_round_trips_baseline_deltas_and_pid_reuse() {
    let dir = fixture_dir();
    let now = Local::now();
    let mut log = LogWriter::default();
    let mut write = |seconds, snap| {
        log.record(&dir, now + chrono::Duration::seconds(seconds), 2.0, snap)
            .unwrap();
    };
    write(0, snapshot("a", 1000, Some(5000)));
    write(2, snapshot("a", 1150, Some(5100)));
    write(4, snapshot("b", 7000, Some(5400)));
    write(6, snapshot("b", 7001, Some(5400)));
    let data = crate::logs::load_logs(&dir, chrono::NaiveDateTime::MIN).unwrap();
    assert_eq!(data.bad_rows, 0);
    assert_eq!(data.samples.len(), 3);
    assert_eq!(data.samples[0].disk_rate, Some(50));
    assert_eq!(data.samples[0].unattributed, Some(-50));
    assert_eq!(data.samples[1].proc_bytes, 0);
    assert_eq!(data.samples[2].disk_bytes, Some(0));
    assert_eq!(data.writes.len(), 2);
    assert_eq!(data.writes[0].name, "Writer, App");
    assert_eq!(data.writes[0].bytes, 150);
    assert_eq!(data.writes[1].bytes, 1);
    assert_eq!(data.commands["7|b"], r#""C:\My App\Writer, App" --test"#);
    let export = crate::export::export_log(&data, &dir).unwrap();
    let mut csv = csv::Reader::from_path(export).unwrap();
    let sample = csv.records().next().unwrap().unwrap();
    assert_eq!(sample[6].parse::<f64>().unwrap(), 2.0);
    drop(csv);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn gaps_and_resets_do_not_invent_writes() {
    let dir = fixture_dir();
    let mut log = LogWriter::default();
    let now = Local::now();
    for (index, (bytes, disk)) in [
        (10, Some(80)),
        (5, Some(6)),
        (7, None),
        (8, Some(92)),
        (8, Some(98)),
    ]
    .into_iter()
    .enumerate()
    {
        log.record(
            &dir,
            now + chrono::Duration::seconds(index as i64),
            1.0,
            snapshot("one", bytes, disk),
        )
        .unwrap();
    }
    let data = crate::logs::load_logs(&dir, chrono::NaiveDateTime::MIN).unwrap();
    assert_eq!(
        data.samples
            .iter()
            .filter_map(|s| s.disk_bytes)
            .collect::<Vec<_>>(),
        vec![6]
    );
    assert_eq!(
        data.writes.iter().map(|p| p.bytes).collect::<Vec<_>>(),
        vec![2, 1]
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn appending_separates_a_previous_record_without_a_newline() {
    let dir = fixture_dir();
    let path = dir.join("diagnostics.log");
    fs::write(&path, "kind,detail\r\nold,kept").unwrap();
    for value in ["new", "next"] {
        let mut writer = csv_file(&path, "kind,detail").unwrap();
        writer.serialize((value, "kept")).unwrap();
        writer.flush().unwrap();
    }
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "kind,detail\r\nold,kept\nnew,kept\nnext,kept\n"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn quitting_does_not_wait_indefinitely_for_a_stalled_provider() {
    let (requests, rx) = mpsc::channel();
    let (tx, events) = mpsc::channel();
    let (_hold, blocked) = mpsc::channel::<()>();
    let worker = thread::spawn(move || {
        assert!(matches!(rx.recv(), Ok(Request::Quit)));
        let _ = blocked.recv_timeout(Duration::from_secs(4));
        drop(tx);
    });
    let capture = Capture { requests, events };
    let start = Instant::now();
    drop(capture);
    assert!(start.elapsed() < Duration::from_secs(3));
    drop(_hold);
    worker.join().unwrap();
}

#[test]
fn a_failed_tick_is_retried_without_charging_the_gap_to_one_interval() {
    let dir = fixture_dir();
    let now = Local::now();
    let mut log = LogWriter::default();
    let mut tick =
        |second, result| log.tick(&dir, now + chrono::Duration::seconds(second), 1.0, result);
    assert!(tick(0, Ok(snapshot("one", 10, Some(20)))).unwrap());
    assert!(!tick(1, Err("provider unavailable".into())).unwrap());
    assert!(tick(2, Ok(snapshot("one", 900, Some(990)))).unwrap());
    assert!(tick(3, Ok(snapshot("one", 907, Some(1000)))).unwrap());
    assert!(!tick(4, Err("down".into())).unwrap());
    assert!(!tick(5, Err("down".into())).unwrap());
    assert!(tick(6, Err("down".into())).is_err());
    let data = crate::logs::load_logs(&dir, chrono::NaiveDateTime::MIN).unwrap();
    assert_eq!(data.samples.len(), 1);
    assert_eq!(data.samples[0].disk_bytes, Some(10));
    assert_eq!(data.samples[0].proc_bytes, 7);
    assert!(fs::read_to_string(dir.join("diagnostics.log"))
        .unwrap()
        .contains("tick_error"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn resetting_the_baseline_does_not_forgive_repeated_data_write_failures() {
    let dir = fixture_dir();
    let mut log = LogWriter::default();
    let now = Local::now();
    let path = dir.join(format!("disk-{}.csv", now.format("%Y-%m-%d")));
    for attempt in 1..=3 {
        assert!(log
            .tick(&dir, now, 1.0, Ok(snapshot("a", 1, Some(2))))
            .unwrap());
        // Allow the baseline to open the file. Block only the following data tick.
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        let result = log.tick(&dir, now, 1.0, Ok(snapshot("a", 2, Some(3))));
        fs::remove_dir(&path).unwrap();
        if attempt == 3 {
            assert!(
                result.is_err(),
                "capture must stop after three failed writes"
            );
        } else {
            assert!(!result.unwrap());
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn physical_rates_follow_the_provider_clock_and_skip_stale_ticks() {
    let dir = fixture_dir();
    let now = Local::now();
    let mut log = LogWriter::default();
    for (second, bytes, ticks) in [(0, 100, 5), (1, 150, 30), (2, 150, 30)] {
        let mut sample = snapshot("writer", 0, Some(bytes));
        let disk = sample.disk.as_mut().unwrap();
        disk.clock = Some((ticks, 10));
        disk.fallback = Some("0 C:".into());
        log.record(&dir, now + chrono::Duration::seconds(second), 1.0, sample)
            .unwrap();
    }
    let data = crate::logs::load_logs(&dir, chrono::NaiveDateTime::MIN).unwrap();
    assert_eq!(data.samples.len(), 1);
    assert_eq!(data.samples[0].disk_rate, Some(20));
    let diagnostics = fs::read_to_string(dir.join("diagnostics.log")).unwrap();
    assert_eq!(diagnostics.matches("disk_total_fallback").count(), 1);
    assert!(diagnostics.contains("disk_perf_clock"));
    fs::remove_dir_all(dir).unwrap();
}

fn fixture_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ssd-capture-{}-{}",
        std::process::id(),
        Utc::now().timestamp_nanos_opt().unwrap()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}
