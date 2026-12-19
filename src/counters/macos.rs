mod disk;

use super::{DiskCounter, Process, Snapshot};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::mem::MaybeUninit;
use std::path::Path;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub struct Counters {
    system: System,
    driver_ids: Vec<u64>,
}

impl Counters {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            system: System::new().map_err(|e| format!("Initializing process counters: {e}"))?,
            driver_ids: Vec::new(),
        })
    }

    pub fn snapshot(&mut self) -> Result<Snapshot, String> {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_exe(UpdateKind::OnlyIfNotSet)
                .with_cmd(UpdateKind::OnlyIfNotSet),
        );
        let processes = self
            .system
            .processes()
            .values()
            .filter_map(process_row)
            .collect();
        let disk = disk::drivers()
            .and_then(|drives| physical_total(&mut self.driver_ids, drives))
            .map(|bytes| DiskCounter {
                bytes,
                ..Default::default()
            });
        Ok(Snapshot { disk, processes })
    }
}

fn process_row(process: &sysinfo::Process) -> Option<Process> {
    let pid = process.pid().as_u32();
    // sysinfo uses the same call but retains the last value (initially zero) on
    // error. Skip denied/exited processes and get a subsecond start ID atomically.
    // https://github.com/apple-oss-distributions/xnu/blob/main/bsd/sys/resource.h
    let mut usage = MaybeUninit::<libc::rusage_info_v2>::uninit();
    // SAFETY: the buffer matches RUSAGE_INFO_V2 and is read only on success.
    let usage = unsafe {
        if libc::proc_pid_rusage(
            pid as libc::pid_t,
            libc::RUSAGE_INFO_V2,
            usage.as_mut_ptr().cast(),
        ) != 0
        {
            return None;
        }
        usage.assume_init()
    };
    Some(Process {
        pid,
        start: format!("{}:{}", process.start_time(), usage.ri_proc_start_abstime),
        name: process.name().to_string_lossy().into_owned(),
        bytes: usage.ri_diskio_byteswritten,
        command: display_command(process.exe(), process.cmd()),
    })
}

fn display_command(exe: Option<&Path>, args: &[OsString]) -> String {
    let mut command = exe
        .map(Path::as_os_str)
        .or_else(|| args.first().map(OsString::as_os_str))
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    for arg in args.iter().skip(1) {
        let arg = arg.to_string_lossy();
        // sysinfo 0.40.5 collapses consecutive NULs in KERN_PROCARGS2. An empty
        // argument can let the first environment entry slip into the argv list.
        if !arg.starts_with('-') && arg.contains('=') {
            break;
        }
        command.push(' ');
        command.push_str(&arg);
    }
    command
}

fn physical_total(ids: &mut Vec<u64>, drives: BTreeMap<u64, u64>) -> Option<u64> {
    // A device arriving with an existing count must not look like a write spike.
    let current: Vec<_> = drives.keys().copied().collect();
    let changed = !ids.is_empty() && *ids != current;
    *ids = current;
    if changed || drives.is_empty() {
        return None;
    }
    drives.into_values().try_fold(0, u64::checked_add)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_overflowing_driver_total_is_not_zero() {
        let mut ids = Vec::new();
        assert_eq!(physical_total(&mut ids, BTreeMap::new()), None);
        assert_eq!(physical_total(&mut ids, [(1, 0), (2, 0)].into()), Some(0));
        assert_eq!(
            physical_total(&mut ids, [(2, 1), (1, u64::MAX)].into()),
            None
        );
    }

    #[test]
    fn changing_drives_requires_a_fresh_baseline() {
        let mut ids = Vec::new();
        assert_eq!(physical_total(&mut ids, [(1, 400)].into()), Some(400));
        assert_eq!(physical_total(&mut ids, [(1, 432), (2, 1200)].into()), None);
        assert_eq!(
            physical_total(&mut ids, [(2, 1200), (1, 520)].into()),
            Some(1720)
        );
    }

    #[test]
    fn historical_commands_start_with_the_full_bundle_executable() {
        let path = Path::new("/Applications/Example Browser.app/Contents/MacOS/Example Browser");
        let args = ["Example Browser".into(), "--helper".into()];
        assert_eq!(
            display_command(Some(path), &args),
            "/Applications/Example Browser.app/Contents/MacOS/Example Browser --helper"
        );
        assert_eq!(display_command(Some(path), &[]), path.to_string_lossy());
    }

    #[test]
    fn stops_before_environment_assignments_but_keeps_options() {
        let args = [
            "app".into(),
            "--id=42".into(),
            "PATH=/usr/bin".into(),
            "HOME=/".into(),
        ];
        assert_eq!(display_command(None, &args), "app --id=42");
    }
}
