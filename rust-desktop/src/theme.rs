//! Native Win32 colors and drawing for WFHelper Rust.

use windows_sys::Win32::{
    Foundation::{COLORREF, RECT},
    Graphics::Gdi::{
        CreateFontW, DrawFocusRect, DrawTextW, FillRect, GetStockObject, RestoreDC, SaveDC,
        SelectObject, SetBkColor, SetBkMode, SetDCBrushColor, SetTextColor, CLEARTYPE_QUALITY,
        DC_BRUSH, DEFAULT_CHARSET, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
        DT_VCENTER, HBRUSH, HDC, HFONT, TRANSPARENT,
    },
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED},
        WindowsAndMessaging::{GetWindowTextLengthW, GetWindowTextW, SendMessageW, WM_GETFONT},
    },
};

const fn rgb(red: u8, green: u8, blue: u8) -> COLORREF {
    red as COLORREF | ((green as COLORREF) << 8) | ((blue as COLORREF) << 16)
}

#[derive(Clone, Copy)]
pub enum Surface {
    Canvas,
    Sidebar,
    Field,
    Panel,
    Selection,
}

impl Surface {
    fn color(self) -> COLORREF {
        match self {
            Self::Canvas => rgb(24, 28, 33),
            Self::Sidebar => rgb(17, 21, 25),
            Self::Field => rgb(15, 20, 24),
            Self::Panel => rgb(33, 40, 47),
            Self::Selection => rgb(25, 57, 64),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Ink {
    Primary,
    Muted,
    Accent,
    Warning,
}

impl Ink {
    fn color(self) -> COLORREF {
        match self {
            Self::Primary => rgb(236, 243, 246),
            Self::Muted => rgb(168, 183, 193),
            Self::Accent => rgb(110, 231, 236),
            Self::Warning => rgb(255, 199, 126),
        }
    }
}

fn scale(logical: i32, dpi: u32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi.min(768) };
    (logical * dpi as i32 + 48) / 96
}

/// Paint using the stock DC brush so each paint needs no GDI allocation.
///
/// # Safety
///
/// The device context must remain valid during this call.
pub unsafe fn fill(dc: HDC, area: &RECT, surface: Surface) {
    fill_color(dc, area, surface.color());
}

unsafe fn fill_color(dc: HDC, area: &RECT, color: COLORREF) {
    let previous = SetDCBrushColor(dc, color);
    FillRect(dc, area, GetStockObject(DC_BRUSH) as HBRUSH);
    SetDCBrushColor(dc, previous);
}

/// Set text and background colors in a WM_CTLCOLOR handler and return its brush.
///
/// # Safety
///
/// Use the HDC supplied by the control's message. The returned brush is a
/// stock object owned by Windows.
pub unsafe fn control(dc: HDC, surface: Surface, ink: Ink) -> HBRUSH {
    let background = surface.color();
    SetTextColor(dc, ink.color());
    SetBkColor(dc, background);
    SetDCBrushColor(dc, background);
    GetStockObject(DC_BRUSH) as HBRUSH
}

#[derive(Clone, Copy)]
pub enum FontRole {
    Body,
    Heading,
    Caption,
}

/// The caller owns a non-null result and releases it after the controls close.
///
/// # Safety
///
/// Keep the returned font alive for any window using it.
pub unsafe fn font(dpi: u32, role: FontRole) -> HFONT {
    let (size, weight) = match role {
        FontRole::Body => (15, 400),
        FontRole::Heading => (27, 600),
        FontRole::Caption => (13, 600),
    };
    CreateFontW(
        -scale(size, dpi),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        windows_sys::w!("Segoe UI"),
    )
}

/// Draw an owner-drawn native button with its configured font and focus state.
///
/// # Safety
///
/// Use the DRAWITEMSTRUCT supplied by WM_DRAWITEM while it is valid.
pub unsafe fn navigation_button(item: &DRAWITEMSTRUCT, active: bool, dpi: u32) {
    let saved = SaveDC(item.hDC);
    if saved == 0 {
        return;
    }
    let bounds = item.rcItem;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    let (surface, ink) = if disabled {
        (Surface::Sidebar, Ink::Muted)
    } else if active {
        (Surface::Selection, Ink::Accent)
    } else if pressed {
        (Surface::Panel, Ink::Primary)
    } else {
        (Surface::Sidebar, Ink::Primary)
    };
    fill(item.hDC, &bounds, surface);
    if active && !disabled {
        let marker = RECT {
            right: (bounds.left + scale(3, dpi)).min(bounds.right),
            ..bounds
        };
        fill_color(item.hDC, &marker, Ink::Accent.color());
    }
    let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
    if font != 0 {
        SelectObject(item.hDC, font as _);
    }
    SetBkMode(item.hDC, TRANSPARENT as i32);
    SetTextColor(item.hDC, ink.color());
    let mut text = vec![0; GetWindowTextLengthW(item.hwndItem) as usize + 1];
    let len = GetWindowTextW(item.hwndItem, text.as_mut_ptr(), text.len() as i32);
    let mut label = RECT {
        left: bounds.left + scale(14, dpi),
        right: bounds.right - scale(7, dpi),
        ..bounds
    };
    if label.left < label.right {
        DrawTextW(
            item.hDC,
            text.as_ptr(),
            len,
            &mut label,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
    }
    if item.itemState & ODS_FOCUS != 0 {
        let inset = scale(4, dpi);
        let focus = RECT {
            left: bounds.left + inset,
            top: bounds.top + inset,
            right: bounds.right - inset,
            bottom: bounds.bottom - inset,
        };
        if focus.left < focus.right && focus.top < focus.bottom {
            DrawFocusRect(item.hDC, &focus);
        }
    }
    RestoreDC(item.hDC, saved);
}

pub unsafe fn relic_card(
    item: &DRAWITEMSTRUCT,
    active: bool,
    group: &wfhelper_rust::relics::Group,
    entry: Option<&wfhelper_rust::relics::Entry>,
) {
    let dc = item.hDC;
    let saved = SaveDC(dc);
    if saved == 0 {
        return;
    }
    let r = item.rcItem;
    fill(
        dc,
        &r,
        if active {
            Surface::Selection
        } else {
            Surface::Panel
        },
    );
    let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
    if font != 0 {
        SelectObject(dc, font as _);
    }
    SetBkMode(dc, TRANSPARENT as i32);
    let text = |value: &str, mut rect: RECT, ink: Ink, flags: u32| {
        let value: Vec<_> = value.encode_utf16().collect();
        SetTextColor(dc, ink.color());
        DrawTextW(
            dc,
            value.as_ptr(),
            value.len() as i32,
            &mut rect,
            flags | DT_NOPREFIX,
        );
    };
    let state = match entry.and_then(|entry| entry.vaulted) {
        Some(true) => "Archivée",
        Some(false) => "Non archivée",
        None => "Disponibilité inconnue",
    };
    text(
        &format!("{}  ·  {state}", group.name),
        RECT {
            left: r.left + 10,
            right: r.right - 10,
            top: r.top + 6,
            bottom: r.top + 24,
        },
        Ink::Primary,
        DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    if let Some(entry) = entry {
        let width = (r.right - r.left - 20) / 3;
        for (index, reward) in entry.rewards.iter().take(6).enumerate() {
            let x = r.left + 10 + (index % 3) as i32 * width;
            let y = r.top + 25 + (index / 3) as i32 * 17;
            if y + 15 > r.bottom - 20 {
                break;
            }
            text(
                &reward.name,
                RECT {
                    left: x,
                    right: x + width - 5,
                    top: y,
                    bottom: y + 16,
                },
                Ink::Muted,
                DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    }
    let width = (r.right - r.left - 20) / 4;
    for (index, quality) in ["Int.", "Exc.", "Imp.", "Écl."].into_iter().enumerate() {
        let x = r.left + 10 + index as i32 * width;
        let rect = RECT {
            left: x,
            right: x + width - 4,
            top: r.bottom - 21,
            bottom: r.bottom - 4,
        };
        fill(dc, &rect, Surface::Sidebar);
        text(
            &format!(" {quality} {}", group.counts[index]),
            rect,
            if group.counts[index] > 0 {
                Ink::Accent
            } else {
                Ink::Muted
            },
            DT_SINGLELINE | DT_VCENTER,
        );
    }
    if item.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(
            dc,
            &RECT {
                left: r.left + 2,
                right: r.right - 2,
                top: r.top + 2,
                bottom: r.bottom - 2,
            },
        );
    }
    RestoreDC(dc, saved);
}

pub unsafe fn item_card(item: &DRAWITEMSTRUCT, active: bool, illustrated: bool) {
    let dc = item.hDC;
    let saved = SaveDC(dc);
    if saved == 0 {
        return;
    }
    let r = item.rcItem;
    fill(
        dc,
        &r,
        if active {
            Surface::Selection
        } else {
            Surface::Panel
        },
    );
    if active {
        fill_color(
            dc,
            &RECT {
                bottom: r.top + 2,
                ..r
            },
            Ink::Accent.color(),
        );
    }
    let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0);
    if font != 0 {
        SelectObject(dc, font as _);
    }
    SetBkMode(dc, TRANSPARENT as i32);
    let mut buffer = vec![0; GetWindowTextLengthW(item.hwndItem) as usize + 1];
    let len = GetWindowTextW(item.hwndItem, buffer.as_mut_ptr(), buffer.len() as i32);
    let text = &buffer[..len.max(0) as usize];
    for (index, line) in text.splitn(2, |&unit| unit == 10).enumerate() {
        let line_top = r.top + ((r.bottom - r.top) / 2 - 22).max(0) + index as i32 * 23;
        let mut area = RECT {
            left: r.left + if illustrated { 67 } else { 12 },
            right: r.right - 12,
            top: line_top,
            bottom: (line_top + 22).min(r.bottom),
        };
        SetTextColor(
            dc,
            if index == 0 { Ink::Primary } else { Ink::Muted }.color(),
        );
        DrawTextW(
            dc,
            line.as_ptr(),
            line.len() as i32,
            &mut area,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
    }
    if item.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(
            dc,
            &RECT {
                left: r.left + 4,
                top: r.top + 4,
                right: r.right - 4,
                bottom: r.bottom - 4,
            },
        );
    }
    RestoreDC(dc, saved);
}
