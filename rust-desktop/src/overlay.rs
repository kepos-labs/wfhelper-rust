mod rewards;
use rewards::PickerScrollKeys;
pub use rewards::{RelicCard, RewardCard, RewardCards, MAX_PICKER_CARDS};

use std::{
    fmt,
    mem::size_of,
    ptr::{null, null_mut},
};

use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    },
    Graphics::Gdi::{
        BeginPaint, ClientToScreen, CreateFontW, DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW,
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
            RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
            VK_NEXT, VK_PRIOR, VK_T,
        },
        WindowsAndMessaging::*,
    },
};

const STYLE: u32 = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
const WIDTH: i32 = 360;
const HEIGHT: i32 = 110;
const DEFAULT_ALPHA: u8 = 245;
const MARGIN: i32 = 12;
const TITLE_LIMIT: usize = 96;
const BODY_LIMIT: usize = 1024;
const GAME_HOTKEY: i32 = 1;
const PICKER_SCROLL_UP_HOTKEY: i32 = 2;
const PICKER_SCROLL_DOWN_HOTKEY: i32 = 3;
const FOCUS_TIMER: usize = 1;
const LAYOUT_SLOT: i32 = 0;
const REWARDS_SLOT: i32 = size_of::<isize>() as i32;
const COMPARISON_SLOT: i32 = 2 * size_of::<isize>() as i32;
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
    rewards: Option<Box<RewardCards>>,
    comparison: Option<Box<[Vec<u16>; 2]>>,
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
    alpha: u8,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            corner: Corner::TopRight,
            percent: 100,
            alpha: DEFAULT_ALPHA,
        }
    }
}

impl Layout {
    pub fn new(corner: Corner, percent: u8) -> Option<Self> {
        (75..=150).contains(&percent).then_some(Self {
            corner,
            percent: i32::from(percent),
            alpha: DEFAULT_ALPHA,
        })
    }

    pub fn with_opacity(self, opacity: u8) -> Option<Self> {
        (25..=100).contains(&opacity).then_some(Self {
            alpha: ((u16::from(opacity) * 255 + 50) / 100) as u8,
            ..self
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
        Self::register_toggle(&overlay)?;
        Ok(Self(overlay))
    }

    pub fn new_picker(owner: HWND, cards: RewardCards) -> Result<Self, OverlayError> {
        let mut overlay = Overlay::new(owner)?;
        overlay.set_reward_cards(cards);
        Self::register_toggle(&overlay)?;
        Ok(Self(overlay))
    }

    fn register_toggle(overlay: &Overlay) -> Result<(), OverlayError> {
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
        Ok(())
    }

    pub fn set_content(&self, title: &str, body: &str) -> Result<(), OverlayError> {
        self.0.set_content(title, body)?;
        self.0.hide();
        // SAFETY: the previous visible panel may have armed its focus timer.
        unsafe { KillTimer(self.0.window, FOCUS_TIMER) };
        Ok(())
    }

    pub fn set_picker_content(&mut self, cards: RewardCards) {
        self.0.hide();
        unsafe { KillTimer(self.0.window, FOCUS_TIMER) };
        self.0.set_reward_cards(cards);
    }

    pub fn set_layout(&self, layout: Layout) -> Result<(), OverlayError> {
        self.0.set_layout(layout)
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
            class.cbWndExtra = 3 * size_of::<isize>() as i32;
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
            let overlay = Self {
                window,
                owner,
                rewards: None,
                comparison: None,
            };
            if SetLayeredWindowAttributes(window, 0, DEFAULT_ALPHA, LWA_ALPHA) == 0 {
                return Err(OverlayError::last("Activation de la transparence"));
            }
            Ok(overlay)
        }
    }

    /// Move and show the localized panel above its owner without taking focus.
    pub fn set_layout(&self, layout: Layout) -> Result<(), OverlayError> {
        // SAFETY: this live layered window belongs to the calling UI thread.
        if unsafe { SetLayeredWindowAttributes(self.window, 0, layout.alpha, LWA_ALPHA) } == 0 {
            return Err(OverlayError::last("Réglage de l’opacité"));
        }
        // SAFETY: this window class reserves a pointer-sized slot exclusively for the layout.
        unsafe { SetWindowLongPtrW(self.window, LAYOUT_SLOT, layout.packed()) };
        Ok(())
    }

    pub fn show_preview(&self, title: &str, body: &str) -> Result<(), OverlayError> {
        self.show_at(self.owner, HWND_NOTOPMOST, title, body)
    }

    pub fn show_comparison_preview(
        &mut self,
        title: &str,
        left: &str,
        right: &str,
    ) -> Result<(), OverlayError> {
        self.set_content(title, "")?;
        let columns =
            Box::new([left, right].map(|text| text.encode_utf16().take(BODY_LIMIT).collect()));
        // The window procedure borrows these columns on this thread. Replace its
        // pointer before dropping the previous box.
        unsafe {
            SetWindowLongPtrW(
                self.window,
                COMPARISON_SLOT,
                &*columns as *const [Vec<u16>; 2] as isize,
            );
        }
        self.comparison = Some(columns);
        place(
            self.window,
            self.owner,
            HWND_NOTOPMOST,
            PanelSize::Comparison(left.lines().count().max(right.lines().count())),
        )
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

    pub fn show_reward_preview(&mut self, cards: RewardCards) -> Result<(), OverlayError> {
        self.show_rewards_at(self.owner, HWND_NOTOPMOST, cards)
    }

    pub fn show_rewards_in_game(
        &mut self,
        anchor: HWND,
        cards: RewardCards,
    ) -> Result<(), OverlayError> {
        if unsafe { GetForegroundWindow() } != anchor {
            return Err(OverlayError {
                operation: "Affichage en jeu",
                code: 1400,
            });
        }
        self.show_rewards_at(anchor, HWND_TOPMOST, cards)
    }

    pub fn show_rewards_under_slots(
        owner: HWND,
        anchor: HWND,
        layout: Layout,
        cards: RewardCards,
        frame_size: (i32, i32),
        centers: &[i32],
        top: i32,
    ) -> Result<Vec<Self>, OverlayError> {
        let invalid = || OverlayError {
            operation: "Position des cartes de récompense",
            code: 1400,
        };
        let mut client: RECT = unsafe { std::mem::zeroed() };
        let mut origin = POINT { x: 0, y: 0 };
        if cards.is_picker()
            || cards.len() != centers.len()
            || unsafe {
                GetForegroundWindow() != anchor
                    || GetClientRect(anchor, &mut client) == 0
                    || ClientToScreen(anchor, &mut origin) == 0
            }
            || (client.right, client.bottom) != frame_size
        {
            return Err(invalid());
        }
        client.left = origin.x;
        client.top = origin.y;
        client.right += origin.x;
        client.bottom += origin.y;
        let positions = reward_slot_positions(client, layout, centers, top).ok_or_else(invalid)?;
        Self::show_attached_rewards(owner, layout, cards, &positions)
    }

    fn show_attached_rewards(
        owner: HWND,
        layout: Layout,
        cards: RewardCards,
        positions: &[(i32, i32, i32, i32)],
    ) -> Result<Vec<Self>, OverlayError> {
        cards
            .into_attached_cards()
            .map(|(index, card)| {
                let (x, y, width, height) = positions[index];
                let mut overlay = Self::new(owner)?;
                overlay.set_layout(layout)?;
                overlay.set_reward_cards(card);
                // SAFETY: this window is owned by the current UI thread.
                unsafe {
                    if SetWindowPos(
                        overlay.window, HWND_TOPMOST, x, y, width, height,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
                    ) == 0 {
                        return Err(OverlayError::last("Affichage de la carte de récompense"));
                    }
                    InvalidateRect(overlay.window, null(), 0);
                }
                Ok(overlay)
            })
            .collect()
    }

    fn show_rewards_at(
        &mut self,
        target: HWND,
        z_order: HWND,
        cards: RewardCards,
    ) -> Result<(), OverlayError> {
        let count = cards.len();
        let picker = cards.is_picker();
        if !picker {
            self.unregister_picker_scroll_hotkeys();
        }
        self.set_reward_cards(cards);
        if picker {
            self.register_picker_scroll_hotkeys();
        }
        let result = place(
            self.window,
            target,
            z_order,
            PanelSize::Rewards(count, picker),
        );
        if result.is_err() {
            self.unregister_picker_scroll_hotkeys();
        }
        result
    }

    fn set_reward_cards(&mut self, cards: RewardCards) {
        if let Some(previous) = self.rewards.as_deref() {
            if self.is_visible() && previous.is_picker() && cards.is_picker() {
                cards.set_picker_row(previous.picker_row());
                cards.set_picker_scroll_keys(previous.picker_scroll_keys());
            }
        }
        let cards = Box::new(cards);
        // The window and the box belong to this UI thread. Replace the callback's
        // pointer before dropping any previous box, and destroy the window first.
        unsafe {
            SetWindowLongPtrW(self.window, COMPARISON_SLOT, 0);
            SetWindowLongPtrW(
                self.window,
                REWARDS_SLOT,
                &*cards as *const RewardCards as isize,
            )
        };
        self.rewards = Some(cards);
    }

    fn register_picker_scroll_hotkeys(&self) {
        if let Some(cards) = self.rewards.as_deref() {
            register_picker_scroll_hotkeys(self.window, cards);
        }
    }

    fn unregister_picker_scroll_hotkeys(&self) {
        if let Some(cards) = self.rewards.as_deref() {
            unregister_picker_scroll_hotkeys(self.window, cards);
        }
    }

    fn show_at(
        &self,
        target: HWND,
        z_order: HWND,
        title: &str,
        body: &str,
    ) -> Result<(), OverlayError> {
        self.set_content(title, body)?;
        place(
            self.window,
            target,
            z_order,
            PanelSize::Text(body.lines().count()),
        )
    }

    fn set_content(&self, title: &str, body: &str) -> Result<(), OverlayError> {
        self.unregister_picker_scroll_hotkeys();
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
        unsafe {
            SetWindowLongPtrW(self.window, REWARDS_SLOT, 0);
            SetWindowLongPtrW(self.window, COMPARISON_SLOT, 0);
        }
        Ok(())
    }

    pub fn hide(&self) {
        self.unregister_picker_scroll_hotkeys();
        // SAFETY: Win32 validates the handle, which belongs to this UI thread.
        unsafe { ShowWindow(self.window, SW_HIDE) };
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.window) != 0 }
    }
}

fn register_picker_scroll_hotkeys(window: HWND, cards: &RewardCards) {
    if !cards.is_picker() || cards.picker_scroll_keys().is_some() {
        return;
    }
    let register = |modifiers, up, down| unsafe {
        if RegisterHotKey(
            window,
            PICKER_SCROLL_UP_HOTKEY,
            modifiers | MOD_NOREPEAT,
            u32::from(up),
        ) == 0
        {
            return false;
        }
        if RegisterHotKey(
            window,
            PICKER_SCROLL_DOWN_HOTKEY,
            modifiers | MOD_NOREPEAT,
            u32::from(down),
        ) == 0
        {
            UnregisterHotKey(window, PICKER_SCROLL_UP_HOTKEY);
            return false;
        }
        true
    };
    let keys = if register(MOD_CONTROL | MOD_ALT, VK_PRIOR, VK_NEXT) {
        Some(PickerScrollKeys::ControlAlt)
    } else if register(MOD_CONTROL | MOD_SHIFT, VK_PRIOR, VK_NEXT) {
        Some(PickerScrollKeys::ControlShift)
    } else {
        None
    };
    cards.set_picker_scroll_keys(keys);
}

fn unregister_picker_scroll_hotkeys(window: HWND, cards: &RewardCards) {
    if cards.picker_scroll_keys().is_some() {
        unsafe {
            UnregisterHotKey(window, PICKER_SCROLL_UP_HOTKEY);
            UnregisterHotKey(window, PICKER_SCROLL_DOWN_HOTKEY);
        }
        cards.set_picker_scroll_keys(None);
    }
}

enum PanelSize {
    Text(usize),
    Comparison(usize),
    Rewards(usize, bool),
}

fn reward_slot_positions(
    client: RECT,
    layout: Layout,
    centers: &[i32],
    top: i32,
) -> Option<Vec<(i32, i32, i32, i32)>> {
    let (width, height) = rewards::attached_size(layout);
    let client_width = client.right - client.left;
    let client_height = client.bottom - client.top;
    if centers.is_empty() || top < 0 || top + height > client_height {
        return None;
    }
    let spacing = centers.windows(2).map(|pair| pair[1] - pair[0]).min();
    let width = width.min(spacing.map_or(width, |spacing| spacing - layout.scale(6)));
    if width <= 0 {
        return None;
    }
    centers
        .iter()
        .map(|&center| {
            let left = center - width / 2;
            (left >= 0 && left + width <= client_width)
                .then_some((client.left + left, client.top + top, width, height))
        })
        .collect()
}

fn panel_bounds(
    anchor: RECT,
    work: Option<RECT>,
    layout: Layout,
    panel: PanelSize,
) -> (i32, i32, i32, i32) {
    let (max_width, max_height) = work
        .map(|work| {
            (
                (work.right - work.left).max(1),
                (work.bottom - work.top).max(1),
            )
        })
        .unwrap_or((i32::MAX, i32::MAX));
    let (width, height) = match panel {
        PanelSize::Text(lines) | PanelSize::Comparison(lines) => (
            layout
                .scale(if matches!(panel, PanelSize::Comparison(_)) {
                    WIDTH * 2
                } else {
                    WIDTH
                })
                .min(max_width),
            layout.scale(HEIGHT.max(52 + lines.min(12) as i32 * 25)),
        ),
        PanelSize::Rewards(count, picker) => {
            rewards::panel_size(layout, count, max_width, max_height, picker)
        }
    };
    let height = height.min(max_height);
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

fn place(window: HWND, target: HWND, z_order: HWND, panel: PanelSize) -> Result<(), OverlayError> {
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
        let (x, y, width, height) = panel_bounds(anchor, work, layout, panel);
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
        self.unregister_picker_scroll_hotkeys();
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
        WM_HOTKEY
            if wparam == PICKER_SCROLL_UP_HOTKEY as usize
                || wparam == PICKER_SCROLL_DOWN_HOTKEY as usize =>
        {
            if IsWindowVisible(window) == 0 {
                return 0;
            }
            let mut area: RECT = std::mem::zeroed();
            if GetClientRect(window, &mut area) == 0 {
                return 0;
            }
            let layout = Layout::from_packed(GetWindowLongPtrW(window, LAYOUT_SLOT));
            let cards = GetWindowLongPtrW(window, REWARDS_SLOT) as *const RewardCards;
            if let Some(cards) = cards.as_ref() {
                let direction = if wparam == PICKER_SCROLL_UP_HOTKEY as usize {
                    -1
                } else {
                    1
                };
                if rewards::scroll_picker(
                    cards,
                    layout,
                    area.right - area.left,
                    area.bottom - area.top,
                    direction,
                ) {
                    InvalidateRect(window, null(), 0);
                }
            }
            0
        }
        WM_HOTKEY if wparam == GAME_HOTKEY as usize => {
            if IsWindowVisible(window) != 0 {
                if let Some(cards) =
                    (GetWindowLongPtrW(window, REWARDS_SLOT) as *const RewardCards).as_ref()
                {
                    unregister_picker_scroll_hotkeys(window, cards);
                }
                ShowWindow(window, SW_HIDE);
                KillTimer(window, FOCUS_TIMER);
            } else if let Some(game) = foreground_game() {
                let mut text = [0; TITLE_LIMIT + BODY_LIMIT + 2];
                let count =
                    GetWindowTextW(window, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
                let cards =
                    (GetWindowLongPtrW(window, REWARDS_SLOT) as *const RewardCards).as_ref();
                let panel = cards.map_or_else(
                    || PanelSize::Text(text[..count].iter().filter(|&&unit| unit == 10).count()),
                    |cards| {
                        if cards.is_picker() {
                            register_picker_scroll_hotkeys(window, cards);
                        }
                        PanelSize::Rewards(cards.len(), cards.is_picker())
                    },
                );
                if SetTimer(window, FOCUS_TIMER, 150, None) != 0 {
                    // This window's user data holds the exact foreground anchor while visible.
                    SetWindowLongPtrW(window, GWLP_USERDATA, game as isize);
                    if place(window, game, HWND_TOPMOST, panel).is_err() {
                        KillTimer(window, FOCUS_TIMER);
                        if let Some(cards) = cards {
                            unregister_picker_scroll_hotkeys(window, cards);
                        }
                    }
                } else if let Some(cards) = cards {
                    unregister_picker_scroll_hotkeys(window, cards);
                }
            }
            0
        }
        WM_TIMER if wparam == FOCUS_TIMER => {
            let anchor = GetWindowLongPtrW(window, GWLP_USERDATA) as HWND;
            if anchor.is_null() || GetForegroundWindow() != anchor || IsIconic(anchor) != 0 {
                if let Some(cards) =
                    (GetWindowLongPtrW(window, REWARDS_SLOT) as *const RewardCards).as_ref()
                {
                    unregister_picker_scroll_hotkeys(window, cards);
                }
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
            let cards = GetWindowLongPtrW(window, REWARDS_SLOT) as *const RewardCards;
            if let Some(cards) = cards.as_ref() {
                rewards::paint(dc, area, layout, cards);
                EndPaint(window, &paint);
                return 0;
            }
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
            let font = CreateFontW(
                -layout.scale(14), 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 0, 0,
                rewards::FONT.as_ptr(),
            );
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
            let columns = GetWindowLongPtrW(window, COMPARISON_SLOT) as *const [Vec<u16>; 2];
            if let Some([left, right]) = columns.as_ref() {
                let center = area.right / 2;
                let gap = layout.scale(9);
                let divider = RECT {
                    left: center,
                    right: center + layout.scale(1),
                    ..body_area
                };
                SetDCBrushColor(dc, 0x006a_6151);
                FillRect(dc, &divider, brush);
                for (column, mut bounds) in [
                    (
                        left,
                        RECT {
                            right: center - gap,
                            ..body_area
                        },
                    ),
                    (
                        right,
                        RECT {
                            left: center + gap,
                            ..body_area
                        },
                    ),
                ] {
                    if bounds.left < bounds.right {
                        DrawTextW(
                            dc,
                            column.as_ptr(),
                            column.len() as i32,
                            &mut bounds,
                            DT_WORDBREAK | DT_NOPREFIX,
                        );
                    }
                }
            } else {
                DrawTextW(
                    dc,
                    body.as_ptr(),
                    body.len() as i32,
                    &mut body_area,
                    DT_WORDBREAK | DT_NOPREFIX,
                );
            }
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
    fn reward_cards_follow_centers_and_leave_space_between_slots() {
        let client = RECT { left: -1920, top: 100, right: 0, bottom: 1180 };
        let centers = [586, 830, 1074, 1318];
        let panels = reward_slot_positions(client, Layout::default(), &centers, 532).unwrap();
        assert_eq!(panels.len(), 4);
        for (panel, center) in panels.iter().zip(centers) {
            assert_eq!(panel.0 + panel.2 / 2, client.left + center);
            assert_eq!(panel.1, client.top + 532);
        }
        assert!(panels.windows(2).all(|pair| pair[0].0 + pair[0].2 < pair[1].0));

        let solo = reward_slot_positions(client, Layout::default(), &[960], 532).unwrap();
        assert_eq!(solo[0].0 + solo[0].2 / 2, -960);
        assert!(reward_slot_positions(client, Layout::default(), &[960], 1070).is_none());
    }

    #[test]
    fn attached_reward_windows_keep_missing_columns_and_release_every_handle() {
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
            let _owner = Overlay {
                window: owner,
                owner,
                rewards: None,
                comparison: None,
            };
            let foreground = GetForegroundWindow();
            let client = RECT { left: 40, top: 40, right: 680, bottom: 520 };
            let centers = [140, 260, 380, 500];
            let layout = Layout::default();
            let positions = reward_slot_positions(client, layout, &centers, 235).unwrap();
            let reward = |name: Option<&str>, platinum| RewardCard {
                name: name.map(str::to_owned),
                platinum,
                ducats: None,
                owned: None,
                part_progress: None,
                set_progress: None,
            };
            let cards = RewardCards::new(vec![
                reward(None, None),
                reward(Some("Steflos Prime - Crosse"), Some(10.0)),
                reward(None, None),
                reward(Some("Acceltra Prime (Schéma)"), Some(5.0)),
            ]).unwrap();
            let overlays = Overlay::show_attached_rewards(owner, layout, cards, &positions).unwrap();
            assert_eq!(overlays.len(), 2);
            assert_eq!(GetForegroundWindow(), foreground);
            for (overlay, (index, title)) in overlays.iter().zip([
                (1, "Steflos Prime - Crosse"),
                (3, "Acceltra Prime (Schéma)"),
            ]) {
                let mut bounds = std::mem::zeroed();
                assert_ne!(GetWindowRect(overlay.window, &mut bounds), 0);
                assert_eq!(
                    (bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top),
                    positions[index]
                );
                assert_eq!(
                    overlay.rewards.as_ref().and_then(|cards| cards.attached_name()),
                    Some(title)
                );
                assert!(overlay.is_visible());
                assert_eq!(SendMessageW(overlay.window, WM_NCHITTEST, 0, 0), HTTRANSPARENT as isize);
                assert_eq!(SendMessageW(overlay.window, WM_MOUSEACTIVATE, 0, 0), MA_NOACTIVATE as isize);
            }
            let handles: Vec<_> = overlays.iter().map(|overlay| overlay.window).collect();
            drop(overlays);
            assert!(handles.into_iter().all(|handle| IsWindow(handle) == 0));
        }
    }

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
            panel_bounds(anchor, Some(work), Layout::default(), PanelSize::Text(2)),
            (-472, 112, 360, 110)
        );
        let large = Layout::new(Corner::BottomLeft, 150).unwrap();
        assert_eq!(Layout::from_packed(large.packed()), large);
        assert_eq!(
            panel_bounds(anchor, Some(work), large, PanelSize::Text(4)),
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
            panel_bounds(anchor, Some(small), bottom_right, PanelSize::Text(6)),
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
            let mut overlay = Overlay::new(owner).expect("native preview window");
            let needed = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            assert_eq!(
                GetWindowLongPtrW(overlay.window, GWL_EXSTYLE) as u32 & needed,
                needed
            );
            assert!(!overlay.is_visible());
            overlay
                .set_layout(Layout::default().with_opacity(60).unwrap())
                .unwrap();
            let mut alpha = 0;
            assert_ne!(
                GetLayeredWindowAttributes(overlay.window, null_mut(), &mut alpha, null_mut()),
                0
            );
            assert_eq!(alpha, 153);
            let cards = RewardCards::new(vec![
                RewardCard {
                    name: Some("Récompense A".into()),
                    platinum: Some(5.0),
                    ducats: Some(15),
                    owned: Some(true),
                    part_progress: None,
                    set_progress: None,
                },
                RewardCard {
                    name: Some("Récompense B".into()),
                    platinum: None,
                    ducats: Some(25),
                    owned: None,
                    part_progress: None,
                    set_progress: None,
                },
            ])
            .unwrap();
            overlay.show_reward_preview(cards).unwrap();
            assert!(overlay.is_visible());
            assert_ne!(GetWindowLongPtrW(overlay.window, REWARDS_SLOT), 0);
            let mut bounds = std::mem::zeroed();
            assert_ne!(GetClientRect(overlay.window, &mut bounds), 0);
            assert_eq!(bounds.right, 394);
            assert_eq!(bounds.bottom, 180);
            overlay
                .show_comparison_preview("Riven", "Référence\nA+", "Comparé\nB-")
                .unwrap();
            let columns =
                GetWindowLongPtrW(overlay.window, COMPARISON_SLOT) as *const [Vec<u16>; 2];
            let [left, right] = columns.as_ref().unwrap();
            assert_eq!(String::from_utf16(left).unwrap(), "Référence\nA+");
            assert_eq!(String::from_utf16(right).unwrap(), "Comparé\nB-");
            assert_eq!(GetWindowLongPtrW(overlay.window, REWARDS_SLOT), 0);
            assert_ne!(GetClientRect(overlay.window, &mut bounds), 0);
            assert!(bounds.right > 394);
            SendMessageW(overlay.window, WM_PAINT, 0, 0);
            assert_eq!(
                SendMessageW(overlay.window, WM_NCHITTEST, 0, 0),
                HTTRANSPARENT as isize
            );
            assert_ne!(GetForegroundWindow(), overlay.window);
            overlay
                .show_preview("Aperçu", "Récompenses de relique")
                .unwrap();
            assert_eq!(GetWindowLongPtrW(overlay.window, REWARDS_SLOT), 0);
            assert_eq!(GetWindowLongPtrW(overlay.window, COMPARISON_SLOT), 0);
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
