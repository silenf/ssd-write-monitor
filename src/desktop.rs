use eframe::egui::{self, ViewportCommand};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::{mpsc, Arc};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowState {
    #[default]
    Open,
    Prompt,
    Hidden,
    Exiting,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Exit,
    Minimize,
    Tray,
    Cancel,
}

impl WindowState {
    fn request_close(&mut self) -> Option<ViewportCommand> {
        if *self == Self::Exiting {
            return None;
        }
        *self = Self::Prompt;
        Some(ViewportCommand::CancelClose)
    }

    fn choose(&mut self, choice: Choice) -> Option<ViewportCommand> {
        let (state, command) = match choice {
            Choice::Exit => (Self::Exiting, Some(ViewportCommand::Close)),
            Choice::Minimize => (Self::Open, Some(ViewportCommand::Minimized(true))),
            Choice::Tray => (Self::Hidden, Some(ViewportCommand::Visible(false))),
            Choice::Cancel => (Self::Open, None),
        };
        *self = state;
        command
    }
}

pub struct Desktop {
    pub state: WindowState,
    pub logo: egui::TextureHandle,
    tray: Option<TrayIcon>,
    actions: mpsc::Receiver<TrayAction>,
    can_restore: bool,
    #[cfg(target_os = "macos")]
    _app_menu: Menu,
}

impl Desktop {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let window = cc
            .window_handle()
            .ok()
            .and_then(|w| native_window(w.as_raw()).ok());
        let actions = install_handlers(cc.egui_ctx.clone(), window);
        let image = small_icon();
        let logo = cc.egui_ctx.load_texture(
            "monitor-logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [image.width as usize, image.height as usize],
                &image.rgba,
            ),
            egui::TextureOptions::LINEAR,
        );
        Ok(Self {
            state: WindowState::Open,
            logo,
            tray: None,
            actions,
            can_restore: window.is_some(),
            #[cfg(target_os = "macos")]
            _app_menu: application_menu()?,
        })
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        for action in self.actions.try_iter() {
            if let Some(icon) = &self.tray {
                let _ = icon.set_visible(false);
            }
            self.state = match action {
                TrayAction::Restore => WindowState::Open,
                TrayAction::Quit => WindowState::Prompt,
            };
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.state == WindowState::Hidden {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            }
            if let Some(command) = self.state.request_close() {
                ctx.send_viewport_cmd(command);
            }
        }
    }

    pub fn choose(
        &mut self,
        ctx: &egui::Context,
        choice: Choice,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if choice == Choice::Tray {
            // Never hide a window without a working route back to it.
            if !self.can_restore {
                return Err("The window cannot be restored from the tray.".into());
            }
            let icon = match self.tray.take() {
                Some(icon) => {
                    icon.set_visible(true)?;
                    icon
                }
                None => create_tray()?,
            };
            // On Windows, build and set_visible can succeed without an Explorer
            // registration. Updating the tooltip checks Shell_NotifyIconW's
            // return value. Drop a failed icon so the next attempt registers anew.
            #[cfg(windows)]
            icon.set_tooltip(Some("SSD Write Monitor"))
                .map_err(|_| "System tray unavailable. Try Minimize instead.")?;
            self.tray = Some(icon);
        }
        if let Some(command) = self.state.choose(choice) {
            ctx.send_viewport_cmd(command);
        }
        Ok(())
    }
}

enum TrayAction {
    Restore,
    Quit,
}

fn create_tray() -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let restore = MenuItem::with_id("restore", "Open SSD Monitor", true, None);
    let quit = MenuItem::with_id("quit", "Quit…", true, None);
    let menu = Menu::with_items(&[&restore, &quit])?;
    let image = small_icon();
    let icon = TrayIconBuilder::new()
        .with_icon(tray_icon::Icon::from_rgba(
            image.rgba,
            image.width,
            image.height,
        )?)
        .with_tooltip("SSD Write Monitor")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(cfg!(target_os = "macos"))
        .build()?;
    Ok(icon)
}

// The tray library accepts only one event handler for the whole process.
// Keep it alive across tray registration retries and use it for macOS Quit.
fn install_handlers(ctx: egui::Context, window: Option<isize>) -> mpsc::Receiver<TrayAction> {
    let (tx, actions) = mpsc::channel();
    let wake = move |action| {
        if tx.send(action).is_ok() {
            // A hidden window may receive no further paint events. Make it
            // visible on the native event loop before asking egui to repaint.
            if let Some(window) = window {
                show_window(window);
            }
            ctx.request_repaint();
        }
    };
    #[cfg(windows)]
    {
        let open = wake.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                }
            ) {
                open(TrayAction::Restore);
            }
        }));
    }
    #[cfg(target_os = "macos")]
    TrayIconEvent::set_event_handler(Some(|_| {}));
    MenuEvent::set_event_handler(Some(Arc::new(move |event| match event.id.as_ref() {
        "restore" => wake(TrayAction::Restore),
        "quit" => wake(TrayAction::Quit),
        _ => {}
    })));
    actions
}

#[cfg(target_os = "macos")]
fn application_menu() -> tray_icon::menu::Result<Menu> {
    use tray_icon::menu::{
        accelerator::{Accelerator, Code, CMD_OR_CTRL},
        PredefinedMenuItem as Standard, Submenu,
    };
    // winit's default Quit calls terminate: directly, skipping the close dialog.
    let quit = MenuItem::with_id(
        "quit",
        "Quit SSD Write Monitor…",
        true,
        Some(Accelerator::new(CMD_OR_CTRL, Code::KeyQ)),
    );
    let app = Submenu::with_items(
        "SSD Write Monitor",
        true,
        &[
            &Standard::about(Some("About SSD Write Monitor"), None),
            &Standard::separator(),
            &Standard::services(None),
            &Standard::separator(),
            &Standard::hide(Some("Hide SSD Write Monitor")),
            &Standard::hide_others(None),
            &Standard::show_all(None),
            &Standard::separator(),
            &quit,
        ],
    )?;
    let menu = Menu::with_items(&[&app])?;
    menu.init_for_nsapp();
    Ok(menu)
}

#[cfg(windows)]
fn native_window(handle: RawWindowHandle) -> Result<isize, &'static str> {
    match handle {
        RawWindowHandle::Win32(win) => Ok(win.hwnd.get()),
        _ => Err("Windows handle unavailable"),
    }
}

#[cfg(windows)]
fn show_window(window: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_SHOW};
    // HWND belongs to the root window; the receiver is owned by that window.
    unsafe {
        ShowWindowAsync(window as _, SW_SHOW);
    }
}

#[cfg(target_os = "macos")]
fn native_window(handle: RawWindowHandle) -> Result<isize, &'static str> {
    let RawWindowHandle::AppKit(view) = handle else {
        return Err("AppKit handle unavailable");
    };
    // eframe lends the NSView for this frame, on the AppKit main thread.
    let view = unsafe { view.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
    view.window()
        .map(|w| w.windowNumber())
        .ok_or("Window unavailable")
}

#[cfg(target_os = "macos")]
fn show_window(number: isize) {
    if let Some(main) = objc2::MainThreadMarker::new() {
        let app = objc2_app_kit::NSApplication::sharedApplication(main);
        if let Some(window) = app.windowWithWindowNumber(number) {
            if app.isHidden() {
                app.unhide(None);
            }
            if window.isMiniaturized() {
                window.deminiaturize(None);
            }
            // The ensuing viewport Focus command activates the application via
            // winit, including on macOS versions without NSApplication.activate.
            window.makeKeyAndOrderFront(None);
        }
    }
}

/// Small version of the sidebar drive mark, shared by the OS window and tray.
fn small_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon/tray.png"))
        .expect("embedded tray PNG")
}

pub fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon/monitor.png"))
        .expect("embedded app PNG")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icons_decode_with_transparent_corners() {
        for (icon, size) in [(small_icon(), 64), (app_icon(), 256)] {
            assert_eq!((icon.width, icon.height), (size, size));
            assert_eq!(icon.rgba[3], 0);
            assert!(icon.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
        }
    }

    #[test]
    fn native_close_is_intercepted_until_exit_is_confirmed() {
        let mut window = WindowState::Open;
        assert_eq!(
            window.request_close(),
            Some(egui::ViewportCommand::CancelClose)
        );
        assert_eq!(window, WindowState::Prompt);
        assert_eq!(
            window.request_close(),
            Some(egui::ViewportCommand::CancelClose)
        );
        assert_eq!(
            window.choose(Choice::Exit),
            Some(egui::ViewportCommand::Close)
        );
        assert_eq!(window.request_close(), None);
    }

    #[test]
    fn minimize_and_tray_are_distinct_and_cancel_keeps_window_open() {
        let mut window = WindowState::Prompt;
        assert_eq!(
            window.choose(Choice::Minimize),
            Some(egui::ViewportCommand::Minimized(true))
        );
        assert_eq!(window, WindowState::Open);
        window.request_close();
        assert_eq!(
            window.choose(Choice::Tray),
            Some(egui::ViewportCommand::Visible(false))
        );
        assert_eq!(window, WindowState::Hidden);
        window.request_close();
        assert_eq!(window.choose(Choice::Cancel), None);
        assert_eq!(window, WindowState::Open);
    }
}
