use super::Layout;
use std::cell::Cell;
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
const PICKER_HEADER: i32 = 52;
const PICKER_FOOTER: i32 = 28;
const PICKER_CARD_HEIGHT: i32 = 64;
const PICKER_CARD_STEP: i32 = 70;
const PICKER_CARD_WIDTH: i32 = 232;
const PICKER_MAX_HEIGHT: i32 = 620;
pub const MAX_PICKER_CARDS: usize = 400;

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PickerScrollKeys {
    ControlAlt,
    ControlShift,
}

#[derive(Clone, PartialEq)]
pub struct RewardCards {
    cards: Vec<RewardCard>,
    best: Option<usize>,
    picker: Option<(String, Vec<RelicCard>)>,
    picker_row: Cell<usize>,
    picker_scroll_keys: Cell<Option<PickerScrollKeys>>,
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
            picker_row: Cell::new(0),
            picker_scroll_keys: Cell::new(None),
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
            picker_row: Cell::new(0),
            picker_scroll_keys: Cell::new(None),
            attached: false,
        }
    }

    pub(super) fn set_picker_scroll_keys(&self, keys: Option<PickerScrollKeys>) {
        self.picker_scroll_keys.set(keys);
    }

    pub(super) fn picker_scroll_keys(&self) -> Option<PickerScrollKeys> {
        self.picker_scroll_keys.get()
    }

    pub(super) fn picker_row(&self) -> usize {
        self.picker_row.get()
    }

    pub(super) fn set_picker_row(&self, row: usize) {
        self.picker_row.set(row);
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
                    picker_row: Cell::new(0),
                    picker_scroll_keys: Cell::new(None),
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
    if count > 1 && width >= layout.scale(PADDING * 2 + PICKER_CARD_WIDTH * 2 + GAP) {
        2
    } else {
        1
    }
}

pub(super) fn panel_size(
    layout: Layout,
    count: usize,
    max_width: i32,
    max_height: i32,
    picker: bool,
) -> (i32, i32) {
    let gap = layout.scale(GAP);
    if picker {
        let cols = picker_columns(layout, count, max_width);
        let rows = count.div_ceil(cols).max(1);
        let chrome = layout.scale(PADDING * 2 + PICKER_HEADER + PICKER_FOOTER);
        let row_step = layout.scale(PICKER_CARD_STEP);
        let height_cap = max_height.min(layout.scale(PICKER_MAX_HEIGHT));
        let rows_visible =
            ((height_cap.saturating_sub(chrome) + gap) / row_step.max(1)).max(1) as usize;
        let visible = rows.min(rows_visible);
        let height = (chrome + visible as i32 * row_step - gap).min(max_height.max(1));
        return (
            layout
                .scale(PADDING * 2 + PICKER_CARD_WIDTH * cols as i32 + GAP * (cols as i32 - 1))
                .min(max_width),
            height,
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

fn picker_visible_rows(layout: Layout, height: i32) -> usize {
    let gap = layout.scale(GAP);
    let chrome = layout.scale(PADDING * 2 + PICKER_HEADER + PICKER_FOOTER);
    let row_step = layout.scale(PICKER_CARD_STEP).max(1);
    ((height.saturating_sub(chrome) + gap) / row_step).max(1) as usize
}

pub(super) fn scroll_picker(
    cards: &RewardCards,
    layout: Layout,
    width: i32,
    height: i32,
    direction: i32,
) -> bool {
    let Some((_, relics)) = cards.picker.as_ref() else {
        return false;
    };
    let cols = picker_columns(layout, relics.len(), width).max(1);
    let total_rows = relics.len().div_ceil(cols).max(1);
    let max_row = total_rows.saturating_sub(picker_visible_rows(layout, height));
    let current = cards.picker_row().min(max_row);
    let next = if direction < 0 {
        current.saturating_sub(1)
    } else {
        current.saturating_add(1).min(max_row)
    };
    if next == current {
        return false;
    }
    cards.set_picker_row(next);
    true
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
        paint_picker(dc, area, layout, rewards, subtitle, cards);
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

unsafe fn paint_picker(
    dc: HDC,
    area: RECT,
    layout: Layout,
    rewards: &RewardCards,
    subtitle: &str,
    cards: &[RelicCard],
) {
    let px = |value| layout.scale(value);
    let width = area.right - area.left;
    let cols = picker_columns(layout, cards.len(), width) as i32;
    let pad = px(PADDING);
    let gap = px(GAP);
    let available = (width - 2 * pad - (cols - 1) * gap).max(0);
    let single = DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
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
    let accent = RECT {
        right: width,
        bottom: px(2),
        ..area
    };
    SetDCBrushColor(dc, GOLD);
    FillRect(dc, &accent, brush);
    label(
        dc,
        "RELIQUES CONSEILLÉES",
        header(7, 24),
        px(13),
        700,
        TEXT,
        single,
    );
    label(dc, subtitle, header(27, 45), px(12), 400, MUTED, single);
    if cards.is_empty() {
        label(
            dc,
            "Aucune relique correspondante en stock.",
            header(PICKER_HEADER, PICKER_HEADER + 22),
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
    let visible_rows = picker_visible_rows(layout, area.bottom - area.top);
    let total_rows = cards.len().div_ceil(cols as usize).max(1);
    let first = rewards
        .picker_row()
        .min(total_rows.saturating_sub(visible_rows))
        * cols as usize;
    let last = (first + visible_rows * cols as usize).min(cards.len());
    for (index, card) in cards.iter().enumerate().take(last).skip(first) {
        let local = index - first;
        let col = local as i32 % cols;
        let row = local as i32 / cols;
        let left = pad + col * gap + available * col / cols;
        let right = pad + col * gap + available * (col + 1) / cols;
        let top = px(PICKER_HEADER) + row * px(PICKER_CARD_STEP);
        let box_at = |inset, y, bottom| RECT {
            left: left + px(inset),
            top: top + px(y),
            right: right - px(inset),
            bottom: top + px(bottom),
        };
        let best = highest.is_some() && card.platinum == highest;
        rounded(
            dc,
            box_at(0, 0, PICKER_CARD_HEIGHT),
            px(10),
            if best { GOLD } else { BORDER },
        );
        rounded(
            dc,
            box_at(1, 1, PICKER_CARD_HEIGHT - 1),
            px(9),
            if best { BEST_CARD } else { CARD },
        );
        let mut name_area = box_at(9, 7, 25);
        name_area.right -= px(48);
        label(dc, &card.name, name_area, px(14), 700, TEXT, single);
        let count = format!("×{}", card.count);
        label(
            dc,
            &count,
            box_at(0, 7, 25),
            px(12),
            700,
            GOLD,
            single | DT_RIGHT,
        );
        let vault = match card.vaulted {
            Some(true) => "EN VOÛTE",
            Some(false) => "DISPONIBLE",
            None => "STATUT INCONNU",
        };
        label(
            dc,
            &format!("{} · {vault}", card.refinement),
            box_at(9, 27, 42),
            px(10),
            700,
            MUTED,
            single,
        );
        let amount = |value: Option<f64>, unit| {
            value.map_or_else(
                || format!("— {unit}"),
                |value| format!("{value:.1} {unit}").replace('.', ","),
            )
        };
        let platinum = amount(card.platinum, "p");
        let ducats = amount(card.ducats, "d");
        label(
            dc,
            &platinum,
            box_at(9, 45, 61),
            px(13),
            700,
            if best { BRIGHT_GOLD } else { MUTED },
            single,
        );
        label(
            dc,
            &ducats,
            box_at(0, 45, 61),
            px(11),
            600,
            GOLD,
            single | DT_RIGHT,
        );
    }
    if cards.len() > visible_rows * cols as usize {
        let first_displayed = first + 1;
        let shown = last.saturating_sub(first);
        let controls = rewards.picker_scroll_keys.get().map_or_else(
            || " · défilement indisponible".into(),
            |keys| {
                let chord = match keys {
                    PickerScrollKeys::ControlAlt => "Ctrl + Alt",
                    PickerScrollKeys::ControlShift => "Ctrl + Maj",
                };
                format!(" · {chord} + PgUp/PgDn")
            },
        );
        let footer = format!(
            "{first_displayed}–{} / {}{controls}",
            first + shown,
            cards.len()
        );
        let footer_area = RECT {
            left: pad,
            top: area.bottom - px(PICKER_FOOTER + PADDING),
            right: width - pad,
            bottom: area.bottom - pad,
        };
        rounded(dc, footer_area, px(8), SUMMARY);
        let mut label_area = footer_area;
        label_area.left += px(8);
        label_area.right -= px(8);
        label_area.top += px(4);
        label(dc, &footer, label_area, px(11), 600, MUTED, single);
    } else if let Some((price, _)) = cards
        .iter()
        .filter_map(|card| card.platinum.map(|price| (price, card.ducats)))
        .max_by(|left, right| left.0.total_cmp(&right.0))
    {
        let footer_area = RECT {
            left: pad,
            top: area.bottom - px(PICKER_FOOTER + PADDING),
            right: width - pad,
            bottom: area.bottom - pad,
        };
        rounded(dc, footer_area, px(8), SUMMARY);
        let mut label_area = footer_area;
        label_area.left += px(8);
        label_area.top += px(4);
        label_area.right -= px(8);
        label(
            dc,
            &format!("Meilleur choix · ≈ {} p", platinum_amount(price)),
            label_area,
            px(11),
            600,
            BRIGHT_GOLD,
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
        assert_eq!(panel_size(normal, 1, 1920, 1080, false), (202, 180));
        assert_eq!(panel_size(normal, 4, 1920, 1080, false), (778, 180));
        let large = Layout::new(super::super::Corner::TopRight, 150).unwrap();
        assert_eq!(columns(large, 4, 800), 2);
        assert_eq!(panel_size(large, 4, 800, 1080, false), (591, 444));
        assert_eq!(panel_size(normal, 6, 1920, 1080, true), (486, 300));
        assert_eq!(panel_size(normal, 6, 380, 1080, true), (248, 510));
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
            offscreen_colors(&picker, &[(0, 4), (210, 78), (448, 78), (210, 148)]),
            [PANEL, CARD, BEST_CARD, BEST_CARD],
        );
    }

    fn offscreen_colors(cards: &RewardCards, points: &[(i32, i32)]) -> Vec<u32> {
        use windows_sys::Win32::Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, GetPixel, BITMAPINFO, BI_RGB,
            DIB_RGB_COLORS,
        };
        let layout = Layout::default();
        let (width, height) = panel_size(layout, cards.len(), 1920, 1080, cards.is_picker());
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
