//! Responsive DPI-aware geometry computation for the native Fan Control window.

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

#[derive(Debug, Clone)]
pub struct FanLayout {
    pub header_title: UiRect,
    pub btn_theme: UiRect,
    pub btn_oem: UiRect,
    pub chk_autostart: UiRect,

    pub metric_cards: [UiRect; 4],

    pub left_card: UiRect,
    pub right_card: UiRect,

    pub btn_mode_curve: UiRect,
    pub btn_mode_target: UiRect,
    pub chk_manual: UiRect,
    pub slider_manual: UiRect,
    pub lbl_manual_val: UiRect,

    pub lbl_preset: UiRect,
    pub cmb_preset: UiRect,
    pub btn_preset_save: UiRect,
    pub btn_preset_add: UiRect,
    pub btn_preset_aux: UiRect,

    pub lbl_target_temp: UiRect,
    pub edit_target_temp: UiRect,
    pub lbl_target_hyst: UiRect,
    pub edit_target_hyst: UiRect,
    pub lbl_target_kp: UiRect,
    pub edit_target_kp: UiRect,
    pub btn_target_apply: UiRect,

    pub curve_canvas: UiRect,

    pub point_temp_edits: [UiRect; CURVE_POINTS],
    pub point_speed_edits: [UiRect; CURVE_POINTS],
    pub point_headers: [UiRect; CURVE_POINTS],

    pub lbl_strategy: UiRect,
    pub cmb_strategy: UiRect,
    pub btn_reset_curve: UiRect,
    pub status_banner: UiRect,

    pub range_title: UiRect,
    pub range_buttons: [UiRect; 8],
    pub history_canvas: UiRect,
}

impl FanLayout {
    pub fn compute(client_w: i32, client_h: i32, dpi: i32) -> Self {
        let s = |px: i32| scale_dpi(px, dpi);
        let pad = s(14);
        let gap = s(10);
        let w = client_w.max(s(880));
        let h = client_h.max(s(620));

        // 1. Header row
        let hdr_h = s(32);
        let hdr_y = pad;
        let auto_w = s(112);
        let oem_w = s(126);
        let theme_w = s(84);
        let chk_autostart = UiRect::from_xywh(w - pad - auto_w, hdr_y + s(4), auto_w, s(24));
        let btn_oem =
            UiRect::from_xywh(chk_autostart.left - gap - oem_w, hdr_y + s(2), oem_w, s(28));
        let btn_theme =
            UiRect::from_xywh(btn_oem.left - gap - theme_w, hdr_y + s(2), theme_w, s(28));
        let header_title = UiRect::new(pad, hdr_y, btn_theme.left - gap, hdr_y + hdr_h);

        // 2. Top 4 telemetry metric cards
        let cards_y = hdr_y + hdr_h + gap;
        let card_h = s(78);
        let total_cards_w = w - pad * 2 - gap * 3;
        let c_w = total_cards_w / 4;
        let mut metric_cards = [UiRect::default(); 4];
        for (i, slot) in metric_cards.iter_mut().enumerate() {
            let x = pad + (i as i32) * (c_w + gap);
            let right = if i == 3 { w - pad } else { x + c_w };
            *slot = UiRect::new(x, cards_y, right, cards_y + card_h);
        }

        // 3. Main two-column panels
        let body_y = cards_y + card_h + gap;
        let body_h = (h - body_y - pad).max(s(420));
        let total_body_w = w - pad * 2 - gap;
        let left_w = (total_body_w * 49) / 100;
        let left_card = UiRect::new(pad, body_y, pad + left_w, body_y + body_h);
        let right_card = UiRect::new(left_card.right + gap, body_y, w - pad, body_y + body_h);

        // Left panel internal layout
        let lp = s(12);
        let lx = left_card.left + lp;
        let lw = left_card.width() - lp * 2;
        let row_h = s(26);
        let row_gap = s(8);

        // Row 1: Control mode + Manual lock slider
        let r1_y = left_card.top + lp;
        let mode_w = s(74);
        let btn_mode_curve = UiRect::from_xywh(lx, r1_y, mode_w, row_h);
        let btn_mode_target = UiRect::from_xywh(btn_mode_curve.right + s(4), r1_y, mode_w, row_h);
        let chk_w = s(76);
        let chk_manual =
            UiRect::from_xywh(btn_mode_target.right + s(12), r1_y + s(2), chk_w, s(22));
        let val_w = s(40);
        let lbl_manual_val = UiRect::from_xywh(lx + lw - val_w, r1_y + s(4), val_w, s(20));
        let slider_manual = UiRect::new(
            chk_manual.right + s(4),
            r1_y,
            (lbl_manual_val.left - s(4)).max(chk_manual.right + s(40)),
            r1_y + row_h,
        );

        // Row 2: Preset selector + Save/Add/Restore-or-Delete
        let r2_y = r1_y + row_h + row_gap;
        let lbl_preset = UiRect::from_xywh(lx, r2_y + s(4), s(40), s(20));
        let btn_aux_w = s(70);
        let btn_add_w = s(56);
        let btn_save_w = s(56);
        let btn_preset_aux = UiRect::from_xywh(lx + lw - btn_aux_w, r2_y, btn_aux_w, row_h);
        let btn_preset_add = UiRect::from_xywh(
            btn_preset_aux.left - s(6) - btn_add_w,
            r2_y,
            btn_add_w,
            row_h,
        );
        let btn_preset_save = UiRect::from_xywh(
            btn_preset_add.left - s(6) - btn_save_w,
            r2_y,
            btn_save_w,
            row_h,
        );
        let cmb_preset = UiRect::new(
            lbl_preset.right + s(4),
            r2_y,
            (btn_preset_save.left - s(8)).max(lbl_preset.right + s(80)),
            r2_y + s(200),
        );

        // Row 3: Target temp params
        let r3_y = r2_y + row_h + row_gap;
        let lbl_t_w = s(48);
        let edit_t_w = s(50);
        let lbl_target_temp = UiRect::from_xywh(lx, r3_y + s(4), lbl_t_w, s(20));
        let edit_target_temp =
            UiRect::from_xywh(lbl_target_temp.right + s(2), r3_y + s(1), edit_t_w, s(24));
        let lbl_target_hyst =
            UiRect::from_xywh(edit_target_temp.right + s(10), r3_y + s(4), s(48), s(20));
        let edit_target_hyst =
            UiRect::from_xywh(lbl_target_hyst.right + s(2), r3_y + s(1), s(44), s(24));
        let lbl_target_kp =
            UiRect::from_xywh(edit_target_hyst.right + s(10), r3_y + s(4), s(26), s(20));
        let edit_target_kp =
            UiRect::from_xywh(lbl_target_kp.right + s(2), r3_y + s(1), s(44), s(24));
        let apply_w = s(68);
        let btn_target_apply = UiRect::from_xywh(lx + lw - apply_w, r3_y, apply_w, row_h);

        // Bottom rows inside left card (calculated bottom-up so curve canvas absorbs extra height)
        let status_h = s(20);
        let status_banner = UiRect::from_xywh(lx, left_card.bottom - lp - status_h, lw, status_h);

        let strat_y = status_banner.top - s(6) - row_h;
        let lbl_strategy = UiRect::from_xywh(lx, strat_y + s(4), s(60), s(20));
        let reset_w = s(84);
        let btn_reset_curve = UiRect::from_xywh(lx + lw - reset_w, strat_y, reset_w, row_h);
        let cmb_strategy = UiRect::new(
            lbl_strategy.right + s(4),
            strat_y,
            (btn_reset_curve.left - s(8)).max(lbl_strategy.right + s(90)),
            strat_y + s(180),
        );

        let pt_row_h = s(22);
        let pt_hdr_h = s(16);
        let pt_grid_h = pt_hdr_h + pt_row_h * 2 + s(6);
        let pt_top = strat_y - row_gap - pt_grid_h;
        let col_gap = s(6);
        let col_w = (lw - col_gap * ((CURVE_POINTS as i32) - 1)) / (CURVE_POINTS as i32);
        let mut point_headers = [UiRect::default(); CURVE_POINTS];
        let mut point_temp_edits = [UiRect::default(); CURVE_POINTS];
        let mut point_speed_edits = [UiRect::default(); CURVE_POINTS];
        for i in 0..CURVE_POINTS {
            let cx = lx + (i as i32) * (col_w + col_gap);
            let cw = if i + 1 == CURVE_POINTS {
                (lx + lw) - cx
            } else {
                col_w
            };
            point_headers[i] = UiRect::from_xywh(cx, pt_top, cw, pt_hdr_h);
            point_temp_edits[i] = UiRect::from_xywh(cx, pt_top + pt_hdr_h + s(2), cw, pt_row_h);
            point_speed_edits[i] =
                UiRect::from_xywh(cx, pt_top + pt_hdr_h + pt_row_h + s(5), cw, pt_row_h);
        }

        let curve_top = r3_y + row_h + row_gap;
        let curve_bottom = (pt_top - row_gap).max(curve_top + s(120));
        let curve_canvas = UiRect::new(lx, curve_top, lx + lw, curve_bottom);

        // Right panel internal layout
        let rx = right_card.left + lp;
        let rw = right_card.width() - lp * 2;
        let ry = right_card.top + lp;
        let range_title = UiRect::from_xywh(rx, ry + s(2), s(112), s(22));
        let btn_area_x = range_title.right + s(4);
        let btn_area_w = (rx + rw - btn_area_x).max(s(200));
        let btn_gap = s(4);
        let rb_w = (btn_area_w - btn_gap * 7) / 8;
        let mut range_buttons = [UiRect::default(); 8];
        for (i, slot) in range_buttons.iter_mut().enumerate() {
            let bx = btn_area_x + (i as i32) * (rb_w + btn_gap);
            let bw = if i == 7 { (rx + rw) - bx } else { rb_w };
            *slot = UiRect::from_xywh(bx, ry, bw, row_h);
        }

        let history_canvas = UiRect::new(rx, ry + row_h + row_gap, rx + rw, right_card.bottom - lp);

        Self {
            header_title,
            btn_theme,
            btn_oem,
            chk_autostart,
            metric_cards,
            left_card,
            right_card,
            btn_mode_curve,
            btn_mode_target,
            chk_manual,
            slider_manual,
            lbl_manual_val,
            lbl_preset,
            cmb_preset,
            btn_preset_save,
            btn_preset_add,
            btn_preset_aux,
            lbl_target_temp,
            edit_target_temp,
            lbl_target_hyst,
            edit_target_hyst,
            lbl_target_kp,
            edit_target_kp,
            btn_target_apply,
            curve_canvas,
            point_temp_edits,
            point_speed_edits,
            point_headers,
            lbl_strategy,
            cmb_strategy,
            btn_reset_curve,
            status_banner,
            range_title,
            range_buttons,
            history_canvas,
        }
    }
}
