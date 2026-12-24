use crate::{
    settings::{Settings, directory},
    ui::Feed,
    window::Follower,
};
use std::{cell::RefCell, ptr::null_mut};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

struct State {
    follower: Follower,
    show: CheckMenuItem,
    follow: CheckMenuItem,
    probe: CheckMenuItem,
    quit: MenuItem,
    feed: Feed,
    icon: TrayIcon,
    tooltip: String,
    updated: Option<std::time::Instant>,
    hidden_ticks: u8,
}
impl State {
    fn save(&self) {
        let prefs = Settings {
            show: self.show.is_checked(),
            desktop: !self.follow.is_checked(),
            probe: self.probe.is_checked(),
            position: self.follower.position,
        };
        if let Err(error) = directory().and_then(|dir| prefs.save(&dir)) {
            eprintln!("Cannot save preferences: {error}");
        }
    }
}
pub fn pointer(pressed: bool, down: bool) {
    STATE.with(|slot| {
        let Ok(mut state) = slot.try_borrow_mut() else {
            return;
        };
        if let Some(s) = state.as_mut()
            && !s.follow.is_checked()
        {
            s.follower.pointer(pressed, down);
        }
    });
}
thread_local! {
    #[allow(clippy::missing_const_for_thread_local, reason="Rust 1.100 flags the already-const initializer in thread_local!")]
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}
pub struct Tray(usize);
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            KillTimer(null_mut(), self.0);
        }
        STATE.with(|s| {
            s.take();
        });
    }
}
// Win32 dispatches timer messages even when eframe stops painting a hidden window.
unsafe extern "system" fn tick(_: HWND, _: u32, id: usize, _: u32) {
    STATE.with(|slot| {
        let Ok(mut guard) = slot.try_borrow_mut() else {
            return;
        };
        let Some(s) = guard.as_mut() else { return };
        let mut changed = false;
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *s.quit.id() {
                unsafe {
                    KillTimer(null_mut(), id);
                    close(s.follower.hwnd);
                }
                return;
            }
            if event.id == *s.probe.id() || event.id == *s.show.id() || event.id == *s.follow.id() {
                changed = true;
                s.save();
            }
            if event.id == *s.probe.id() {
                s.feed.enable_probe(s.probe.is_checked());
            }
        }
        if !changed && s.hidden_ticks > 0 {
            s.hidden_ticks -= 1;
            return;
        }
        let show = s.show.is_checked();
        let desktop = !s.follow.is_checked();
        // Keep the mutable borrow across the native move so nested timer ticks
        // cannot snap the window back to its previous position.
        if show && desktop && s.follower.start_move() {
            s.save();
        }
        s.follower.tick(show, desktop);
        s.hidden_ticks = if unsafe { IsWindowVisible(s.follower.hwnd) } == 0 {
            4
        } else {
            0
        };
        s.feed
            .visible(unsafe { IsWindowVisible(s.follower.hwnd) != 0 });
        if s.updated.is_some_and(|t| t.elapsed().as_millis() < 500) {
            return;
        }
        s.updated = Some(std::time::Instant::now());
        let tip = s.feed.tooltip();
        if tip != s.tooltip {
            let _ = s.icon.set_tooltip(Some(&tip));
            s.tooltip = tip;
        }
    });
}
unsafe fn close(hwnd: HWND) {
    // A hidden winit window needs one last paint to process CloseRequested.
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            SetWindowPos(
                hwnd,
                null_mut(),
                -10000,
                -10000,
                0,
                0,
                SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            );
        }
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}
fn icon() -> Result<Icon, tray_icon::BadIcon> {
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for (i, h) in [10, 20, 28, 18, 8].into_iter().enumerate() {
        for x in 2 + i * 6..6 + i * 6 {
            for y in 16 - h / 2..16 + h / 2 {
                let offset = (y * 32 + x) * 4;
                rgba[offset..offset + 4].copy_from_slice(if i < 3 {
                    &[85, 184, 255, 255]
                } else {
                    &[64, 222, 172, 255]
                });
            }
        }
    }
    Icon::from_rgba(rgba, 32, 32)
}
pub fn install(hwnd: HWND, feed: Feed) -> Result<Tray, Box<dyn std::error::Error + Send + Sync>> {
    let prefs = Settings::load(&directory()?)?;
    feed.enable_probe(prefs.probe);
    let show = CheckMenuItem::new("显示悬浮窗", true, prefs.show, None);
    let follow = CheckMenuItem::new("固定在 Clash", true, !prefs.desktop, None);
    let probe = CheckMenuItem::new("检测 Google 连通性", true, prefs.probe, None);
    let quit = MenuItem::new("退出 StatusClash", true, None);
    let menu = Menu::new();
    menu.append_items(&[
        &show,
        &follow,
        &probe,
        &PredefinedMenuItem::separator(),
        &quit,
    ])?;
    let icon = TrayIconBuilder::new()
        .with_icon(icon()?)
        .with_tooltip("StatusClash")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(true)
        .build()?;
    let mut follower = Follower::new(hwnd);
    follower.position = prefs.position;
    let id = unsafe { SetTimer(null_mut(), 0, 32, Some(tick)) };
    if id == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    STATE.with(|s| {
        s.replace(Some(State {
            follower,
            show,
            follow,
            probe,
            quit,
            feed,
            icon,
            tooltip: String::new(),
            updated: None,
            hidden_ticks: 0,
        }))
    });
    Ok(Tray(id))
}
