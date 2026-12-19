use super::{DiskCounter, Process, Snapshot};
use serde::Deserialize;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use wmi::WMIConnection;

pub struct Counters {
    wmi: WMIConnection,
    services: HashMap<u32, String>,
    services_at: Option<Instant>,
}

// WMIConnection::query projects just the fields named by each serde struct.
// https://learn.microsoft.com/en-us/windows/win32/cimwin32prov/win32-process
#[derive(Deserialize)]
#[serde(rename = "Win32_Process", rename_all = "PascalCase")]
struct ProcessRow {
    process_id: Option<u32>,
    creation_date: Option<String>,
    name: Option<String>,
    write_transfer_count: Option<u64>,
    command_line: Option<String>,
    executable_path: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename = "Win32_Service", rename_all = "PascalCase")]
struct Service {
    process_id: u32,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename = "Win32_PerfRawData_PerfDisk_PhysicalDisk")]
struct PhysicalDisk {
    #[serde(rename = "Name")]
    name: String,
    // The raw provider exposes the cumulative numerator of this rate.
    // https://learn.microsoft.com/en-us/previous-versions/aa394308(v=vs.85)
    #[serde(rename = "DiskWriteBytesPersec")]
    disk_write_bytes_per_sec: Option<u64>,
    #[serde(rename = "Timestamp_PerfTime")]
    timestamp: Option<u64>,
    #[serde(rename = "Frequency_PerfTime")]
    frequency: Option<u64>,
}

impl Counters {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            wmi: WMIConnection::new().map_err(|e| format!("Connecting to WMI: {e}"))?,
            services: HashMap::new(),
            services_at: None,
        })
    }

    pub fn snapshot(&mut self) -> Result<Snapshot, String> {
        let rows = self
            .wmi
            .query::<ProcessRow>()
            .map_err(|e| format!("Win32_Process: {e}"))?;
        let disk = self
            .wmi
            .query::<PhysicalDisk>()
            .ok()
            .and_then(physical_total);

        // Keep the original logger's two-minute service refresh interval.
        if self
            .services_at
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(120))
        {
            self.services = self
                .wmi
                .query::<Service>()
                .map(service_map)
                .unwrap_or_default();
            self.services_at = Some(Instant::now());
        }
        let processes = rows
            .into_iter()
            .filter_map(|row| row.into_process(&self.services))
            .collect();
        Ok(Snapshot { disk, processes })
    }
}

fn physical_total(disks: Vec<PhysicalDisk>) -> Option<DiskCounter> {
    let mut rows = disks.into_iter();
    let row = if rows.len() == 1 {
        rows.next()?
    } else {
        rows.find(|disk| disk.name.eq_ignore_ascii_case("_Total"))?
    };
    Some(DiskCounter {
        bytes: row.disk_write_bytes_per_sec?,
        clock: row.timestamp.zip(row.frequency),
        fallback: (!row.name.eq_ignore_ascii_case("_Total")).then_some(row.name),
    })
}

fn service_map(services: Vec<Service>) -> HashMap<u32, String> {
    let mut by_pid = HashMap::<u32, String>::new();
    for service in services {
        if service.process_id == 0 || service.name.is_empty() {
            continue;
        }
        let names = by_pid.entry(service.process_id).or_default();
        if !names.is_empty() {
            names.push(',');
        }
        names.push_str(&service.name);
    }
    by_pid
}

impl ProcessRow {
    fn into_process(self, services: &HashMap<u32, String>) -> Option<Process> {
        let pid = self.process_id?;
        let start = self.creation_date.filter(|s| !s.is_empty())?;
        // A fabricated zero would charge a process's entire lifetime on recovery.
        let bytes = self.write_transfer_count?;
        let name = self
            .name
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "unknown".into());
        let mut command = display_command(
            self.executable_path.as_deref(),
            self.command_line.as_deref(),
        );
        if name.eq_ignore_ascii_case("svchost.exe") {
            if let Some(names) = services.get(&pid) {
                if !command.is_empty() {
                    command.push(' ');
                }
                command.push_str(&format!("[services: {names}]"));
            }
        }
        Some(Process {
            pid,
            start,
            name,
            bytes,
            command,
        })
    }
}

// Keep a resolved, quoted path at the front for icon lookup after the PID exits.
// The arguments are display text only and never get executed.
fn display_command(exe: Option<&str>, line: Option<&str>) -> String {
    let line = line.unwrap_or_default().trim();
    let Some(exe) = exe.filter(|s| !s.is_empty()) else {
        return line.to_owned();
    };
    if line.starts_with(['-', '/']) {
        return format!("\"{exe}\" {line}");
    }
    let args = if let Some(quoted) = line.strip_prefix('"') {
        quoted.split_once('"').map_or("", |(_, rest)| rest)
    } else if line
        .get(..exe.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(exe))
    {
        &line[exe.len()..]
    } else {
        &line[line.find(char::is_whitespace).unwrap_or(line.len())..]
    };
    format!("\"{exe}\"{args}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn writer() -> ProcessRow {
        ProcessRow {
            process_id: Some(42),
            creation_date: Some("20261220145230.123456+330".into()),
            name: Some("writer.exe".into()),
            write_transfer_count: Some(9_007_199_254_740_993),
            executable_path: Some(r"C:\Program Files\Writer\writer.exe".into()),
            command_line: Some(r#"writer.exe --log "two words""#.into()),
        }
    }

    #[test]
    fn keeps_creation_time_lifetime_bytes_and_arguments_with_resolved_executable() {
        let process = writer().into_process(&HashMap::new()).unwrap();
        assert_eq!(process.pid, 42);
        assert_eq!(process.start, "20261220145230.123456+330");
        assert_eq!(process.bytes, 9_007_199_254_740_993);
        assert_eq!(
            process.command,
            r#""C:\Program Files\Writer\writer.exe" --log "two words""#
        );
    }

    #[test]
    fn distinguishes_an_inaccessible_write_counter_from_zero() {
        let mut row = writer();
        row.write_transfer_count = None;
        assert!(row.into_process(&HashMap::new()).is_none());
        let mut row = writer();
        row.write_transfer_count = Some(0);
        row.command_line = None;
        let process = row.into_process(&HashMap::new()).unwrap();
        assert_eq!(process.bytes, 0);
        assert_eq!(process.command, r#""C:\Program Files\Writer\writer.exe""#);
    }

    #[test]
    fn keeps_options_when_the_command_line_omits_the_executable() {
        let exe = Some(r"C:\Tools\app.exe");
        assert_eq!(
            display_command(exe, Some("-k net")),
            r#""C:\Tools\app.exe" -k net"#
        );
        assert_eq!(display_command(None, Some("app.exe /run")), "app.exe /run");
    }

    #[test]
    fn skips_processes_without_a_reuse_safe_identity() {
        let mut row = writer();
        row.creation_date = None;
        assert!(row.into_process(&HashMap::new()).is_none());
        let mut row = writer();
        row.process_id = None;
        assert!(row.into_process(&HashMap::new()).is_none());
    }

    #[test]
    fn only_tags_matching_service_hosts_even_when_command_is_private() {
        let services = service_map(vec![
            Service {
                process_id: 0,
                name: "Stopped".into(),
            },
            Service {
                process_id: 42,
                name: "Dhcp".into(),
            },
            Service {
                process_id: 42,
                name: "Dnscache".into(),
            },
        ]);
        assert!(!services.contains_key(&0));
        assert!(!writer()
            .into_process(&services)
            .unwrap()
            .command
            .contains("services:"));
        let mut host = writer();
        host.name = Some("SvcHost.exe".into());
        host.command_line = None;
        host.executable_path = None;
        assert_eq!(
            host.into_process(&services).unwrap().command,
            "[services: Dhcp,Dnscache]"
        );
    }

    #[test]
    fn prefers_the_raw_total_and_rejects_ambiguous_fallbacks() {
        let drive = || PhysicalDisk {
            name: "0 C:".into(),
            disk_write_bytes_per_sec: Some(8192),
            timestamp: Some(40),
            frequency: Some(10),
        };
        let total = |bytes| PhysicalDisk {
            name: "_Total".into(),
            disk_write_bytes_per_sec: bytes,
            timestamp: Some(45),
            frequency: Some(10),
        };
        assert_eq!(physical_total(vec![drive(), drive()]), None);
        assert_eq!(physical_total(vec![drive(), total(None)]), None);
        let disk = physical_total(vec![drive(), total(Some(0))]).unwrap();
        assert_eq!(disk.bytes, 0);
        assert_eq!(disk.fallback, None);
        assert_eq!(disk.clock, Some((45, 10)));
        assert_eq!(
            physical_total(vec![total(Some(u64::MAX))]).unwrap().bytes,
            u64::MAX
        );
        let single = physical_total(vec![drive()]).unwrap();
        assert_eq!(single.bytes, 8192);
        assert_eq!(single.fallback.as_deref(), Some("0 C:"));
    }
}
