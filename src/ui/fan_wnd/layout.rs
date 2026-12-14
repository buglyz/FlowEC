//! Responsive DPI-aware layout rectangles and custom canvas hit-testing for `FanControlWindow`.

use crate::ecc::types::CURVE_POINTS;
use crate::win32::scale_dpi;

#[derive(Debug, Clone, Copy, Default)]
pub struct UiRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl UiRect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn from_xywh(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }

    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }

    #[cfg(windows)]
    pub const fn to_win32(self) -> windows::Win32::Foundation::RECT {
        windows::Win32::Foundation::RECT {
            left: self.left,
            top: self.top,
            right: self.right,
            bottom: self.bottom,
        }
    }
}

pub const RANGE_MINUTES: [i32; 8] = [1, 5, 15, 30, 60, 120, 240, 480];
pub const RANGE_LABELS: [&str; 8] = ["1m", "5m", "15m", "30m", "1h", "2h", "4h", "8h"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiHitTarget {
    AutostartToggle,
    OemButton,
    ThemeButton,
    ModeCurve,
    ModeTarget,
    ManualToggle,
    ManualSlider,
    PresetSave,
    PresetAdd,
    PresetAux,
    TargetApply,
    ResetCurve,
    RangeChip(usize),
}

#[derive(Debug, Clone)]
pub struct FanLayout {
    pub header_title: UiRect,
    pub header_status: UiRect,
    pub btn_autostart: UiRect,
    pub btn_oem: UiRect,
    pub btn_theme: UiRect,

    pub metric_cards: [UiRect; 4],

    pub left_card: UiRect,
    pub mode_track: UiRect,
    pub btn_mode_curve: UiRect,
    pub btn_mode_target: UiRect,
    pub btn_manual_toggle: UiRect,
    pub slider_manual: UiRect,
    pub lbl_manual_val: UiRect,

    pub lbl_preset: UiRect,
    pub cmb_preset: UiRect,
    pub btn_preset_save: UiRect,
    pub btn_preset_add: UiRect,
    pub btn_preset_aux: UiRect,

    pub target_bar: UiRect,
    pub lbl_target_temp: UiRect,
    pub edit_target_temp: UiRect,
    pub lbl_target_hyst: UiRect,
    pub edit_target_hyst: UiRect,
    pub lbl_target_kp: UiRect,
    pub edit_target_kp: UiRect,
    pub btn_target_apply: UiRect,

    pub curve_canvas: UiRect,
    pub point_boxes: [UiRect; CURVE_POINTS],
    pub point_temp_edits: [UiRect; CURVE_POINTS],
    pub point_speed_edits: [UiRect; CURVE_POINTS],

    pub lbl_strategy: UiRect,
    pub cmb_strategy: UiRect,
    pub btn_reset_curve: UiRect,

    pub right_card: UiRect,
    pub range_title: UiRect,
    pub range_track: UiRect,
    pub range_buttons: [UiRect; 8],
    pub history_canvas: UiRect,

    pub footer_bar: UiRect,
}

impl FanLayout {
    pub fn compute(client_w: i32, client_h: i32, dpi: i32) -> Self {
        let s = |px: i32| scale_dpi(px, dpi);
        let pad = s(18);
        let gap = s(12);
        let inner = s(16);

        let w = client_w.max(s(940));
        let h = client_h.max(s(660));
        let content_w = w - pad * 2;

        // Top header bar
        let header_y = pad;
        let header_h = s(34);
        let btn_theme_w = s(86);
        let btn_oem_w = s(112);
        let btn_auto_w = s(114);
        let btn_theme = UiRect::from_xywh(w - pad - btn_theme_w, header_y, btn_theme_w, header_h);
        let btn_oem = UiRect::from_xywh(
            btn_theme.left - s(8) - btn_oem_w,
            header_y,
            btn_oem_w,
            header_h,
        );
        let btn_autostart = UiRect::from_xywh(
            btn_oem.left - s(8) - btn_auto_w,
            header_y,
            btn_auto_w,
            header_h,
        );
        let header_title = UiRect::from_xywh(pad, header_y, s(150), header_h);
        let header_status = UiRect::new(
            header_title.right + s(6),
            header_y + s(3),
            (btn_autostart.left - s(12)).max(header_title.right + s(120)),
            header_y + header_h - s(3),
        );

        // 4 KPI telemetry cards
        let cards_y = header_y + header_h + s(14);
        let cards_h = s(94);
        let card_w = (content_w - gap * 3) / 4;
        let mut metric_cards = [UiRect::default(); 4];
        for (i, slot) in metric_cards.iter_mut().enumerate() {
            let x = pad + (i as i32) * (card_w + gap);
            let right = if i == 3 { w - pad } else { x + card_w };
            *slot = UiRect::new(x, cards_y, right, cards_y + cards_h);
        }

        // Main two-column workspace
        let footer_h = s(24);
        let body_y = cards_y + cards_h + gap;
        let body_bottom = (h - pad - footer_h - s(4)).max(body_y + s(380));
        let left_w = ((content_w - gap) * 53) / 100;
        let left_card = UiRect::new(pad, body_y, pad + left_w, body_bottom);
        let right_card = UiRect::new(left_card.right + gap, body_y, w - pad, body_bottom);

        // Left card: Row 1 — Mode segmented control + Manual toggle + AA slider
        let lx = left_card.left + inner;
        let lw = left_card.width() - inner * 2;
        let row1_y = left_card.top + inner;
        let row_h = s(32);

        let seg_w = s(172);
        let mode_track = UiRect::from_xywh(lx, row1_y, seg_w, row_h);
        let seg_pad = s(3);
        let seg_half = (seg_w - seg_pad * 2) / 2;
        let btn_mode_curve = UiRect::from_xywh(
            mode_track.left + seg_pad,
            row1_y + seg_pad,
            seg_half,
            row_h - seg_pad * 2,
        );
        let btn_mode_target = UiRect::new(
            btn_mode_curve.right,
            row1_y + seg_pad,
            mode_track.right - seg_pad,
            row1_y + row_h - seg_pad,
        );

        let manual_toggle_w = s(106);
        let btn_manual_toggle =
            UiRect::from_xywh(mode_track.right + s(12), row1_y, manual_toggle_w, row_h);
        let val_w = s(44);
        let lbl_manual_val = UiRect::from_xywh(lx + lw - val_w, row1_y, val_w, row_h);
        let slider_manual = UiRect::new(
            btn_manual_toggle.right + s(8),
            row1_y,
            (lbl_manual_val.left - s(8)).max(btn_manual_toggle.right + s(64)),
            row1_y + row_h,
        );

        // Left card: Row 2 — Preset dropdown + Save / Add / Restore-Delete buttons
        let row2_y = row1_y + row_h + s(10);
        let row2_h = s(28);
        let lbl_preset = UiRect::from_xywh(lx, row2_y, s(36), row2_h);
        let btn_aux_w = s(76);
        let btn_add_w = s(56);
        let btn_save_w = s(56);
        let btn_preset_aux = UiRect::from_xywh(lx + lw - btn_aux_w, row2_y, btn_aux_w, row2_h);
        let btn_preset_add = UiRect::from_xywh(
            btn_preset_aux.left - s(6) - btn_add_w,
            row2_y,
            btn_add_w,
            row2_h,
        );
        let btn_preset_save = UiRect::from_xywh(
            btn_preset_add.left - s(6) - btn_save_w,
            row2_y,
            btn_save_w,
            row2_h,
        );
        let cmb_preset = UiRect::new(
            lbl_preset.right + s(4),
            row2_y + s(1),
            (btn_preset_save.left - s(8)).max(lbl_preset.right + s(90)),
            row2_y + row2_h,
        );

        // Left card: Row 3 — Target-temperature parameter bar
        let row3_y = row2_y + row2_h + s(10);
        let row3_h = s(32);
        let target_bar = UiRect::from_xywh(lx, row3_y, lw, row3_h);
        let edit_h = s(22);
        let edit_y = row3_y + (row3_h - edit_h) / 2;
        let lbl_t_w = s(48);
        let ed_t_w = s(46);
        let mut cx = lx + s(10);
        let lbl_target_temp = UiRect::from_xywh(cx, row3_y, lbl_t_w, row3_h);
        cx += lbl_t_w + s(2);
        let edit_target_temp = UiRect::from_xywh(cx, edit_y, ed_t_w, edit_h);
        cx += ed_t_w + s(12);
        let lbl_target_hyst = UiRect::from_xywh(cx, row3_y, lbl_t_w, row3_h);
        cx += lbl_t_w + s(2);
        let edit_target_hyst = UiRect::from_xywh(cx, edit_y, ed_t_w, edit_h);
        cx += ed_t_w + s(12);
        let lbl_target_kp = UiRect::from_xywh(cx, row3_y, s(50), row3_h);
        cx += s(52);
        let edit_target_kp = UiRect::from_xywh(cx, edit_y, ed_t_w, edit_h);
        let apply_w = s(64);
        let btn_target_apply = UiRect::from_xywh(
            target_bar.right - s(6) - apply_w,
            row3_y + s(4),
            apply_w,
            row3_h - s(8),
        );

        // Left card bottom: strategy row + 5-point edit strip
        let strat_h = s(28);
        let strat_y = left_card.bottom - inner - strat_h;
        let lbl_strategy = UiRect::from_xywh(lx, strat_y, s(62), strat_h);
        let reset_w = s(92);
        let btn_reset_curve = UiRect::from_xywh(lx + lw - reset_w, strat_y, reset_w, strat_h);
        let cmb_strategy = UiRect::new(
            lbl_strategy.right + s(6),
            strat_y + s(1),
            (btn_reset_curve.left - s(10)).max(lbl_strategy.right + s(120)),
            strat_y + strat_h,
        );

        let pt_row_h = s(58);
        let pt_row_y = strat_y - s(10) - pt_row_h;
        let pt_gap = s(6);
        let pt_w = (lw - pt_gap * 4) / 5;
        let mut point_boxes = [UiRect::default(); CURVE_POINTS];
        let mut point_temp_edits = [UiRect::default(); CURVE_POINTS];
        let mut point_speed_edits = [UiRect::default(); CURVE_POINTS];
        for i in 0..CURVE_POINTS {
            let bx = lx + (i as i32) * (pt_w + pt_gap);
            let br = if i == CURVE_POINTS - 1 {
                lx + lw
            } else {
                bx + pt_w
            };
            let box_rect = UiRect::new(bx, pt_row_y, br, pt_row_y + pt_row_h);
            point_boxes[i] = box_rect;
            let ed_y = pt_row_y + s(26);
            let ed_h = s(22);
            let pad_x = s(6);
            let half_w = ((box_rect.width() - pad_x * 2 - s(4)) / 2).max(s(24));
            point_temp_edits[i] = UiRect::from_xywh(bx + pad_x, ed_y, half_w, ed_h);
            point_speed_edits[i] = UiRect::new(
                point_temp_edits[i].right + s(4),
                ed_y,
                (br - pad_x).max(point_temp_edits[i].right + s(28)),
                ed_y + ed_h,
            );
        }

        let curve_canvas = UiRect::new(
            lx,
            row3_y + row3_h + s(10),
            lx + lw,
            (pt_row_y - s(10)).max(row3_y + row3_h + s(130)),
        );

        // Right card: title + segmented time-range chips + history chart canvas
        let rx = right_card.left + inner;
        let rw = right_card.width() - inner * 2;
        let r_top = right_card.top + inner;
        let r_head_h = s(30);
        let range_title = UiRect::from_xywh(rx, r_top, s(112), r_head_h);
        let range_track = UiRect::new(range_title.right + s(6), r_top, rx + rw, r_top + r_head_h);
        let chip_pad = s(3);
        let inner_w = (range_track.width() - chip_pad * 2).max(s(160));
        let mut range_buttons = [UiRect::default(); 8];
        for (i, slot) in range_buttons.iter_mut().enumerate() {
            let x0 = range_track.left + chip_pad + (inner_w * i as i32) / 8;
            let x1 = range_track.left + chip_pad + (inner_w * (i as i32 + 1)) / 8;
            *slot = UiRect::new(x0, r_top + chip_pad, x1, r_top + r_head_h - chip_pad);
        }

        let history_canvas = UiRect::new(
            rx,
            r_top + r_head_h + s(12),
            rx + rw,
            (right_card.bottom - inner).max(r_top + r_head_h + s(200)),
        );

        let footer_bar = UiRect::new(pad, body_bottom + s(6), w - pad, h - pad + s(4));

        Self {
            header_title,
            header_status,
            btn_autostart,
            btn_oem,
            btn_theme,
            metric_cards,
            left_card,
            mode_track,
            btn_mode_curve,
            btn_mode_target,
            btn_manual_toggle,
            slider_manual,
            lbl_manual_val,
            lbl_preset,
            cmb_preset,
            btn_preset_save,
            btn_preset_add,
            btn_preset_aux,
            target_bar,
            lbl_target_temp,
            edit_target_temp,
            lbl_target_hyst,
            edit_target_hyst,
            lbl_target_kp,
            edit_target_kp,
            btn_target_apply,
            curve_canvas,
            point_boxes,
            point_temp_edits,
            point_speed_edits,
            lbl_strategy,
            cmb_strategy,
            btn_reset_curve,
            right_card,
            range_title,
            range_track,
            range_buttons,
            history_canvas,
            footer_bar,
        }
    }

    pub fn hit_test(&self, mx: i32, my: i32) -> Option<UiHitTarget> {
        if self.btn_autostart.contains(mx, my) {
            return Some(UiHitTarget::AutostartToggle);
        }
        if self.btn_oem.contains(mx, my) {
            return Some(UiHitTarget::OemButton);
        }
        if self.btn_theme.contains(mx, my) {
            return Some(UiHitTarget::ThemeButton);
        }
        if self.btn_mode_curve.contains(mx, my) {
            return Some(UiHitTarget::ModeCurve);
        }
        if self.btn_mode_target.contains(mx, my) {
            return Some(UiHitTarget::ModeTarget);
        }
        if self.btn_manual_toggle.contains(mx, my) {
            return Some(UiHitTarget::ManualToggle);
        }
        if self.slider_manual.contains(mx, my) {
            return Some(UiHitTarget::ManualSlider);
        }
        if self.btn_preset_save.contains(mx, my) {
            return Some(UiHitTarget::PresetSave);
        }
        if self.btn_preset_add.contains(mx, my) {
            return Some(UiHitTarget::PresetAdd);
        }
        if self.btn_preset_aux.contains(mx, my) {
            return Some(UiHitTarget::PresetAux);
        }
        if self.btn_target_apply.contains(mx, my) {
            return Some(UiHitTarget::TargetApply);
        }
        if self.btn_reset_curve.contains(mx, my) {
            return Some(UiHitTarget::ResetCurve);
        }
        for (i, rect) in self.range_buttons.iter().enumerate() {
            if rect.contains(mx, my) {
                return Some(UiHitTarget::RangeChip(i));
            }
        }
        None
    }

    pub fn slider_value_for_x(&self, mx: i32, dpi: i32) -> i32 {
        let pad = scale_dpi(8, dpi);
        let x0 = self.slider_manual.left + pad;
        let x1 = (self.slider_manual.right - pad).max(x0 + 1);
        let ratio = (f64::from(mx - x0) / f64::from(x1 - x0)).clamp(0.0, 1.0);
        (ratio * 100.0).round() as i32
    }
}

#[cfg(test)]
mod tests {
    use super::{FanLayout, UiHitTarget};

    #[test]
    fn layout_hit_tests_custom_controls_and_slider() {
        let lay = FanLayout::compute(1160, 760, 96);
        let cx = (lay.btn_theme.left + lay.btn_theme.right) / 2;
        let cy = (lay.btn_theme.top + lay.btn_theme.bottom) / 2;
        assert_eq!(lay.hit_test(cx, cy), Some(UiHitTarget::ThemeButton));

        let rx = (lay.range_buttons[3].left + lay.range_buttons[3].right) / 2;
        let ry = (lay.range_buttons[3].top + lay.range_buttons[3].bottom) / 2;
        assert_eq!(lay.hit_test(rx, ry), Some(UiHitTarget::RangeChip(3)));

        assert_eq!(lay.slider_value_for_x(lay.slider_manual.left, 96), 0);
        assert_eq!(lay.slider_value_for_x(lay.slider_manual.right, 96), 100);
    }
}
