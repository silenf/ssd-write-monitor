//! Capture runs independently of the window, including while it is hidden.
use crate::counters::{Counters, DiskCounter, Snapshot};
use chrono::{DateTime, Local, Utc};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Running,
    Stopped,
}

enum Request {
    Start(Duration),
    Interval(Duration),
    Pause,
    Quit,
}

pub struct Capture {
    requests: Sender<Request>,
    pub events: Receiver<Result<TaskState, String>>,
}

impl Capture {
    pub fn new(dir: PathBuf) -> Self {
        let (requests, rx) = mpsc::channel();
        let (tx, events) = mpsc::channel();
        thread::spawn(move || {
            while let Ok(request) = rx.recv() {
                if let Request::Start(interval) = request {
                    let result = run_session(&dir, interval, &rx, &tx);
                    match result {
                        Ok(Request::Quit) => break,
                        Ok(_) => {
                            let _ = tx.send(Ok(TaskState::Stopped));
                        }
                        Err(error) => {
                            let _ = tx.send(Err(error.to_string()));
                        }
                    }
                } else if matches!(request, Request::Quit) {
                    break;
                }
            }
        });
        Self { requests, events }
    }

    pub fn toggle(&self, state: TaskState, seconds: u32) -> bool {
        let request = match state {
            TaskState::Running => Request::Pause,
            TaskState::Stopped => Request::Start(Duration::from_secs(seconds.max(1) as u64)),
        };
        self.requests.send(request).is_ok()
    }

    pub fn set_interval(&self, seconds: u32) {
        let _ = self.requests.send(Request::Interval(
            Duration::from_secs(seconds.max(1) as u64),
        ));
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.requests.send(Request::Quit);
        // The worker drops the sole event sender after closing its files and
        // releasing the capture lock. A stalled WMI query can block forever.
        let deadline = Instant::now() + Duration::from_secs(2);
        while let Some(wait) = deadline.checked_duration_since(Instant::now()) {
            if self.events.recv_timeout(wait).is_err() {
                break;
            }
        }
    }
}

type CaptureResult<T> = Result<T, Box<dyn std::error::Error>>;

fn run_session(
    dir: &Path,
    mut interval: Duration,
    rx: &Receiver<Request>,
    events: &Sender<Result<TaskState, String>>,
) -> CaptureResult<Request> {
    fs::create_dir_all(dir)?;
    let _guard = lock_capture(dir)?;
    let mut counters = Counters::new()?;
    let mut log = LogWriter::default();
    let mut sessions = append(&dir.join("sessions.jsonl"))?;
    writeln!(
        sessions,
        "{}",
        serde_json::json!({
            "started_local": Local::now().format(TIME).to_string(),
            "interval_sec": interval.as_secs(), "out_dir": dir.to_string_lossy(),
        })
    )?;
    let mut running = false;
    let mut ticks = 0;
    let mut previous = Instant::now();
    let result = loop {
        let delay = if !log.needs_baseline() {
            interval
        } else if log.failures > 0 {
            Duration::from_secs(1)
        } else {
            Duration::ZERO
        };
        match rx.recv_timeout(delay.saturating_sub(previous.elapsed())) {
            Ok(Request::Interval(value)) => interval = value,
            Ok(command) => break Ok(command),
            Err(RecvTimeoutError::Disconnected) => break Ok(Request::Quit),
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                let elapsed = now.duration_since(previous).as_secs_f64();
                let baseline = log.needs_baseline();
                match log.tick(dir, Local::now(), elapsed, counters.snapshot()) {
                    Err(err) => break Err(err),
                    Ok(false) => {
                        previous = Instant::now();
                        continue;
                    }
                    Ok(true) => {}
                }
                if !running {
                    if events.send(Ok(TaskState::Running)).is_err() {
                        break Ok(Request::Quit);
                    }
                    running = true;
                }
                // Loading the counter providers can take seconds. Only time the interval
                // after the baseline exists, even when startup took longer than one tick.
                if baseline {
                    previous = Instant::now();
                } else {
                    previous = now;
                    ticks += 1;
                }
            }
        }
    };
    writeln!(
        sessions,
        "{}",
        serde_json::json!({
            "stopped_local": Local::now().format(TIME).to_string(), "ticks": ticks,
        })
    )?;
    result
}

#[cfg(windows)]
fn lock_capture(_: &Path) -> CaptureResult<impl Drop> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
    struct Guard(HANDLE);
    impl Drop for Guard {
        fn drop(&mut self) {
            // The capture thread owns the mutex until this guard is dropped.
            unsafe {
                ReleaseMutex(self.0);
                CloseHandle(self.0);
            }
        }
    }
    // Share the legacy logger's session mutex so an existing install cannot
    // double count writes. Never change its scheduled task on the user's behalf.
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 0, windows_sys::core::w!("SsdWriteLogger"));
        if handle.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        match WaitForSingleObject(handle, 0) {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Guard(handle)),
            _ => {
                CloseHandle(handle);
                Err(
                    "Another capture is active. Stop the other monitor or SsdWriteLogger first."
                        .into(),
                )
            }
        }
    }
}

#[cfg(not(windows))]
fn lock_capture(dir: &Path) -> CaptureResult<File> {
    let lock = append(&dir.join(".capture.lock"))?;
    lock.try_lock()
        .map_err(|_| "Another monitor is writing to this folder.")?;
    Ok(lock)
}

const TIME: &str = "%Y-%m-%d %H:%M:%S";

fn append(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).read(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn csv_file(path: &Path, header: &str) -> io::Result<csv::Writer<File>> {
    let mut file = append(path)?;
    if file.metadata()?.len() == 0 {
        writeln!(file, "{header}")?;
    } else {
        let mut last = [0];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            writeln!(file)?;
        }
    }
    Ok(csv::WriterBuilder::new()
        .has_headers(false)
        .from_writer(file))
}

fn diagnostic(dir: &Path, utc: &str, kind: &str, message: &str) -> CaptureResult<()> {
    let mut file = csv_file(&dir.join("diagnostics.log"), "ts_utc,kind,detail")?;
    file.serialize((utc, kind, message))?;
    file.flush()?;
    Ok(())
}

#[derive(Default)]
struct LogWriter {
    previous: HashMap<(u32, String), u64>,
    disk: Option<DiskCounter>,
    day: String,
    missing_disk: bool,
    failures: u8,
}

impl LogWriter {
    fn needs_baseline(&self) -> bool {
        self.day.is_empty()
    }

    fn tick(
        &mut self,
        dir: &Path,
        now: DateTime<Local>,
        seconds: f64,
        snapshot: Result<Snapshot, String>,
    ) -> CaptureResult<bool> {
        let baseline = self.needs_baseline();
        let result = snapshot
            .map_err(Into::into)
            .and_then(|snap| self.record(dir, now, seconds, snap));
        if let Err(error) = result {
            let utc = now.with_timezone(&Utc).format(TIME).to_string();
            let _ = diagnostic(dir, &utc, "tick_error", &error.to_string());
            // A partial append cannot be replayed safely. Retry with a fresh
            // baseline so the next rate excludes the entire gap.
            *self = Self {
                failures: self.failures + 1,
                ..Self::default()
            };
            if self.failures >= 3 {
                return Err(error);
            }
            return Ok(false);
        }
        // A baseline opens the CSVs but never tests writing a data row.
        if !baseline {
            self.failures = 0;
        }
        Ok(true)
    }

    fn record(
        &mut self,
        dir: &Path,
        now: DateTime<Local>,
        seconds: f64,
        snapshot: Snapshot,
    ) -> CaptureResult<()> {
        let utc = now.with_timezone(&Utc).format(TIME).to_string();
        let local = now.format(TIME).to_string();
        let day = now.format("%Y-%m-%d").to_string();
        let mut writes = csv_file(
            &dir.join(format!("proc-{day}.csv")),
            "ts_utc,ts_local,interval_sec,pid,name,start,bytes_window,lifetime_bytes",
        )?;
        let mut commands = csv_file(
            &dir.join(format!("procs-{day}.csv")),
            "ts_utc,pid,name,start,cmdline",
        )?;
        let mut current = HashMap::with_capacity(snapshot.processes.len());
        let mut total = 0u64;
        let interval = format!("{seconds:.3}");
        for p in snapshot.processes {
            let id = (p.pid, p.start);
            let previous = self.previous.get(&id);
            if previous.is_none() || self.day != day {
                commands.serialize((&utc, p.pid, &p.name, &id.1, &p.command))?;
            }
            let delta = previous.map_or(0, |&old| p.bytes.saturating_sub(old));
            if delta > 0 {
                total = total.saturating_add(delta);
                writes.serialize((
                    &utc, &local, &interval, p.pid, &p.name, &id.1, delta, p.bytes,
                ))?;
            }
            current.insert(id, p.bytes);
        }
        commands.flush()?;
        writes.flush()?;
        let mut disk = csv_file(&dir.join(format!("disk-{day}.csv")),
            "ts_utc,ts_local,interval_sec,disk_bytes_window,disk_bytes_per_sec,proc_bytes_window,unattributed_bytes")?;
        // Missing and reset counters both need a fresh baseline. Process I/O
        // includes buffered and device writes and cannot substitute for disk I/O.
        let previous_source = self.disk.as_ref().and_then(|d| d.fallback.as_ref());
        let source = snapshot.disk.as_ref().and_then(|d| d.fallback.as_ref());
        if let Some(name) = source.filter(|_| source != previous_source) {
            let _ = diagnostic(dir, &utc, "disk_total_fallback", name);
        }
        let problem = match (&self.disk, &snapshot.disk) {
            (_, None) if !self.missing_disk => {
                Some(("disk_snapshot_failed", "no physical disk counter"))
            }
            (Some(_), Some(_)) if source != previous_source => {
                Some(("disk_source_changed", "physical disk instance changed"))
            }
            (Some(old), Some(new)) if new.bytes < old.bytes => {
                Some(("disk_counter_reset", "counter went backwards"))
            }
            (Some(old), Some(new)) if seconds > 0.0 => {
                if let Some(elapsed) = new.elapsed_since(old, seconds) {
                    let bytes = new.bytes - old.bytes;
                    let rate = (bytes as f64 / elapsed).round() as u64;
                    let difference = bytes as i128 - total as i128;
                    disk.serialize((&utc, &local, &interval, bytes, rate, total, difference))?;
                    disk.flush()?;
                    None
                } else {
                    Some(("disk_perf_clock", "invalid or stale performance timestamp"))
                }
            }
            _ => None,
        };
        if let Some((kind, message)) = problem {
            let _ = diagnostic(dir, &utc, kind, message);
        }
        self.day = day;
        self.previous = current;
        self.missing_disk = snapshot.disk.is_none();
        self.disk = snapshot.disk;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
