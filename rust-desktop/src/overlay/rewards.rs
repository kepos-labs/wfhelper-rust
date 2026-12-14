use super::Layout;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{
        CreateFontW, DeleteObject, DrawTextW, FillRect, GetStockObject, RoundRect, SelectObject,
        SetBkMode, SetDCBrushColor, SetTextColor, DC_BRUSH, DT_EDITCONTROL, DT_END_ELLIPSIS,
        DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_WORDBREAK, HDC, NULL_PEN, TRANSPARENT,
    },
};

pub(super) const FONT: &[u16] = &[83, 101, 103, 111, 101, 32, 85, 73, 0]; // Segoe UI
const PANEL: u32 = rgb(0x111827);
const BORDER: u32 = rgb(0x544733);
const CARD: u32 = rgb(0x1b2230);
const BEST_CARD: u32 = rgb(0x29272b);
const EMPTY_CARD: u32 = rgb(0x141b29);
const EMPTY_BORDER: u32 = rgb(0x2a3241);
const SUMMARY: u32 = rgb(0x202c41);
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
const FOOTER: i32 = 24;

const fn rgb(hex: u32) -> u32 {
    ((hex & 0xff) << 16) | (hex & 0xff00) | (hex >> 16)
}

#[derive(Clone, PartialEq)]
pub struct RewardCard {
    pub name: Option<String>,
    pub platinum: Option<f64>,
    pub ducats: Option<u64>,
    pub owned: Option<bool>,
    pub part_progress: Option<[u64; 2]>,
    pub set_progress: Option<[u64; 2]>,
}

impl RewardCard {
    fn stock_summary(&self) -> String {
        match (self.part_progress, self.set_progress) {
            (Some([owned, required]), Some([filled, total]))
                if required > 0 && total > 0 && filled <= total =>
            {
                format!("Pièce {owned}/{required} · Ensemble {filled}/{total}")
            }
            _ => match self.owned {
                Some(true) => "En stock".into(),
                Some(false) => "Hors stock".into(),
                None => "Stock inconnu".into(),
            },
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct RelicCard {
    pub name: String,
    pub refinement: &'static str,
    pub count: u64,
    pub vaulted: Option<bool>,
    pub platinum: Option<f64>,
    pub ducats: Option<f64>,
}

#[derive(Clone, PartialEq)]
pub struct RewardCards {
    cards: Vec<RewardCard>,
    best: Option<usize>,
    picker: Option<(String, Vec<RelicCard>)>,
    attached: bool,
}

impl RewardCards {
    #[cfg(test)]
    pub(super) fn attached_name(&self) -> Option<&str> {
        self.attached
            .then(|| self.cards.first()?.name.as_deref())
            .flatten()
    }

    pub fn new(mut cards: Vec<RewardCard>) -> Option<Self> {
        if !(1..=4).contains(&cards.len()) || cards.iter().all(|card| card.name.is_none()) {
            return None;
        }
        let mut best = None;
        let mut highest = -1.0;
        for (index, card) in cards.iter_mut().enumerate() {
            card.platinum = card
                .platinum
                .filter(|value| card.name.is_some() && value.is_finite() && *value >= 0.0);
            if let Some(value) = card.platinum {
                if value > highest {
                    best = Some(index);
                    highest = value;
                }
            }
        }
        Some(Self {
            cards,
            best,
            picker: None,
            attached: false,
        })
    }

    fn vote_summary(&self) -> (String, bool) {
        self.best
            .and_then(|index| {
                let card = &self.cards[index];
                Some((
                    format!(
                        "{} · {} p",
                        card.name.as_deref()?,
                        platinum_amount(card.platinum?)
                    ),
                    true,
                ))
            })
            .unwrap_or_else(|| ("Aucun prix disponible".into(), false))
    }

    pub fn relic_picker(subtitle: String, cards: Vec<RelicCard>) -> Self {
        Self {
            cards: Vec::new(),
            best: None,
            picker: Some((subtitle, cards)),
            attached: false,
        }
    }

    pub(super) fn into_attached_cards(self) -> impl Iterator<Item = (usize, Self)> {
        self.cards
            .into_iter()
            .enumerate()
            .filter_map(move |(index, card)| {
                card.name.as_ref()?;
                Some((index, Self {
                    cards: vec![card],
                    best: (self.best == Some(index)).then_some(0),
                    picker: None,
                    attached: true,
                }))
            })
    }

    pub(super) fn len(&self) -> usize {
        self.picker
            .as_ref()
            .map_or(self.cards.len(), |(_, cards)| cards.len())
    }

    pub(super) fn is_picker(&self) -> bool {
        self.picker.is_some()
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

fn picker_columns(layout: Layout, count: usize, width: i32) -> usize {
    if count > 1 && width >= layout.scale(390) {
        2
    } else {
        1
    }
}

pub(super) fn panel_size(layout: Layout, count: usize, max_width: i32, picker: bool) -> (i32, i32) {
    let gap = layout.scale(GAP);
    if picker {
        let cols = picker_columns(layout, count, max_width);
        let rows = count.div_ceil(cols).max(1) as i32;
        return (
            layout.scale(28 + 232 * cols as i32).min(max_width),
            layout.scale(44 + rows * 59 + PADDING),
        );
    }
    let cols = columns(layout, count, max_width) as i32;
    let width = (2 * layout.scale(PADDING) + cols * layout.scale(CARD_WIDTH) + (cols - 1) * gap)
        .min(max_width);
    let rows = count.div_ceil(cols as usize) as i32;
    let height = layout.scale(HEADER)
        + rows * layout.scale(CARD_HEIGHT)
        + (rows - 1) * gap
        + layout.scale(PADDING + GAP + FOOTER);
    (width, height)
}

pub(super) fn attached_size(layout: Layout) -> (i32, i32) {
    (layout.scale(CARD_WIDTH), layout.scale(CARD_HEIGHT))
}

fn platinum_amount(price: f64) -> String {
    format!("{price:.1}")
        .trim_end_matches(".0")
        .replace('.', ",")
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
    if let Some((subtitle, cards)) = &rewards.picker {
        paint_picker(dc, area, layout, subtitle, cards);
        return;
    }
    let px = |value| layout.scale(value);
    let width = area.right - area.left;
    let padding = if rewards.attached { 0 } else { px(PADDING) };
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
    if !rewards.attached {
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
    }

    for (index, card) in rewards.cards.iter().enumerate() {
        let col = index as i32 % cols;
        let row = index as i32 / cols;
        let left = padding + col * gap + available * col / cols;
        let right = padding + col * gap + available * (col + 1) / cols;
        let top = if rewards.attached { 0 } else { px(HEADER) } + row * (px(CARD_HEIGHT) + gap);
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
        if !rewards.attached {
            label(
                dc,
                &format!("CARTE {}", index + 1),
                line(6, 20),
                px(12),
                700,
                MUTED,
                single,
            );
        }
        if best {
            label(
                dc,
                "MEILLEUR PRIX",
                line(6, 20),
                px(12),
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
                Some(price) => format!("≈ {} p", platinum_amount(price)),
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

            let mut chip = line(86, 103);
            rounded(dc, chip, px(6), CHIP);
            chip.left += px(5);
            chip.top += px(1);
            label(dc, &card.stock_summary(), chip, px(12), 600, MUTED, single);
        }
    }

    if !rewards.attached {
        let footer = RECT {
            left: padding,
            top: area.bottom - px(PADDING + FOOTER),
            right: width - padding,
            bottom: area.bottom - padding,
        };
        rounded(dc, footer, px(8), SUMMARY);
        let (summary, priced) = rewards.vote_summary();
        let line = RECT {
            left: footer.left + px(8),
            top: footer.top + px(4),
            right: footer.right - px(8),
            bottom: footer.bottom,
        };
        let summary = if priced {
            format!("Meilleur choix · {summary}")
        } else {
            summary
        };
        label(
            dc,
            &summary,
            line,
            px(12),
            600,
            if priced { BRIGHT_GOLD } else { MUTED },
            single,
        );
    }

    SelectObject(dc, old_pen);
    SelectObject(dc, old_brush);
}

unsafe fn paint_picker(dc: HDC, area: RECT, layout: Layout, subtitle: &str, cards: &[RelicCard]) {
    let px = |value| layout.scale(value);
    let width = area.right - area.left;
    let cols = picker_columns(layout, cards.len(), width) as i32;
    let pad = px(PADDING);
    let gap = px(GAP);
    let available = (width - 2 * pad - (cols - 1) * gap).max(0);
    let single = DT_SINGLELINE | DT_END_ELLIPSIS;
    let brush = GetStockObject(DC_BRUSH);
    SetDCBrushColor(dc, PANEL);
    FillRect(dc, &area, brush);
    let old_brush = SelectObject(dc, brush);
    let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
    SetBkMode(dc, TRANSPARENT as i32);
    let header = |top, bottom| RECT {
        left: pad,
        top: px(top),
        right: width - pad,
        bottom: px(bottom),
    };
    label(
        dc,
        "Choix de la relique",
        header(5, 23),
        px(14),
        700,
        TEXT,
        single,
    );
    label(dc, subtitle, header(24, 42), px(12), 400, MUTED, single);
    if cards.is_empty() {
        label(
            dc,
            "Aucune relique correspondante en stock.",
            header(52, 74),
            px(13),
            500,
            TEXT,
            single,
        );
    }
    let highest = cards
        .iter()
        .filter_map(|card| card.platinum)
        .filter(|value| value.is_finite() && *value >= 0.0)
        .max_by(f64::total_cmp);
    for (index, card) in cards.iter().enumerate() {
        let col = index as i32 % cols;
        let row = index as i32 / cols;
        let left = pad + col * gap + available * col / cols;
        let right = pad + col * gap + available * (col + 1) / cols;
        let top = px(44) + row * px(59);
        let box_at = |inset, y, bottom| RECT {
            left: left + px(inset),
            top: top + px(y),
            right: right - px(inset),
            bottom: top + px(bottom),
        };
        let best = highest.is_some() && card.platinum == highest;
        rounded(
            dc,
            box_at(0, 0, 54),
            px(12),
            if best { GOLD } else { EMPTY_BORDER },
        );
        rounded(
            dc,
            box_at(1, 1, 53),
            px(12),
            if best { BEST_CARD } else { CARD },
        );
        let name = format!("{} × {} · {}", card.count, card.name, card.refinement);
        label(dc, &name, box_at(8, 6, 24), px(13), 700, TEXT, single);
        let amount = |value: Option<f64>, unit| {
            value.map_or_else(
                || format!("— {unit}"),
                |value| format!("{value:.1} {unit}").replace('.', ","),
            )
        };
        let vault = match card.vaulted {
            Some(true) => " · En voûte",
            Some(false) => " · Disponible",
            None => "",
        };
        let estimated = format!(
            "{} / {}{vault}",
            amount(card.platinum, "p"),
            amount(card.ducats, "d")
        );
        label(
            dc,
            &estimated,
            box_at(8, 29, 48),
            px(12),
            500,
            if best { BRIGHT_GOLD } else { MUTED },
            single,
        );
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
            part_progress: None,
            set_progress: None,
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
        let attached = rewards.into_attached_cards().collect::<Vec<_>>();
        assert_eq!(attached.iter().map(|(index, _)| *index).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(attached[1].1.best, Some(0));
        assert_eq!(attached[2].1.best, None);
        assert!(RewardCards::new(vec![card(None, None)]).is_none());
        assert_eq!(
            RewardCards::new(vec![card(Some("Forma"), None)])
                .unwrap()
                .best,
            None
        );
    }

    #[test]
    fn vote_summary_uses_first_equal_price_and_does_not_replace_an_unknown_quote_with_zero() {
        let card = |name: &str, platinum| RewardCard {
            name: Some(name.into()),
            platinum,
            ducats: Some(100),
            owned: Some(false),
            part_progress: None,
            set_progress: None,
        };
        let rewards = RewardCards::new(vec![
            card("Unknown", None),
            card("Free", Some(0.0)),
            card("Part A", Some(12.5)),
            card("Part B", Some(12.5)),
        ])
        .unwrap();
        assert_eq!(rewards.vote_summary(), ("Part A · 12,5 p".into(), true));
        assert_eq!(
            RewardCards::new(vec![card("Unknown", None), card("Free", Some(0.0))])
                .unwrap()
                .vote_summary(),
            ("Free · 0 p".into(), true)
        );
        assert_eq!(
            RewardCards::new(vec![card("Unknown", None)])
                .unwrap()
                .vote_summary(),
            ("Aucun prix disponible".into(), false)
        );
        assert_eq!(
            offscreen_colors(&rewards, &[(762, 160), (410, 32), (601, 32)]),
            [SUMMARY, GOLD, BORDER]
        );
    }

    #[test]
    fn paint_keeps_prime_set_progress_in_the_original_vote_card() {
        let card = RewardCard {
            name: Some("Canon Braton Prime".into()),
            platinum: Some(5.0),
            ducats: Some(15),
            owned: Some(true),
            part_progress: Some([2, 1]),
            set_progress: Some([2, 4]),
        };
        let plain = RewardCard {
            part_progress: None,
            set_progress: None,
            ..card.clone()
        };
        assert_eq!(card.stock_summary(), "Pièce 2/1 · Ensemble 2/4");
        assert_eq!(plain.stock_summary(), "En stock");
        let points = (119..134)
            .flat_map(|y| (65..160).map(move |x| (x, y)))
            .collect::<Vec<_>>();
        let rendered = |card| offscreen_colors(&RewardCards::new(vec![card]).unwrap(), &points);
        assert!(
            rendered(card) != rendered(plain),
            "set text extends beyond the plain stock label"
        );
    }

    #[test]
    fn large_scale_wraps_four_cards_when_the_monitor_is_narrow() {
        let normal = Layout::default();
        assert_eq!(panel_size(normal, 1, 1920, false), (202, 180));
        assert_eq!(panel_size(normal, 4, 1920, false), (778, 180));
        let large = Layout::new(super::super::Corner::TopRight, 150).unwrap();
        assert_eq!(columns(large, 4, 800), 2);
        assert_eq!(panel_size(large, 4, 800, false), (591, 444));
        assert_eq!(panel_size(normal, 6, 1920, true), (492, 229));
        assert_eq!(panel_size(normal, 6, 380, true), (260, 406));
    }

    #[test]
    fn paints_best_price_and_empty_slots_in_their_original_positions() {
        let rewards = RewardCards::new(
            [Some(("Part A", 5.0)), None, Some(("Part B", 10.0))]
                .into_iter()
                .map(|entry| RewardCard {
                    name: entry.map(|(name, _)| name.into()),
                    platinum: entry.map(|(_, price)| price),
                    ducats: None,
                    owned: None,
                    part_progress: None,
                    set_progress: None,
                })
                .collect(),
        )
        .unwrap();
        assert_eq!(
            offscreen_colors(&rewards, &[(0, 0), (100, 97), (293, 97), (485, 97)]),
            [PANEL, CARD, EMPTY_CARD, BEST_CARD],
        );
    }

    #[test]
    fn paints_picker_cards_in_sort_order_and_marks_all_highest_platinum_values() {
        let rows = [
            ("Lith A1", Some(1.0)),
            ("Lith A2", Some(5.0)),
            ("Lith A3", Some(5.0)),
        ]
        .into_iter()
        .map(|(name, platinum)| RelicCard {
            name: name.into(),
            refinement: "Éclatante",
            count: 2,
            vaulted: Some(true),
            platinum,
            ducats: Some(42.0),
        })
        .collect();
        let picker = RewardCards::relic_picker("Lith · tri par quantité".into(), rows);
        assert_eq!(
            offscreen_colors(&picker, &[(0, 0), (230, 68), (476, 68), (230, 127)]),
            [PANEL, CARD, BEST_CARD, BEST_CARD],
        );
    }

    fn offscreen_colors(cards: &RewardCards, points: &[(i32, i32)]) -> Vec<u32> {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, GetPixel, BITMAPINFO, BI_RGB,
            DIB_RGB_COLORS,
        };
        let layout = Layout::default();
        let (width, height) = panel_size(layout, cards.len(), 1920, cards.is_picker());
        // The memory DC exercises the actual Windows paint path without opening a window.
        unsafe {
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
                cards,
            );
            let colors = points.iter().map(|&(x, y)| GetPixel(dc, x, y)).collect();
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            colors
        }
    }
}
