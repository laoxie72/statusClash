use std::{
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::*,
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
        },
        System::Threading::*,
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, VK_LBUTTON},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

fn anchor(r: RECT, width: i32, height: i32, dpi: u32) -> (i32, i32) {
    let margin = (12 * dpi.max(96) as i32 + 48) / 96;
    (
        (r.right - width - margin).max(r.left),
        (r.bottom - height - margin).max(r.top),
    )
}

fn owner(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    pid
}
fn find() -> Option<(HWND, u32)> {
    // Validate the executable as another application may have the same caption.
    unsafe {
        let hwnd = FindWindowW(null_mut(), w!("Clash Verge"));
        if hwnd.is_null() {
            return None;
        }
        let pid = owner(hwnd);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(process);
        (ok != 0
            && String::from_utf16_lossy(&buf[..n as usize])
                .to_ascii_lowercase()
                .ends_with(r"\clash-verge.exe"))
        .then_some((hwnd, pid))
    }
}
// WS_EX_LAYERED can be set by winit before our first tick. A window may
// pass IsWindowVisible yet never be composited until its alpha is initialized.
fn has_layer_alpha(hwnd: HWND) -> bool {
    let mut alpha = 0;
    let mut flags = 0;
    let ok = unsafe { GetLayeredWindowAttributes(hwnd, null_mut(), &mut alpha, &mut flags) };
    ok != 0 && flags & LWA_ALPHA != 0 && alpha == 255
}

fn work_area() -> Option<RECT> {
    let mut area = RECT::default();
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0) };
    (ok != 0).then_some(area)
}

const HOLD: Duration = Duration::from_millis(150);

#[derive(Default)]
struct Press(Option<Instant>);
impl Press {
    fn update(&mut self, pressed: bool, down: bool) {
        if !down {
            self.0 = None;
        } else if pressed {
            self.0 = Some(Instant::now());
        }
    }
    fn ready(&mut self, now: Instant) -> bool {
        self.0
            .take_if(|start| now.duration_since(*start) >= HOLD)
            .is_some()
    }
}

fn fit_position((x, y): (i32, i32), w: i32, h: i32) -> (i32, i32) {
    let rect = RECT {
        left: x,
        top: y,
        right: x.saturating_add(w),
        bottom: y.saturating_add(h),
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return (x, y);
        }
    }
    let r = info.rcWork;
    (
        x.clamp(r.left, (r.right - w).max(r.left)),
        y.clamp(r.top, (r.bottom - h).max(r.top)),
    )
}
pub struct Follower {
    pub position: Option<(i32, i32)>,
    press: Press,
    pub hwnd: HWND,
    target: Option<(HWND, u32)>,
    retry: u32,
}
impl Follower {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            position: None,
            press: Press::default(),
            target: None,
            retry: 0,
        }
    }
    pub fn pointer(&mut self, pressed: bool, down: bool) {
        self.press.update(pressed, down);
    }
    pub fn start_move(&mut self) -> bool {
        if !self.press.ready(Instant::now()) {
            return false;
        }
        let mut cursor = POINT::default();
        unsafe {
            if GetKeyState(VK_LBUTTON as i32) >= 0 || GetCursorPos(&mut cursor) == 0 {
                return false;
            }
            let coords = ((cursor.x as u16 as u32) | ((cursor.y as u16 as u32) << 16)) as isize;
            ReleaseCapture();
            // Synchronous: Windows drives the modal move loop until release or Escape.
            SendMessageW(self.hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, coords);
            let mut r = RECT::default();
            if GetWindowRect(self.hwnd, &mut r) == 0 {
                return false;
            }
            self.position = Some(fit_position(
                (r.left, r.top),
                r.right - r.left,
                r.bottom - r.top,
            ));
            true
        }
    }
    fn target(&mut self) -> Option<HWND> {
        if let Some((hwnd, pid)) = self.target
            && owner(hwnd) == pid
        {
            return Some(hwnd);
        }
        if self.retry > 0 {
            self.retry -= 1;
            return None;
        }
        self.target = find();
        self.retry = if self.target.is_some() { 0 } else { 5 };
        self.target.map(|t| t.0)
    }
    pub fn tick(&mut self, enabled: bool, desktop: bool) {
        let hwnd = self.hwnd;
        unsafe {
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let mut desired =
                (style | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_LAYERED)
                    & !WS_EX_APPWINDOW;
            if desktop {
                desired &= !WS_EX_TRANSPARENT;
            }
            if !desktop || !enabled {
                self.press = Press::default();
            }
            if style != desired {
                SetWindowLongW(hwnd, GWL_EXSTYLE, desired as i32);
            }
            // Keep per-pixel transparency in egui, with no extra global dimming.
            if !has_layer_alpha(hwnd) {
                SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            }
            let visible = IsWindowVisible(hwnd) != 0;
            if !enabled {
                if visible {
                    ShowWindow(hwnd, SW_HIDE);
                }
                return;
            }
            let pinned = style & WS_EX_TOPMOST != 0;
            if desktop {
                let mut current = RECT::default();
                let Some(area) = work_area() else { return };
                if GetWindowRect(hwnd, &mut current) == 0 {
                    return;
                }
                let w = current.right - current.left;
                let h = current.bottom - current.top;
                let (x, y) = if let Some(pos) = self.position {
                    let pos = fit_position(pos, w, h);
                    self.position = Some(pos);
                    pos
                } else {
                    anchor(area, w, h, GetDpiForWindow(hwnd))
                };
                if !visible || !pinned || current.left != x || current.top != y {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        x,
                        y,
                        0,
                        0,
                        SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                    );
                    if !visible {
                        windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                            hwnd,
                            std::ptr::null(),
                            0,
                        );
                    }
                }
                return;
            }
            let Some(target) = self
                .target()
                .filter(|&w| IsWindowVisible(w) != 0 && IsIconic(w) == 0)
            else {
                if visible {
                    ShowWindow(hwnd, SW_HIDE);
                }
                return;
            };
            let mut r = RECT::default();
            let mut current = RECT::default();
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(target, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
            if cloaked != 0
                || GetWindowRect(target, &mut r) == 0
                || GetWindowRect(hwnd, &mut current) == 0
            {
                if visible {
                    ShowWindow(hwnd, SW_HIDE);
                }
                return;
            }
            // DWM excludes invisible resize borders. GetWindowRect is the fallback.
            let mut frame = RECT::default();
            if DwmGetWindowAttribute(
                target,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&raw mut frame).cast(),
                size_of::<RECT>() as u32,
            ) == 0
            {
                r = frame;
            }
            let (x, y) = anchor(
                r,
                current.right - current.left,
                current.bottom - current.top,
                GetDpiForWindow(target),
            );
            let top = GetWindowLongW(target, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
            if pinned && !top {
                SetWindowPos(
                    hwnd,
                    HWND_NOTOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
            let above = GetWindow(target, GW_HWNDPREV);
            let mut flags = SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOOWNERZORDER;
            if !visible {
                flags |= SWP_SHOWWINDOW
            }
            if above == hwnd {
                flags |= SWP_NOZORDER
            }
            if !visible || above != hwnd || current.left != x || current.top != y {
                let after = if top {
                    HWND_TOPMOST
                } else if above.is_null()
                    || GetWindowLongW(above, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0
                {
                    HWND_TOP
                } else {
                    above
                };
                SetWindowPos(hwnd, after, x, y, 0, 0, flags);
                if !visible {
                    windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hold_threshold() {
        let start = Instant::now();
        let mut press = Press(Some(start));
        assert!(!press.ready(start + Duration::from_millis(149)));
        assert!(press.ready(start + HOLD));
        assert!(!press.ready(start + HOLD));
        press.update(true, true);
        press.update(false, false);
        assert!(!press.ready(start + Duration::from_secs(1)));
    }
    #[test]
    fn tracks_bounds_and_scaling() {
        let mut r = RECT {
            left: -1000,
            top: 40,
            right: -100,
            bottom: 800,
        };
        assert_eq!(anchor(r, 300, 340, 96), (-412, 448));
        r.right += 50;
        r.bottom += 100;
        assert_eq!(anchor(r, 450, 510, 144), (-518, 372));
    }
    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn move_resize_minimize_restore() {
        unsafe {
            let create = |w, h| {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    w!("STATIC"),
                    w!("StatusClash test"),
                    WS_POPUP,
                    10,
                    10,
                    w,
                    h,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            let target = create(650, 500);
            let overlay = create(300, 340);
            assert!(!target.is_null() && !overlay.is_null());
            let style = GetWindowLongW(overlay, GWL_EXSTYLE) as u32;
            SetWindowLongW(
                overlay,
                GWL_EXSTYLE,
                (style | WS_EX_LAYERED | WS_EX_TRANSPARENT) as i32,
            );
            let mut f = Follower::new(overlay);
            f.target = Some((target, owner(target)));
            f.tick(true, false);
            assert_eq!(IsWindowVisible(overlay), 0);
            ShowWindow(target, SW_SHOWNOACTIVATE);
            f.tick(true, false);
            assert_ne!(IsWindowVisible(overlay), 0);
            assert!(has_layer_alpha(overlay));
            SetLayeredWindowAttributes(overlay, 0, 0, LWA_ALPHA);
            f.tick(true, false);
            assert!(has_layer_alpha(overlay));
            let mut before = RECT::default();
            GetWindowRect(overlay, &mut before);
            SetWindowPos(
                target,
                null_mut(),
                70,
                90,
                700,
                600,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            f.tick(true, false);
            let mut after = RECT::default();
            GetWindowRect(overlay, &mut after);
            assert_eq!(
                (after.left - before.left, after.top - before.top),
                (110, 180)
            );
            ShowWindow(target, SW_SHOWMINNOACTIVE);
            f.tick(true, false);
            assert_eq!(IsWindowVisible(overlay), 0);
            ShowWindow(target, SW_SHOWNOACTIVATE);
            f.tick(true, false);
            assert_ne!(IsWindowVisible(overlay), 0);
            assert!(has_layer_alpha(overlay));
            f.tick(true, true);
            assert_eq!(
                GetWindowLongW(overlay, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT,
                0
            );
            let mut pinned = RECT::default();
            GetWindowRect(overlay, &mut pinned);
            assert_eq!(
                (pinned.left, pinned.top),
                anchor(
                    work_area().unwrap(),
                    pinned.right - pinned.left,
                    pinned.bottom - pinned.top,
                    GetDpiForWindow(overlay)
                )
            );
            assert_ne!(
                GetWindowLongW(overlay, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST,
                0
            );
            f.position = Some((120, 110));
            f.tick(true, true);
            GetWindowRect(overlay, &mut pinned);
            assert_eq!(
                (pinned.left, pinned.top),
                fit_position((120, 110), 300, 340)
            );
            ShowWindow(target, SW_SHOWMINNOACTIVE);
            f.tick(true, true);
            assert_ne!(IsWindowVisible(overlay), 0);
            f.tick(false, true);
            assert_eq!(IsWindowVisible(overlay), 0);
            f.tick(true, false);
            assert_eq!(IsWindowVisible(overlay), 0);
            ShowWindow(target, SW_SHOWNOACTIVATE);
            f.tick(true, false);
            assert_eq!(
                GetWindowLongW(overlay, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST,
                0
            );
            assert_ne!(
                GetWindowLongW(overlay, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT,
                0
            );
            let mut restored = RECT::default();
            GetWindowRect(overlay, &mut restored);
            assert_eq!((restored.left, restored.top), (after.left, after.top));
            f.tick(false, false);
            assert_eq!(IsWindowVisible(overlay), 0);
            DestroyWindow(overlay);
            DestroyWindow(target);
        }
    }
}
