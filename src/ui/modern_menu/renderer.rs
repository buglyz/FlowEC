//! DirectWrite + 32-bit anti-aliased SDF renderer for the modern layered popup menu.

use windows::Win32::Foundation::RECT;

use crate::config::colorref;
use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px, measure_text_width_dwrite_px};
use crate::ui::render::LayeredSurface;
use crate::ui::surface_draw::{
    draw_checkmark, draw_chevron_right, draw_external_arrow, draw_hline, draw_rounded_shadow,
    fill_circle, fill_rounded_rect, stroke_circle, stroke_rounded_rect,
};
use crate::ui::theme::{
    ACCENT, ACCENT_SOFT_TEXT, BG_ACTIVE_PILL, BG_SURFACE, BORDER_SUBTLE, DIVIDER, SHADOW_TINT,
    TEXT_MUTED, TEXT_PRIMARY, UI_FONT_FAMILY,
};
use crate::win32::scale_dpi;

use super::model::{MenuAction, MenuIndicator, MenuItem};

const RADIO_RING_MUTED: u32 = colorref(185, 176, 164);

#[derive(Debug, Clone)]
pub struct RowGeometry {
    pub top: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone)]
pub struct MenuLayout {
    pub surface_w: i32,
    pub surface_h: i32,
    pub card_rect: RECT,
    pub shadow_left: i32,
    pub shadow_top: i32,
    pub has_left_gutter: bool,
    pub rows: Vec<RowGeometry>,
    pub dpi: i32,
}

impl MenuLayout {
    pub fn compute(items: &[MenuItem], dpi: i32) -> Self {
        let s = |px: i32| scale_dpi(px, dpi);
        let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;

        let shadow_left = s(14);
        let shadow_top = s(12);
        let shadow_right = s(14);
        let shadow_bottom = s(18);

        let pad_x = s(6);
        let pad_y = s(6);
        let row_h = s(32);
        let header_h = s(25);
        let sep_h = s(9);

        let has_left_gutter = items
            .iter()
            .any(|item| !matches!(item.indicator, MenuIndicator::None));

        let left_inset = if has_left_gutter { s(32) } else { s(14) };
        let right_inset = s(14);
        let trailing_icon_w = s(16);
        let col_gap = s(18);
        let label_px = f(13.0);
        let meta_px = f(11.5);
        let header_px = f(11.5);

        let mut max_content_w = s(172);
        for item in items {
            match item.action {
                MenuAction::Separator => {}
                MenuAction::Header => {
                    let lw =
                        measure_text_width_dwrite_px(UI_FONT_FAMILY, header_px, 500, &item.label)
                            .unwrap_or_else(|| s(120));
                    let total = s(14) + lw + s(14);
                    max_content_w = max_content_w.max(total);
                }
                MenuAction::Command(_) | MenuAction::Submenu(_) => {
                    let weight = if item.bold || item.accent || item.indicator.is_active() {
                        600
                    } else {
                        400
                    };
                    let lw =
                        measure_text_width_dwrite_px(UI_FONT_FAMILY, label_px, weight, &item.label)
                            .unwrap_or_else(|| s(100));
                    let mw = if item.meta.is_empty() {
                        0
                    } else {
                        measure_text_width_dwrite_px(UI_FONT_FAMILY, meta_px, 400, &item.meta)
                            .unwrap_or_else(|| s(36))
                    };
                    let has_icon = item.has_submenu() || item.external_arrow;
                    let mut total = left_inset + lw + right_inset;
                    if mw > 0 {
                        total += col_gap + mw;
                    }
                    if has_icon {
                        total += trailing_icon_w + if mw > 0 { s(4) } else { s(8) };
                    }
                    max_content_w = max_content_w.max(total);
                }
            }
        }

        let card_w = (max_content_w + pad_x * 2).clamp(s(196), s(380));
        let mut y = shadow_top + pad_y;
        let mut rows = Vec::with_capacity(items.len());
        for item in items {
            let h = match item.action {
                MenuAction::Separator => sep_h,
                MenuAction::Header => header_h,
                MenuAction::Command(_) | MenuAction::Submenu(_) => row_h,
            };
            rows.push(RowGeometry {
                top: y,
                bottom: y + h,
            });
            y += h;
        }
        let card_h = (y - shadow_top + pad_y).max(s(36));
        let card_rect = RECT {
            left: shadow_left,
            top: shadow_top,
            right: shadow_left + card_w,
            bottom: shadow_top + card_h,
        };

        Self {
            surface_w: shadow_left + card_w + shadow_right,
            surface_h: shadow_top + card_h + shadow_bottom,
            card_rect,
            shadow_left,
            shadow_top,
            has_left_gutter,
            rows,
            dpi,
        }
    }

    pub fn hit_test_row(&self, local_x: i32, local_y: i32) -> Option<usize> {
        if local_x < self.card_rect.left
            || local_x >= self.card_rect.right
            || local_y < self.card_rect.top
            || local_y >= self.card_rect.bottom
        {
            return None;
        }
        self.rows
            .iter()
            .position(|row| local_y >= row.top && local_y < row.bottom)
    }
}

pub fn render_menu_surface(
    surface: &mut LayeredSurface,
    layout: &MenuLayout,
    items: &[MenuItem],
    hovered_idx: Option<usize>,
    open_submenu_idx: Option<usize>,
) {
    let dpi = layout.dpi;
    let s = |px: i32| scale_dpi(px, dpi);
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;

    surface.clear_transparent(false);

    let w = surface.width();
    let h = surface.height();
    let card = layout.card_rect;
    let cx0 = card.left as f32;
    let cy0 = card.top as f32;
    let cx1 = card.right as f32;
    let cy1 = card.bottom as f32;
    let card_radius = f(12.0);

    {
        let buf = surface.pixels_mut();

        // Soft diffused warm espresso elevation shadow
        draw_rounded_shadow(
            buf,
            w,
            h,
            cx0,
            cy0,
            cx1,
            cy1,
            card_radius,
            0.0,
            f(4.0),
            f(13.0),
            SHADOW_TINT,
            42,
        );
        // Tight contact shadow directly beneath card
        draw_rounded_shadow(
            buf,
            w,
            h,
            cx0,
            cy0,
            cx1,
            cy1,
            card_radius,
            0.0,
            f(1.5),
            f(4.0),
            SHADOW_TINT,
            24,
        );

        // Pure white card body + 1px warm border
        fill_rounded_rect(buf, w, h, cx0, cy0, cx1, cy1, card_radius, BG_SURFACE, 255);
        stroke_rounded_rect(
            buf,
            w,
            h,
            cx0,
            cy0,
            cx1,
            cy1,
            card_radius,
            f(1.0),
            BORDER_SUBTLE,
            255,
        );
    }

    let pad_x = s(6);
    let pill_radius = f(8.0);
    let label_px = f(13.0);
    let meta_px = f(11.5);
    let header_px = f(11.5);
    let left_inset = if layout.has_left_gutter { s(32) } else { s(14) };

    for (idx, (item, row)) in items.iter().zip(layout.rows.iter()).enumerate() {
        match item.action {
            MenuAction::Separator => {
                let mid_y = (row.top + row.bottom) / 2;
                let buf = surface.pixels_mut();
                draw_hline(
                    buf,
                    w,
                    h,
                    card.left + s(12),
                    card.right - s(12),
                    mid_y,
                    1,
                    DIVIDER,
                    255,
                );
            }
            MenuAction::Header => {
                let text_rc = RECT {
                    left: card.left + s(14),
                    top: row.top,
                    right: card.right - s(14),
                    bottom: row.bottom,
                };
                let _ = draw_text_dwrite_px(
                    surface.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    header_px,
                    500,
                    &item.label,
                    text_rc,
                    TEXT_MUTED,
                    TextHAlign::Left,
                );
            }
            MenuAction::Command(_) | MenuAction::Submenu(_) => {
                let is_highlighted =
                    item.enabled && (hovered_idx == Some(idx) || open_submenu_idx == Some(idx));
                let is_active = item.indicator.is_active();
                let mid_y = (row.top + row.bottom) as f32 * 0.5;

                if is_highlighted {
                    let buf = surface.pixels_mut();
                    fill_rounded_rect(
                        buf,
                        w,
                        h,
                        (card.left + pad_x) as f32,
                        (row.top + 1) as f32,
                        (card.right - pad_x) as f32,
                        (row.bottom - 1) as f32,
                        pill_radius,
                        BG_ACTIVE_PILL,
                        255,
                    );
                }

                // Left indicator (radio circle or checkmark)
                if layout.has_left_gutter {
                    let icx = (card.left + pad_x + s(15)) as f32;
                    let buf = surface.pixels_mut();
                    match item.indicator {
                        MenuIndicator::Radio(true) => {
                            stroke_circle(buf, w, h, icx, mid_y, f(4.8), f(1.4), ACCENT, 255);
                            fill_circle(buf, w, h, icx, mid_y, f(2.4), ACCENT, 255);
                        }
                        MenuIndicator::Radio(false) => {
                            let ring_col = if item.enabled {
                                RADIO_RING_MUTED
                            } else {
                                DIVIDER
                            };
                            stroke_circle(buf, w, h, icx, mid_y, f(4.6), f(1.2), ring_col, 255);
                        }
                        MenuIndicator::Check(true) => {
                            let col = if item.enabled { ACCENT } else { TEXT_MUTED };
                            draw_checkmark(buf, w, h, icx, mid_y, f(9.5), f(1.6), col);
                        }
                        MenuIndicator::Check(false) | MenuIndicator::None => {}
                    }
                }

                // Trailing icon (submenu chevron or external-link arrow)
                let mut right_edge = card.right - pad_x - s(10);
                if item.has_submenu() {
                    let acx = (right_edge - s(4)) as f32;
                    let col = if is_highlighted || item.accent {
                        ACCENT
                    } else {
                        TEXT_MUTED
                    };
                    draw_chevron_right(
                        surface.pixels_mut(),
                        w,
                        h,
                        acx,
                        mid_y,
                        f(8.2),
                        f(1.35),
                        col,
                    );
                    right_edge -= s(15);
                } else if item.external_arrow {
                    let acx = (right_edge - s(4)) as f32;
                    let col = if item.accent { ACCENT } else { TEXT_MUTED };
                    draw_external_arrow(
                        surface.pixels_mut(),
                        w,
                        h,
                        acx,
                        mid_y,
                        f(8.5),
                        f(1.4),
                        col,
                    );
                    right_edge -= s(16);
                }

                // Right-aligned metadata text (e.g., "45%", "闭环", "0xFF", "双击直达")
                let mut label_right = right_edge;
                if !item.meta.is_empty() {
                    let meta_weight = if is_active || item.accent { 600 } else { 400 };
                    let meta_w = measure_text_width_dwrite_px(
                        UI_FONT_FAMILY,
                        meta_px,
                        meta_weight,
                        &item.meta,
                    )
                    .unwrap_or_else(|| s(36));
                    let meta_rc = RECT {
                        left: (right_edge - meta_w - s(4)).max(card.left + left_inset + s(40)),
                        top: row.top,
                        right: right_edge,
                        bottom: row.bottom,
                    };
                    let meta_col = if !item.enabled {
                        TEXT_MUTED
                    } else if is_active || item.accent || is_highlighted {
                        ACCENT_SOFT_TEXT
                    } else {
                        TEXT_MUTED
                    };
                    let _ = draw_text_dwrite_px(
                        surface.pixels_mut(),
                        w,
                        h,
                        UI_FONT_FAMILY,
                        meta_px,
                        meta_weight,
                        &item.meta,
                        meta_rc,
                        meta_col,
                        TextHAlign::Right,
                    );
                    label_right = (meta_rc.left - s(8)).max(card.left + left_inset + s(16));
                }

                // Main label
                let label_col = if !item.enabled {
                    TEXT_MUTED
                } else if item.accent {
                    ACCENT
                } else if is_highlighted && is_active {
                    ACCENT_SOFT_TEXT
                } else {
                    TEXT_PRIMARY
                };
                let label_weight = if item.accent || item.bold || is_active {
                    600
                } else {
                    400
                };
                let label_rc = RECT {
                    left: card.left + pad_x + left_inset - s(6),
                    top: row.top,
                    right: label_right,
                    bottom: row.bottom,
                };
                let _ = draw_text_dwrite_px(
                    surface.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    label_px,
                    label_weight,
                    &item.label,
                    label_rc,
                    label_col,
                    TextHAlign::Left,
                );
            }
        }
    }
}
