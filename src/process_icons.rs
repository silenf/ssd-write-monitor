//! Native application icons for both live and historical process rows.
use crate::logs::{LogSet, ProcWrite};
use eframe::egui::{self, ColorImage, TextureHandle, TextureId};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(PartialEq, Eq, Clone)]
struct Source {
    name: String,
    instance: String,
    path: Option<PathBuf>,
}

#[derive(Hash, PartialEq, Eq, Clone)]
enum IconKey {
    Executable(PathBuf),
    Instance(String),
}

struct Entry {
    source: Source,
    requested: Instant,
    texture: Option<TextureHandle>,
}

pub struct ProcessIcons {
    entries: HashMap<IconKey, Entry>,
    by_name: HashMap<String, IconKey>,
    by_instance: HashMap<String, IconKey>,
    requests: Sender<(Source, egui::Context)>,
    ready: Receiver<(Source, Option<TextureHandle>)>,
    pending: usize,
}

impl Default for ProcessIcons {
    fn default() -> Self {
        let (requests, jobs) = mpsc::channel::<(Source, egui::Context)>();
        let (results, ready) = mpsc::channel();
        std::thread::spawn(move || {
            for (source, ctx) in jobs {
                #[cfg(target_os = "macos")]
                let image = objc2::rc::autoreleasepool(|_| source.icon());
                #[cfg(windows)]
                let image = source.icon();
                let texture = image.map(|image| {
                    ctx.load_texture(&source.name, image, egui::TextureOptions::LINEAR)
                });
                if results.send((source, texture)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self {
            entries: HashMap::new(),
            by_name: HashMap::new(),
            by_instance: HashMap::new(),
            requests,
            ready,
            pending: 0,
        }
    }
}

impl ProcessIcons {
    pub fn refresh(&mut self, ctx: &egui::Context, data: &LogSet) {
        self.by_name.clear();
        self.by_instance.clear();
        let mut seen = HashSet::new();
        let mut sources = HashMap::new();
        for write in data.writes.iter().rev() {
            if !seen.insert((write.pid, write.start.as_str())) {
                continue;
            }
            let instance = format!("{}|{}", write.pid, write.start);
            let source = Source {
                name: write.name.clone(),
                instance: instance.clone(),
                path: data
                    .commands
                    .get(&instance)
                    .and_then(|cmd| executable(&write.name, cmd)),
            };
            let key = source.key();
            // Aggregated rows show the latest writer. Activity rows keep the
            // executable associated with their exact PID and creation time.
            self.by_name
                .entry(write.name.clone())
                .or_insert_with(|| key.clone());
            self.by_instance.insert(instance, key.clone());
            sources.entry(key).or_insert(source);
        }
        self.entries.retain(|key, _| sources.contains_key(key));
        for (key, source) in sources {
            if self.entries.get(&key).is_some_and(|old| {
                old.texture.is_some() || old.requested.elapsed() < Duration::from_secs(60)
            }) {
                continue;
            }
            if self.requests.send((source.clone(), ctx.clone())).is_ok() {
                self.pending += 1;
            }
            self.entries.insert(
                key,
                Entry {
                    source,
                    requested: Instant::now(),
                    texture: None,
                },
            );
        }
    }

    pub fn drain(&mut self) {
        for (source, texture) in self.ready.try_iter() {
            self.pending -= 1;
            if let Some(entry) = self.entries.get_mut(&source.key()) {
                if entry.source == source {
                    entry.texture = texture;
                }
            }
        }
    }

    pub fn settled(&self) -> bool {
        self.pending == 0
    }

    pub fn get(&self, name: &str) -> Option<TextureId> {
        self.entries
            .get(self.by_name.get(name)?)?
            .texture
            .as_ref()
            .map(TextureHandle::id)
    }

    fn entry_for_write(&self, write: &ProcWrite) -> Option<&Entry> {
        let key = self
            .by_instance
            .get(&format!("{}|{}", write.pid, write.start))?;
        self.entries.get(key)
    }

    pub fn for_write(&self, write: &ProcWrite) -> Option<TextureId> {
        self.entry_for_write(write)?
            .texture
            .as_ref()
            .map(TextureHandle::id)
    }
}

impl Source {
    fn key(&self) -> IconKey {
        match &self.path {
            Some(path) => IconKey::Executable(path.clone()),
            None => IconKey::Instance(self.instance.clone()),
        }
    }

    fn icon(&self) -> Option<ColorImage> {
        // Native capture records the executable while the process exists. A PID
        // may already belong to a different program when we read the log.
        match &self.path {
            Some(path) => load_icon(path),
            None => installed_path(&self.name).as_deref().and_then(load_icon),
        }
    }
}

fn load_icon(path: &Path) -> Option<ColorImage> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::{
            Storage::FileSystem::GetDriveTypeW, System::WindowsProgramming::DRIVE_REMOTE,
        };
        let root: Vec<_> = path
            .ancestors()
            .last()?
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        // Only query local paths, including when the log refers to a mapped drive.
        if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE {
            return None;
        }
    }
    let icon = file_icon_provider::get_file_icon(path, 48).ok()?;
    let size = [icon.width as usize, icon.height as usize];
    if icon.pixels.len() != size[0] * size[1] * 4
        || !icon.pixels.as_chunks::<4>().0.iter().any(|p| p[3] > 0)
    {
        return None;
    }
    Some(ColorImage::from_rgba_unmultiplied(size, &icon.pixels))
}

#[cfg(windows)]
fn executable(name: &str, command: &str) -> Option<PathBuf> {
    use std::path::{Component, Prefix};
    let cmd = command.trim_start();
    let path = if let Some(quoted) = cmd.strip_prefix('"') {
        quoted.split_once('"')?.0
    } else {
        let end = cmd.to_ascii_lowercase().find(".exe")? + 4;
        if !cmd[end..].is_empty() && !cmd[end..].starts_with(char::is_whitespace) {
            return None;
        }
        &cmd[..end]
    };
    let path = Path::new(path);
    // Logs are data, never shell input. Reject UNC, device and relative paths.
    let Component::Prefix(prefix) = path.components().next()? else {
        return None;
    };
    (matches!(prefix.kind(), Prefix::Disk(_))
        && path.is_absolute()
        && name.to_ascii_lowercase().ends_with(".exe")
        && path.file_name()?.to_str()?.eq_ignore_ascii_case(name))
    .then(|| path.to_owned())
}

#[cfg(windows)]
fn installed_path(name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::*;
    if name.contains(['\\', '/', '\0', ':']) || !name.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    let key: Vec<_> = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{name}")
        .encode_utf16()
        .chain([0])
        .collect();
    for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut value = vec![0u16; 32768];
        let mut bytes = (value.len() * 2) as u32;
        // RegGetValueW writes at most `bytes` bytes, including the terminator.
        let error = unsafe {
            RegGetValueW(
                hive,
                key.as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                value.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if error == 0 && bytes >= 2 {
            let cmd = String::from_utf16_lossy(&value[..bytes as usize / 2 - 1]);
            if let Some(path) = executable(name, &cmd) {
                return Some(path);
            }
        }
    }
    let root = PathBuf::from(std::env::var_os("SystemRoot")?);
    [root.join("System32").join(name), root.join(name)]
        .into_iter()
        .find(|p| p.is_file())
}

#[cfg(target_os = "macos")]
fn executable(name: &str, command: &str) -> Option<PathBuf> {
    let cmd = command.trim_start().trim_start_matches('"');
    let marker = format!("/{name}");
    let end = cmd
        .match_indices(&marker)
        .map(|(i, _)| i + marker.len())
        .find(|&i| cmd[i..].is_empty() || cmd[i..].starts_with([' ', '"']))?;
    let path = Path::new(&cmd[..end]);
    if !path.is_absolute() || path.starts_with("/Volumes") || path.starts_with("/Network") {
        return None;
    }
    Some(
        path.ancestors()
            .filter(|p| p.extension().is_some_and(|ext| ext == "app"))
            .last()
            .unwrap_or(path)
            .to_owned(),
    )
}

#[cfg(target_os = "macos")]
fn installed_path(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return None;
    }
    ["/Applications", "/System/Applications"]
        .into_iter()
        .map(|base| Path::new(base).join(format!("{name}.app")))
        .find(|p| p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pathless_processes_keep_separate_instances_when_a_pid_is_reused() {
        let mut data = LogSet::default();
        for start in ["first", "second"] {
            data.writes.push(ProcWrite {
                ts_utc: Default::default(),
                ts_local: Default::default(),
                pid: 42,
                name: "writer.exe".into(),
                start: start.into(),
                bytes: 1,
            });
        }
        let mut icons = ProcessIcons::default();
        icons.refresh(&egui::Context::default(), &data);
        assert_eq!(icons.entries.len(), 2);
        assert!(icons.by_name["writer.exe"] == icons.by_instance["42|second"]);
    }

    #[test]
    #[cfg(windows)]
    fn missing_recorded_path_never_uses_a_different_installed_executable() {
        let source = Source {
            name: "explorer.exe".into(),
            instance: "0|historical".into(),
            path: Some(
                std::env::temp_dir()
                    .join("missing-ssd-app")
                    .join("explorer.exe"),
            ),
        };
        assert!(source.icon().is_none());
    }

    #[test]
    #[cfg(windows)]
    fn activity_uses_the_executable_for_each_process_instance() {
        let mut data = LogSet::default();
        for dir in ["First", "Second"] {
            data.writes.push(ProcWrite {
                ts_utc: Default::default(),
                ts_local: Default::default(),
                pid: 42,
                name: "writer.exe".into(),
                start: dir.into(),
                bytes: 1,
            });
            data.commands
                .insert(format!("42|{dir}"), format!(r"C:\{dir}\writer.exe"));
        }
        let mut icons = ProcessIcons::default();
        icons.refresh(&egui::Context::default(), &data);
        assert_eq!(icons.entries.len(), 2);
        for write in &data.writes {
            let entry = icons.entry_for_write(write).unwrap();
            assert_eq!(
                entry.source.path,
                Some(format!(r"C:\{}\writer.exe", write.start).into())
            );
        }
    }

    #[test]
    #[cfg(windows)]
    fn matches_only_a_local_executable_with_the_expected_name() {
        let chrome = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        assert_eq!(
            executable("chrome.exe", &format!("\"{chrome}\" --flag")),
            Some(PathBuf::from(chrome))
        );
        assert_eq!(
            executable("CHROME.EXE", &format!("{chrome} --flag")),
            Some(PathBuf::from(chrome))
        );
        for cmd in [
            r"\\server\share\chrome.exe",
            r"\\?\C:\chrome.exe",
            "chrome.exe",
            r"C:\other.exe C:\chrome.exe",
            r"C:\chrome.exe.bak",
        ] {
            assert_eq!(executable("chrome.exe", cmd), None, "{cmd}");
        }
    }

    #[test]
    #[cfg(windows)]
    fn reads_a_native_windows_icon() {
        let path = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("explorer.exe");
        let image = load_icon(&path).expect("Explorer has an icon");
        assert!(image.pixels.iter().any(|pixel| pixel.a() > 0));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn finds_bundle_for_executable_with_spaces() {
        let path = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
        assert_eq!(
            executable("Google Chrome", &format!("{path} --flag")),
            Some(PathBuf::from("/Applications/Google Chrome.app"))
        );
    }
}
