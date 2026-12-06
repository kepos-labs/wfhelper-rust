use std::{
    fmt,
    mem::size_of,
    ptr::{null, null_mut},
};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
    },
    Graphics::Gdi::{
        BeginPaint, CreateFontW, DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW,
        GetStockObject, InvalidateRect, MonitorFromWindow, SelectObject, SetBkMode,
        SetDCBrushColor, SetTextColor, DC_BRUSH, DEFAULT_GUI_FONT, DT_END_ELLIPSIS, DT_NOPREFIX,
        DT_SINGLELINE, DT_WORDBREAK, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
        TRANSPARENT,
    },
    System::{
        LibraryLoader::GetModuleHandleW,
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_T,
        },
        WindowsAndMessaging::*,
    },
};

const STYLE: u32 = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
const WIDTH: i32 = 360;
const HEIGHT: i32 = 110;
const MARGIN: i32 = 12;
const TITLE_LIMIT: usize = 96;
const BODY_LIMIT: usize = 1024;
const GAME_HOTKEY: i32 = 1;
const FOCUS_TIMER: usize = 1;
const LAYOUT_SLOT: i32 = 0;
const CLASS: &[u16] = &[
    87, 70, 72, 101, 108, 112, 101, 114, 82, 117, 115, 116, 79, 118, 101, 114, 108, 97, 121, 0,
];

#[derive(Debug)]
pub struct OverlayError {
    operation: &'static str,
    code: u32,
}

impl OverlayError {
    fn last(operation: &'static str) -> Self {
        // SAFETY: reads the current thread's error code immediately.
        Self {
            operation,
            code: unsafe { GetLastError() },
        }
    }
}

impl fmt::Display for OverlayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} impossible (Windows {})",
            self.operation, self.code
        )
    }
}

impl std::error::Error for OverlayError {}

pub struct Overlay {
    window: HWND,
    owner: HWND,
}

pub struct GameOverlay(Overlay);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    corner: Corner,
    percent: i32,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            corner: Corner::TopRight,
            percent: 100,
        }
    }
}

impl Layout {
    pub fn new(corner: Corner, percent: u8) -> Option<Self> {
        (75..=150).contains(&percent).then_some(Self {
            corner,
            percent: i32::from(percent),
        })
    }

    fn scale(self, pixels: i32) -> i32 {
        (pixels * self.percent + 50) / 100
    }

    fn packed(self) -> isize {
        (self.percent << 2 | self.corner as i32) as isize
    }

    fn from_packed(value: isize) -> Self {
        let corner = match value & 3 {
            0 => Corner::TopLeft,
            1 => Corner::TopRight,
            2 => Corner::BottomLeft,
            _ => Corner::BottomRight,
        };
        u8::try_from(value >> 2)
            .ok()
            .and_then(|percent| Self::new(corner, percent))
            .unwrap_or_default()
    }
}

impl GameOverlay {
    pub fn new(owner: HWND, title: &str, body: &str) -> Result<Self, OverlayError> {
        let overlay = Overlay::new(owner)?;
        overlay.set_content(title, body)?;
        // SAFETY: the overlay receives the hotkey on its owning UI thread.
        if unsafe {
            RegisterHotKey(
                overlay.window,
                GAME_HOTKEY,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                u32::from(VK_T),
            )
        } == 0
        {
            return Err(OverlayError::last("Raccourci Ctrl + Alt + T"));
        }
        Ok(Self(overlay))
    }

    pub fn set_content(&self, title: &str, body: &str) -> Result<(), OverlayError> {
        self.0.set_content(title, body)?;
        self.0.hide();
        // SAFETY: the previous visible panel may have armed its focus timer.
        unsafe { KillTimer(self.0.window, FOCUS_TIMER) };
        Ok(())
    }

    pub fn set_layout(&self, layout: Layout) {
        self.0.set_layout(layout);
    }
}

impl Drop for GameOverlay {
    fn drop(&mut self) {
        // SAFETY: the window and its registration belong to this UI thread.
        unsafe { UnregisterHotKey(self.0.window, GAME_HOTKEY) };
    }
}

pub fn foreground_game() -> Option<HWND> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() || IsIconic(window) != 0 {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut path = [0; 1024];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&path[..len as usize]);
        let executable = path.rsplit('\\').next()?;
        (executable.eq_ignore_ascii_case("Warframe.x64.exe")
            || executable.eq_ignore_ascii_case("Warframe.exe"))
        .then_some(window)
    }
}

impl Overlay {
    /// Create a hidden preview on the owner's UI thread. Keep it on that thread.
    pub fn new(owner: HWND) -> Result<Self, OverlayError> {
        // SAFETY: The class callback reads only its own window data. The
        // application owns the module and Win32 owns registered class data.
        unsafe {
            if owner.is_null() || IsWindow(owner) == 0 {
                return Err(OverlayError {
                    operation: "Fenêtre d’aperçu",
                    code: 1400,
                });
            }
            let instance = GetModuleHandleW(null());
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(window_proc);
            class.hInstance = instance;
            class.cbWndExtra = size_of::<isize>() as i32;
            class.lpszClassName = CLASS.as_ptr();
            if RegisterClassW(&class) == 0 {
                let error = OverlayError::last("Enregistrement de l’aperçu");
                if error.code != ERROR_CLASS_ALREADY_EXISTS {
                    return Err(error);
                }
            }
            let window = CreateWindowExW(
                STYLE,
                CLASS.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                WIDTH,
                HEIGHT,
                owner,
                null_mut(),
                instance,
                null(),
            );
            if window.is_null() {
                return Err(OverlayError::last("Création de l’aperçu"));
            }
            let overlay = Self { window, owner };
            if SetLayeredWindowAttributes(window, 0, 245, LWA_ALPHA) == 0 {
                return Err(OverlayError::last("Activation de la transparence"));
            }
            Ok(overlay)
        }
    }

    /// Move and show the localized panel above its owner without taking focus.
    pub fn set_layout(&self, layout: Layout) {
        // SAFETY: this window class reserves a pointer-sized slot exclusively for the layout.
        unsafe { SetWindowLongPtrW(self.window, LAYOUT_SLOT, layout.packed()) };
    }

    pub fn show_preview(&self, title: &str, body: &str) -> Result<(), OverlayError> {
        self.show_at(self.owner, HWND_NOTOPMOST, title, body)
    }

    pub fn show_in_game(&self, anchor: HWND, title: &str, body: &str) -> Result<(), OverlayError> {
        if unsafe { GetForegroundWindow() } != anchor {
            return Err(OverlayError {
                operation: "Affichage en jeu",
                code: 1400,
            });
        }
        self.show_at(anchor, HWND_TOPMOST, title, body)
    }

    fn show_at(
        &self,
        target: HWND,
        z_order: HWND,
        title: &str,
        body: &str,
    ) -> Result<(), OverlayError> {
        self.set_content(title, body)?;
        place(self.window, target, z_order, body.lines().count())
    }

    fn set_content(&self, title: &str, body: &str) -> Result<(), OverlayError> {
        let text: Vec<u16> = title
            .encode_utf16()
            .filter(|&unit| !matches!(unit, 0 | 10 | 13))
            .take(TITLE_LIMIT)
            .chain(std::iter::once(10))
            .chain(
                body.encode_utf16()
                    .filter(|&unit| unit != 0)
                    .take(BODY_LIMIT),
            )
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: the text remains valid for the synchronous call.
        if unsafe { SetWindowTextW(self.window, text.as_ptr()) } == 0 {
            return Err(OverlayError::last("Texte de l’aperçu"));
        }
        Ok(())
    }

    pub fn hide(&self) {
        // SAFETY: Win32 validates the handle, which belongs to this UI thread.
        unsafe { ShowWindow(self.window, SW_HIDE) };
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.window) != 0 }
    }
}

fn panel_bounds(
    anchor: RECT,
    work: Option<RECT>,
    layout: Layout,
    lines: usize,
) -> (i32, i32, i32, i32) {
    let (mut width, mut height) = (
        layout.scale(WIDTH),
        layout.scale(HEIGHT.max(52 + lines.min(12) as i32 * 25)),
    );
    if let Some(work) = work {
        width = width.min((work.right - work.left).max(1));
        height = height.min((work.bottom - work.top).max(1));
    }
    let margin = layout.scale(MARGIN);
    let mut x = match layout.corner {
        Corner::TopLeft | Corner::BottomLeft => anchor.left + margin,
        Corner::TopRight | Corner::BottomRight => anchor.right - width - margin,
    };
    let mut y = match layout.corner {
        Corner::TopLeft | Corner::TopRight => anchor.top + margin,
        Corner::BottomLeft | Corner::BottomRight => anchor.bottom - height - margin,
    };
    if let Some(work) = work {
        x = x.clamp(work.left, (work.right - width).max(work.left));
        y = y.clamp(work.top, (work.bottom - height).max(work.top));
    }
    (x, y, width, height)
}

fn place(window: HWND, target: HWND, z_order: HWND, lines: usize) -> Result<(), OverlayError> {
    // SAFETY: callers own the overlay on their UI thread and Win32 validates the target.
    unsafe {
        let mut anchor: RECT = std::mem::zeroed();
        if GetWindowRect(target, &mut anchor) == 0 {
            return Err(OverlayError::last("Position de la fenêtre d’aperçu"));
        }
        let monitor = MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST);
        let mut monitor_info: MONITORINFO = std::mem::zeroed();
        monitor_info.cbSize = size_of::<MONITORINFO>() as u32;
        let work =
            (GetMonitorInfoW(monitor, &mut monitor_info) != 0).then_some(monitor_info.rcWork);
        let layout = Layout::from_packed(GetWindowLongPtrW(window, LAYOUT_SLOT));
        let (x, y, width, height) = panel_bounds(anchor, work, layout, lines);
        if SetWindowPos(
            window,
            z_order,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        ) == 0
        {
            return Err(OverlayError::last("Affichage de l’aperçu"));
        }
        InvalidateRect(window, null(), 0);
    }
    Ok(())
}

impl Drop for Overlay {
    fn drop(&mut self) {
        // SAFETY: the window is owned by this guard on its creating UI thread.
        unsafe { DestroyWindow(self.window) };
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_HOTKEY if wparam == GAME_HOTKEY as usize => {
            if IsWindowVisible(window) != 0 {
                ShowWindow(window, SW_HIDE);
                KillTimer(window, FOCUS_TIMER);
            } else if let Some(game) = foreground_game() {
                let mut text = [0; TITLE_LIMIT + BODY_LIMIT + 2];
                let count =
                    GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
                let lines = text[..count].iter().filter(|&&unit| unit == 10).count();
                if SetTimer(window, FOCUS_TIMER, 150, None) != 0 {
                    // This window's user data holds the exact foreground anchor while visible.
                    SetWindowLongPtrW(window, GWLP_USERDATA, game as isize);
                    if place(window, game, HWND_TOPMOST, lines).is_err() {
                        KillTimer(window, FOCUS_TIMER);
                    }
                }
            }
            0
        }
        WM_TIMER if wparam == FOCUS_TIMER => {
            let anchor = GetWindowLongPtrW(window, GWLP_USERDATA) as HWND;
            if anchor.is_null() || GetForegroundWindow() != anchor || IsIconic(anchor) != 0 {
                ShowWindow(window, SW_HIDE);
                KillTimer(window, FOCUS_TIMER);
            }
            0
        }
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(window, &mut paint);
            let mut area: RECT = std::mem::zeroed();
            GetClientRect(window, &mut area);
            let layout = Layout::from_packed(GetWindowLongPtrW(window, LAYOUT_SLOT));
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, 0x002f_261f);
            FillRect(dc, &area, brush);
            let accent = RECT {
                right: area.right,
                bottom: layout.scale(3),
                ..area
            };
            SetDCBrushColor(dc, 0x00ec_e76e);
            FillRect(dc, &accent, brush);
            let font = if layout.percent == 100 {
                null_mut()
            } else {
                CreateFontW(
                    -layout.scale(14),
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    0,
                    0,
                    null(),
                )
            };
            let old = SelectObject(
                dc,
                if font.is_null() {
                    GetStockObject(DEFAULT_GUI_FONT)
                } else {
                    font
                },
            );
            SetBkMode(dc, TRANSPARENT as i32);

            let mut text = [0; TITLE_LIMIT + BODY_LIMIT + 2];
            let count =
                GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
            let text = &text[..count];
            let mut lines = text.splitn(2, |&unit| unit == 10);
            let title = lines.next().unwrap_or(&[]);
            let body = lines.next().unwrap_or(&[]);
            let mut title_area = RECT {
                left: layout.scale(16),
                top: layout.scale(14),
                right: area.right - layout.scale(16),
                bottom: layout.scale(35),
            };
            SetTextColor(dc, 0x00ec_e76e);
            DrawTextW(
                dc,
                title.as_ptr(),
                title.len() as i32,
                &mut title_area,
                DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
            let mut body_area = RECT {
                left: layout.scale(16),
                top: layout.scale(40),
                right: area.right - layout.scale(16),
                bottom: area.bottom - layout.scale(12),
            };
            SetTextColor(dc, 0x00f6_f3ec);
            DrawTextW(
                dc,
                body.as_ptr(),
                body.len() as i32,
                &mut body_area,
                DT_WORDBREAK | DT_NOPREFIX,
            );
            SelectObject(dc, old);
            if !font.is_null() {
                DeleteObject(font);
            }
            EndPaint(window, &paint);
            0
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null_mut;

    #[test]
    fn configured_layout_places_and_scales_panels_inside_the_target_monitor() {
        let anchor = RECT {
            left: -900,
            top: 100,
            right: -100,
            bottom: 700,
        };
        let work = RECT {
            left: -1000,
            top: 24,
            right: 0,
            bottom: 720,
        };
        assert_eq!(Layout::from_packed(0), Layout::default());
        assert_eq!(
            panel_bounds(anchor, Some(work), Layout::default(), 2),
            (-472, 112, 360, 110)
        );
        let large = Layout::new(Corner::BottomLeft, 150).unwrap();
        assert_eq!(Layout::from_packed(large.packed()), large);
        assert_eq!(
            panel_bounds(anchor, Some(work), large, 4),
            (-882, 454, 540, 228)
        );
        let small = RECT {
            left: -300,
            right: 0,
            top: 24,
            bottom: 224,
        };
        let bottom_right = Layout::new(Corner::BottomRight, 150).unwrap();
        assert_eq!(
            panel_bounds(anchor, Some(small), bottom_right, 6),
            (-300, 24, 300, 200)
        );
        assert!(Layout::new(Corner::TopLeft, 151).is_none());
    }

    #[test]
    fn preview_toggles_visibility_without_losing_click_through_or_no_activation() {
        unsafe {
            let class = [83, 84, 65, 84, 73, 67, 0]; // STATIC
            let owner = CreateWindowExW(
                WS_EX_NOACTIVATE,
                class.as_ptr(),
                null_mut(),
                WS_POPUP,
                40,
                40,
                640,
                480,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(!owner.is_null());
            let foreground = GetForegroundWindow();
            let overlay = Overlay::new(owner).expect("native preview window");
            let needed = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            assert_eq!(
                GetWindowLongPtrW(overlay.window, GWL_EXSTYLE) as u32 & needed,
                needed
            );
            assert!(!overlay.is_visible());
            overlay
                .show_preview("Aperçu", "Récompenses de relique")
                .unwrap();
            assert!(overlay.is_visible());
            assert_ne!(GetForegroundWindow(), overlay.window);
            assert_ne!(foreground, overlay.window);
            assert_eq!(
                SendMessageW(overlay.window, WM_NCHITTEST, 0, 0),
                HTTRANSPARENT as isize
            );
            assert_eq!(
                SendMessageW(overlay.window, WM_MOUSEACTIVATE, 0, 0),
                MA_NOACTIVATE as isize
            );
            overlay.hide();
            assert!(!overlay.is_visible());
            if foreground_game().is_none() {
                SendMessageW(overlay.window, WM_HOTKEY, GAME_HOTKEY as usize, 0);
                assert!(!overlay.is_visible(), "hotkey is ignored outside Warframe");
            }
            let handle = overlay.window;
            drop(overlay);
            assert_eq!(IsWindow(handle), 0);
            DestroyWindow(owner);
        }
    }
}
