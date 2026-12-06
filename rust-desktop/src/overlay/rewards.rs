use super::Layout;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{
        CreateFontW, DeleteObject, DrawTextW, FillRect, GetStockObject, RoundRect, SelectObject,
        SetBkMode, SetDCBrushColor, SetTextColor, DC_BRUSH, DT_EDITCONTROL, DT_END_ELLIPSIS,
        DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_WORDBREAK, HDC, NULL_PEN, TRANSPARENT,
    },
};

const FONT: &[u16] = &[83, 101, 103, 111, 101, 32, 85, 73, 0]; // Segoe UI
const PANEL: u32 = rgb(0x111827);
const BORDER: u32 = rgb(0x544733);
const CARD: u32 = rgb(0x1b2230);
const BEST_CARD: u32 = rgb(0x29272b);
const EMPTY_CARD: u32 = rgb(0x141b29);
const EMPTY_BORDER: u32 = rgb(0x2a3241);
const CHIP: u32 = rgb(0x282f3e);
const GOLD: u32 = rgb(0xd4a843);
const BRIGHT_GOLD: u32 = rgb(0xf0c95c);
const TEXT: u32 = rgb(0xe8e4dc);
const MUTED: u32 = rgb(0xa6adbb);

const PADDING: i32 = 8;
const GAP: i32 = 6;
const HEADER: i32 = 32;
const CARD_WIDTH: i32 = 186;
const MIN_CARD_WIDTH: i32 = 160;
const CARD_HEIGHT: i32 = 110;

const fn rgb(hex: u32) -> u32 {
    ((hex & 0xff) << 16) | (hex & 0xff00) | (hex >> 16)
}

pub struct RewardCard {
    pub name: Option<String>,
    pub platinum: Option<f64>,
    pub ducats: Option<u64>,
    pub owned: Option<bool>,
}

pub struct RewardCards {
    cards: Vec<RewardCard>,
    best: Option<usize>,
}

impl RewardCards {
    pub fn new(mut cards: Vec<RewardCard>) -> Option<Self> {
        if !(1..=4).contains(&cards.len()) || cards.iter().all(|card| card.name.is_none()) {
            return None;
        }
        let mut best = None;
        let mut highest = 0.0;
        for (index, card) in cards.iter_mut().enumerate() {
            card.platinum = card
                .platinum
                .filter(|value| card.name.is_some() && value.is_finite() && *value > 0.0);
            if let Some(value) = card.platinum {
                if value > highest {
                    best = Some(index);
                    highest = value;
                }
            }
        }
        Some(Self { cards, best })
    }

    pub(super) fn len(&self) -> usize {
        self.cards.len()
    }
}

fn columns(layout: Layout, count: usize, width: i32) -> usize {
    let gap = layout.scale(GAP);
    let available = width.saturating_sub(2 * layout.scale(PADDING)).max(0);
    let capacity = ((available + gap) / (layout.scale(MIN_CARD_WIDTH) + gap)) as usize;
    match (count, capacity) {
        (4, 3) => 2,
        _ => capacity.clamp(1, count),
    }
}

pub(super) fn panel_size(layout: Layout, count: usize, max_width: i32) -> (i32, i32) {
    let gap = layout.scale(GAP);
    let cols = columns(layout, count, max_width) as i32;
    let width = (2 * layout.scale(PADDING) + cols * layout.scale(CARD_WIDTH) + (cols - 1) * gap)
        .min(max_width);
    let rows = count.div_ceil(cols as usize) as i32;
    let height = layout.scale(HEADER)
        + rows * layout.scale(CARD_HEIGHT)
        + (rows - 1) * gap
        + layout.scale(PADDING);
    (width, height)
}

unsafe fn label(
    dc: HDC,
    text: &str,
    mut area: RECT,
    size: i32,
    weight: i32,
    color: u32,
    align: u32,
) {
    let text: Vec<u16> = text.encode_utf16().collect();
    let font = CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        0,
        0,
        FONT.as_ptr(),
    );
    let old_font = (!font.is_null()).then(|| SelectObject(dc, font));
    SetTextColor(dc, color);
    DrawTextW(
        dc,
        text.as_ptr(),
        text.len() as i32,
        &mut area,
        DT_NOPREFIX | align,
    );
    if let Some(old_font) = old_font {
        SelectObject(dc, old_font);
        DeleteObject(font);
    }
}

unsafe fn rounded(dc: HDC, area: RECT, radius: i32, color: u32) {
    SetDCBrushColor(dc, color);
    RoundRect(
        dc,
        area.left,
        area.top,
        area.right,
        area.bottom,
        radius,
        radius,
    );
}

pub(super) unsafe fn paint(dc: HDC, area: RECT, layout: Layout, rewards: &RewardCards) {
    let px = |value| layout.scale(value);
    let width = area.right - area.left;
    let padding = px(PADDING);
    let gap = px(GAP);
    let cols = columns(layout, rewards.len(), width) as i32;
    let available = (width - 2 * padding - (cols - 1) * gap).max(0);
    let single = DT_SINGLELINE | DT_END_ELLIPSIS;

    let brush = GetStockObject(DC_BRUSH);
    SetDCBrushColor(dc, PANEL);
    FillRect(dc, &area, brush);
    let old_brush = SelectObject(dc, brush);
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    SetBkMode(dc, TRANSPARENT as i32);
    label(
        dc,
        "Récompenses de fissure",
        RECT {
            left: padding,
            top: px(7),
            right: width - padding,
            bottom: px(27),
        },
        px(14),
        600,
        TEXT,
        single,
    );

    for (index, card) in rewards.cards.iter().enumerate() {
        let col = index as i32 % cols;
        let row = index as i32 / cols;
        let left = padding + col * gap + available * col / cols;
        let right = padding + col * gap + available * (col + 1) / cols;
        let top = px(HEADER) + row * (px(CARD_HEIGHT) + gap);
        let bottom = top + px(CARD_HEIGHT);
        let best = rewards.best == Some(index);
        let (border, surface) = if best {
            (GOLD, BEST_CARD)
        } else if card.name.is_some() {
            (BORDER, CARD)
        } else {
            (EMPTY_BORDER, EMPTY_CARD)
        };
        let outline = px(1);
        rounded(
            dc,
            RECT {
                left,
                top,
                right,
                bottom,
            },
            px(14),
            border,
        );
        rounded(
            dc,
            RECT {
                left: left + outline,
                top: top + outline,
                right: right - outline,
                bottom: bottom - outline,
            },
            px(13),
            surface,
        );

        let line = |start, end| RECT {
            left: left + px(8),
            top: top + px(start),
            right: right - px(8),
            bottom: top + px(end),
        };
        label(
            dc,
            &format!("CARTE {}", index + 1),
            line(6, 20),
            px(10),
            700,
            MUTED,
            single,
        );
        if best {
            label(
                dc,
                "MEILLEUR PRIX",
                line(6, 20),
                px(10),
                700,
                GOLD,
                single | DT_RIGHT,
            );
        }
        label(
            dc,
            card.name.as_deref().unwrap_or("Non identifiée"),
            line(22, 65),
            px(14),
            600,
            if card.name.is_some() { TEXT } else { MUTED },
            DT_WORDBREAK | DT_EDITCONTROL,
        );

        if card.name.is_some() {
            let value = match card.platinum {
                Some(price) => format!(
                    "≈ {} p",
                    format!("{price:.1}")
                        .trim_end_matches(".0")
                        .replace('.', ",")
                ),
                None => "Prix inconnu".into(),
            };
            let mut value_area = line(66, 84);
            if let Some(ducats) = card.ducats {
                let separator = value_area.left + (value_area.right - value_area.left) / 2;
                let ducat_area = RECT {
                    left: separator,
                    ..value_area
                };
                label(
                    dc,
                    &format!("{ducats} ducats"),
                    ducat_area,
                    px(12),
                    600,
                    GOLD,
                    single | DT_RIGHT,
                );
                value_area.right = separator;
            }
            let color = if card.platinum.is_some() {
                BRIGHT_GOLD
            } else {
                MUTED
            };
            label(dc, &value, value_area, px(12), 600, color, single);

            let (stock, chip_width) = match card.owned {
                Some(true) => ("En stock", 64),
                Some(false) => ("Hors stock", 76),
                None => ("Stock inconnu", 96),
            };
            let mut chip = line(86, 103);
            chip.right = (chip.left + px(chip_width)).min(chip.right);
            rounded(dc, chip, px(6), CHIP);
            chip.left += px(5);
            chip.top += px(2);
            label(dc, stock, chip, px(10), 600, MUTED, single);
        }
    }

    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_price_ignores_unknown_and_invalid_prices_and_keeps_screen_order_on_ties() {
        let card = |name: Option<&str>, platinum| RewardCard {
            name: name.map(str::to_owned),
            platinum,
            ducats: Some(100),
            owned: None,
        };
        let rewards = RewardCards::new(vec![
            card(None, Some(99.0)),
            card(Some("Forma"), Some(f64::NAN)),
            card(Some("Part A"), Some(12.5)),
            card(Some("Part B"), Some(12.5)),
        ])
        .unwrap();
        assert_eq!(rewards.best, Some(2));
        assert_eq!(rewards.len(), 4);
        assert!(rewards.cards[..2]
            .iter()
            .all(|card| card.platinum.is_none()));
        assert!(RewardCards::new(vec![card(None, None)]).is_none());
        assert_eq!(
            RewardCards::new(vec![card(Some("Forma"), None)])
                .unwrap()
                .best,
            None
        );
    }

    #[test]
    fn large_scale_wraps_four_cards_when_the_monitor_is_narrow() {
        let normal = Layout::default();
        assert_eq!(panel_size(normal, 1, 1920), (202, 150));
        assert_eq!(panel_size(normal, 4, 1920), (778, 150));
        let large = Layout::new(super::super::Corner::TopRight, 150).unwrap();
        assert_eq!(columns(large, 4, 800), 2);
        assert_eq!(panel_size(large, 4, 800), (591, 399));
    }

    #[test]
    fn paints_best_price_and_empty_slots_in_their_original_positions() {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, GetPixel, BITMAPINFO, BI_RGB,
            DIB_RGB_COLORS,
        };
        let rewards = RewardCards::new(
            [Some(("Part A", 5.0)), None, Some(("Part B", 10.0))]
                .into_iter()
                .map(|entry| RewardCard {
                    name: entry.map(|(name, _)| name.into()),
                    platinum: entry.map(|(_, price)| price),
                    ducats: None,
                    owned: None,
                })
                .collect(),
        )
        .unwrap();
        let layout = Layout::default();
        let (width, height) = panel_size(layout, rewards.len(), 1920);
        // The memory DC exercises the actual Windows paint path without opening a window.
        let colors = unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            assert!(!dc.is_null());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() {
                DeleteDC(dc);
                panic!("could not allocate the offscreen reward panel");
            }
            let old = SelectObject(dc, bitmap);
            paint(
                dc,
                RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                },
                layout,
                &rewards,
            );
            let colors = [
                GetPixel(dc, 0, 0),
                GetPixel(dc, 100, 97),
                GetPixel(dc, 293, 97),
                GetPixel(dc, 485, 97),
            ];
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            colors
        };
        assert_eq!(colors, [PANEL, CARD, EMPTY_CARD, BEST_CARD]);
    }
}
