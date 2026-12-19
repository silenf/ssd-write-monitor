#[derive(Clone, Debug, Default)]
pub struct DriveInfo {
    pub volume: String,
    pub model: String,
    pub media: String,
    pub disk_no: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub wear_percent: Option<f64>,
    pub power_on_hours: Option<f64>,
    pub temperature_c: Option<f64>,
    pub total_host_writes_bytes: Option<u64>,
    pub health_status: String,
    pub smart_available: bool,
    pub is_admin: bool,
    pub admin_needed_for_smart: bool,
}

impl DriveInfo {
    pub fn used_percent(&self) -> f64 {
        if self.total_bytes == 0 {
            return 0.0;
        }
        100.0 * (self.total_bytes.saturating_sub(self.free_bytes)) as f64 / self.total_bytes as f64
    }

    /// Estimated remaining life from SMART wear and power-on hours. This is an
    /// extrapolation, not a vendor endurance rating, so it is only shown when
    /// the drive exposes both counters.
    pub fn remaining_years(&self) -> Option<f64> {
        let wear = self.wear_percent?;
        let hours = self.power_on_hours?;
        if wear <= 0.0 || hours <= 0.0 {
            return None;
        }
        let total_life_hours = hours / (wear / 100.0);
        let remaining = (total_life_hours - hours).max(0.0);
        Some(remaining / 8760.0)
    }

    pub fn health_label(&self) -> &'static str {
        if !self.health_status.is_empty() {
            let h = self.health_status.to_ascii_lowercase();
            if h.contains("unhealthy") || h.contains("fail") {
                return "Unhealthy";
            }
            if h.contains("warning") {
                return "Warning";
            }
        }
        match self.wear_percent {
            Some(w) if w >= 80.0 => "Replace soon",
            Some(w) if w >= 60.0 => "Aging",
            Some(_) => "Healthy",
            None => "SMART n/a",
        }
    }

    pub fn total_host_writes_tb(&self) -> Option<f64> {
        self.total_host_writes_bytes
            .map(|b| b as f64 / (1u64 << 40) as f64)
    }

    pub fn short_disk(&self) -> String {
        let media = self.media.to_ascii_uppercase();
        let kind = if media.contains("NVME") || self.model.to_ascii_lowercase().contains("nvme") {
            "NVMe"
        } else if media.contains("SSD") || media.contains("SOLID") {
            "SSD"
        } else {
            "Disk"
        };
        if self.disk_no.is_empty() {
            kind.to_owned()
        } else {
            format!("{kind} #{}", self.disk_no)
        }
    }
}

#[cfg(windows)]
pub fn is_elevated() -> bool {
    // SAFETY: IsUserAnAdmin only checks the calling thread's access token.
    unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
}

#[cfg(windows)]
pub use windows::query;

#[cfg(any(target_os = "macos", test))]
fn macos_system_volume(volumes: impl IntoIterator<Item = DriveInfo>) -> Option<DriveInfo> {
    // APFS may expose the writable Data volume separately from the boot snapshot.
    volumes
        .into_iter()
        .filter(|d| matches!(d.volume.as_str(), "/" | "/System/Volumes/Data"))
        .min_by_key(|d| d.volume != "/")
}

#[cfg(target_os = "macos")]
pub fn query() -> Option<DriveInfo> {
    use sysinfo::{DiskRefreshKind, Disks};

    // sysinfo's I/O counters are per boot, so they cannot supply lifetime SMART writes.
    let disks = Disks::new_with_refreshed_list_specifics(
        DiskRefreshKind::nothing().with_kind().with_storage(),
    )
    .ok()?;
    macos_system_volume(disks.iter().map(|disk| DriveInfo {
        volume: disk.mount_point().to_string_lossy().into_owned(),
        model: disk.name().to_string_lossy().into_owned(),
        media: disk.kind().to_string(),
        total_bytes: disk.total_space(),
        free_bytes: disk.available_space(),
        ..Default::default()
    }))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn query() -> Option<DriveInfo> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifecycle_uses_wear_and_power_on_extrapolation() {
        let d = DriveInfo {
            wear_percent: Some(10.0),
            power_on_hours: Some(8760.0),
            ..Default::default()
        };
        assert!((d.remaining_years().unwrap() - 9.0).abs() < 1e-9);
    }

    #[test]
    fn empty_wear_is_not_extrapolated() {
        let d = DriveInfo {
            wear_percent: Some(0.0),
            power_on_hours: Some(500.0),
            ..Default::default()
        };
        assert!(d.remaining_years().is_none());
    }

    #[test]
    fn macos_prefers_root_to_data_and_ignores_external_mounts() {
        let mounted = |path: &str| DriveInfo {
            volume: path.to_owned(),
            ..Default::default()
        };
        let external = mounted("/Volumes/External");
        let data = mounted("/System/Volumes/Data");
        let root = mounted("/");
        let disk = macos_system_volume([external.clone(), data.clone(), root]).unwrap();
        assert_eq!(disk.volume, "/");
        assert_eq!(disk.health_label(), "SMART n/a");
        assert!(!disk.smart_available);
        assert!(!disk.admin_needed_for_smart);
        assert_eq!(
            macos_system_volume([data]).unwrap().volume,
            "/System/Volumes/Data"
        );
        assert!(macos_system_volume([external]).is_none());
    }
}

#[cfg(windows)]
mod windows {
    use super::{is_elevated, DriveInfo};
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::path::{Component, Path, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use wmi::{Variant, WMIConnection};

    #[derive(Deserialize)]
    #[serde(rename = "MSFT_Partition", rename_all = "PascalCase")]
    struct Partition {
        drive_letter: Option<String>,
        disk_number: u32,
    }

    #[derive(Default, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct PhysicalDisk {
        friendly_name: Option<String>,
        bus_type: Option<u16>,
        media_type: Option<u16>,
        health_status: Option<u16>,
    }

    type Counters = HashMap<String, Variant>;

    fn drive_letter(path: &Path) -> Option<char> {
        let Component::Prefix(prefix) = path.components().next()? else {
            return None;
        };
        match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                Some(letter.to_ascii_uppercase() as char)
            }
            _ => None,
        }
    }

    fn disk_number(partitions: &[Partition], letter: char) -> Option<u32> {
        let letter = letter.to_string();
        partitions
            .iter()
            .find(|partition| {
                partition
                    .drive_letter
                    .as_deref()
                    .is_some_and(|value| value.eq_ignore_ascii_case(&letter))
            })
            .map(|partition| partition.disk_number)
    }

    fn capacity(letter: char) -> (u64, u64) {
        let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
        let (mut total, mut free) = (0, 0);
        // SAFETY: root is a NUL-terminated UTF-16 path. Both outputs point to live u64s.
        let ok = unsafe {
            GetDiskFreeSpaceExW(root.as_ptr(), std::ptr::null_mut(), &mut total, &mut free)
        };
        if ok == 0 {
            (0, 0)
        } else {
            (total, free)
        }
    }

    fn device_row<T: serde::de::DeserializeOwned + Default>(
        storage: &WMIConnection,
        number: u32,
        query: &str,
    ) -> T {
        storage
            .raw_query::<T>(format!("{query} WHERE DeviceId = '{number}'"))
            .ok()
            .and_then(|rows| rows.into_iter().next())
            .unwrap_or_default()
    }

    pub fn query() -> Option<DriveInfo> {
        let letter = ["LOCALAPPDATA", "SystemDrive"]
            .into_iter()
            .filter_map(std::env::var_os)
            .find_map(|path| drive_letter(Path::new(&path)))
            .unwrap_or('C');

        // Keep volume capacity available even if WMI or the storage provider is inaccessible.
        let storage = WMIConnection::with_namespace_path(r"ROOT\Microsoft\Windows\Storage").ok();
        let number = storage
            .as_ref()
            .and_then(|wmi| wmi.query::<Partition>().ok())
            .and_then(|partitions| disk_number(&partitions, letter));
        let (disk, counters) = match (storage, number) {
            (Some(wmi), Some(number)) => {
                let disk = device_row(
                    &wmi,
                    number,
                    "SELECT FriendlyName, BusType, MediaType, HealthStatus FROM MSFT_PhysicalDisk",
                );
                // WriteBytes is provider-specific. Selecting it explicitly would fail
                // the whole query on providers that only implement standard counters.
                let counters =
                    device_row(&wmi, number, "SELECT * FROM MSFT_StorageReliabilityCounter");
                (disk, counters)
            }
            _ => Default::default(),
        };
        Some(drive_info(
            letter,
            capacity(letter),
            number,
            disk,
            counters,
            is_elevated(),
        ))
    }

    fn drive_info(
        letter: char,
        (total_bytes, free_bytes): (u64, u64),
        number: Option<u32>,
        disk: PhysicalDisk,
        mut counters: Counters,
        is_admin: bool,
    ) -> DriveInfo {
        let model = disk
            .friendly_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("Local volume");
        let media = match (disk.bus_type, disk.media_type) {
            (Some(17), _) => "NVMe",
            (_, Some(3)) => "HDD",
            (_, Some(4)) => "SSD",
            (_, Some(5)) => "SCM",
            _ => "",
        };
        let health_status = match disk.health_status {
            Some(0) => "Healthy",
            Some(1) => "Warning",
            Some(2) => "Unhealthy",
            Some(_) => "Unknown",
            None => "",
        };
        let mut counter = |name: &str| u64::deserialize(counters.remove(name)?).ok();
        let wear_percent = counter("Wear").map(|n| n as f64);
        let power_on_hours = counter("PowerOnHours").map(|n| n as f64);
        let temperature_c = counter("Temperature").map(|n| n as f64);
        let total_host_writes_bytes = counter("WriteBytes");
        let smart_available = wear_percent.is_some()
            || power_on_hours.is_some()
            || temperature_c.is_some()
            || total_host_writes_bytes.is_some();
        DriveInfo {
            volume: letter.to_string(),
            model: model.to_owned(),
            media: media.to_owned(),
            disk_no: number.map(|n| n.to_string()).unwrap_or_default(),
            total_bytes,
            free_bytes,
            wear_percent,
            power_on_hours,
            temperature_c,
            total_host_writes_bytes,
            health_status: health_status.to_owned(),
            smart_available,
            is_admin,
            admin_needed_for_smart: !smart_available && !is_admin,
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn maps_local_app_data_to_its_partition_not_the_first_disk() {
            let letter = drive_letter(Path::new(r"d:\Profiles\User\AppData\Local")).unwrap();
            assert_eq!(letter, 'D');
            assert_eq!(drive_letter(Path::new(r"\\server\profiles")), None);
            let partitions = [
                Partition {
                    drive_letter: None,
                    disk_number: 0,
                },
                Partition {
                    drive_letter: Some("C".into()),
                    disk_number: 1,
                },
                Partition {
                    drive_letter: Some("D".into()),
                    disk_number: 3,
                },
            ];
            assert_eq!(disk_number(&partitions, letter), Some(3));
            assert_eq!(disk_number(&partitions, 'E'), None);
        }

        #[test]
        fn maps_nvme_and_all_smart_counters() {
            let physical = PhysicalDisk {
                friendly_name: Some(" Samsung 990 PRO ".into()),
                bus_type: Some(17),
                media_type: Some(4),
                health_status: Some(0),
            };
            let counters = [
                ("Wear".into(), Variant::UI1(4)),
                ("PowerOnHours".into(), Variant::UI2(1200)),
                ("Temperature".into(), Variant::UI1(41)),
                ("WriteBytes".into(), Variant::UI8(10995116277760)),
            ]
            .into();
            let d = drive_info(
                'D',
                (2000398934016, 1710000000000),
                Some(3),
                physical,
                counters,
                true,
            );
            assert_eq!(d.volume, "D");
            assert_eq!(d.model, "Samsung 990 PRO");
            assert_eq!(d.short_disk(), "NVMe #3");
            assert_eq!(d.total_bytes, 2000398934016);
            assert_eq!(d.free_bytes, 1710000000000);
            assert_eq!(d.wear_percent, Some(4.0));
            assert_eq!(d.power_on_hours, Some(1200.0));
            assert_eq!(d.temperature_c, Some(41.0));
            assert_eq!(d.total_host_writes_bytes, Some(10995116277760));
            assert!((d.total_host_writes_tb().unwrap() - 10.0).abs() < 1e-9);
            assert_eq!(d.health_status, "Healthy");
            assert!(d.is_admin);
            assert!(!d.admin_needed_for_smart);
            assert!(d.smart_available);
        }

        #[test]
        fn missing_write_bytes_does_not_hide_zero_wear_or_warning() {
            let physical = PhysicalDisk {
                media_type: Some(4),
                health_status: Some(1),
                ..Default::default()
            };
            let counters = [
                ("Wear".into(), Variant::UI1(0)),
                ("PowerOnHours".into(), Variant::Null),
            ]
            .into();
            let d = drive_info('C', (100, 25), Some(0), physical, counters, false);
            assert_eq!(d.media, "SSD");
            assert_eq!(d.health_label(), "Warning");
            assert_eq!(d.wear_percent, Some(0.0));
            assert_eq!(d.power_on_hours, None);
            assert_eq!(d.total_host_writes_bytes, None);
            assert!(d.smart_available);
            assert!(!d.admin_needed_for_smart);
        }

        #[test]
        fn missing_smart_preserves_capacity_and_reports_when_elevation_may_help() {
            for admin in [true, false] {
                let d = drive_info(
                    'E',
                    (100, 25),
                    None,
                    Default::default(),
                    Default::default(),
                    admin,
                );
                assert_eq!(d.volume, "E");
                assert_eq!(d.used_percent(), 75.0);
                assert!(d.disk_no.is_empty());
                assert_eq!(d.short_disk(), "Disk");
                assert_eq!(d.health_label(), "SMART n/a");
                assert!(!d.smart_available);
                assert_eq!(d.admin_needed_for_smart, !admin);
            }
        }
    }
}
