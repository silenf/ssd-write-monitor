//! Native cumulative write counters. Create and use `Counters` on the sampling
//! thread: the Windows WMI connection is bound to its COM apartment.

#[derive(Clone, Debug)]
pub struct Snapshot {
    /// Host writes to block devices. Missing counters must leave a gap in the log.
    pub disk: Option<DiskCounter>,
    pub processes: Vec<Process>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiskCounter {
    pub bytes: u64,
    /// Raw provider timestamp and ticks per second, when available.
    pub clock: Option<(u64, u64)>,
    /// The single device used when Windows omits the aggregate instance.
    pub fallback: Option<String>,
}

impl DiskCounter {
    pub fn elapsed_since(&self, previous: &Self, wall_seconds: f64) -> Option<f64> {
        match (previous.clock, self.clock) {
            (None, None) => Some(wall_seconds),
            (Some((start, hz)), Some((end, frequency)))
                if end > start && hz == frequency && hz > 0 =>
            {
                Some((end - start) as f64 / hz as f64)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Process {
    pub pid: u32,
    /// Opaque process creation identifier, paired with the PID to detect reuse.
    pub start: String,
    pub name: String,
    /// Cumulative writes attributed to the process by the operating system.
    pub bytes: u64,
    pub command: String,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::Counters;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::Counters;

#[cfg(not(any(windows, target_os = "macos")))]
pub struct Counters;

#[cfg(not(any(windows, target_os = "macos")))]
impl Counters {
    pub fn new() -> Result<Self, String> {
        Err("Native write counters require Windows or macOS".into())
    }

    pub fn snapshot(&mut self) -> Result<Snapshot, String> {
        Err("Native write counters require Windows or macOS".into())
    }
}

#[cfg(all(test, any(windows, target_os = "macos")))]
#[test]
fn native_sampler_recognizes_the_current_process() {
    let snapshot = Counters::new().unwrap().snapshot().unwrap();
    assert!(snapshot
        .processes
        .iter()
        .any(|p| p.pid == std::process::id() && !p.start.is_empty() && !p.name.is_empty()));
}
