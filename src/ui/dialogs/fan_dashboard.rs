//! Modern zero-scroll Warm Paper & Terracotta dashboard layout, hit-testing, and 32-bit
//! anti-aliased DirectWrite rendering for the Options -> Fan Control tab.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px};
use crate::ui::dialogs::modern_controls::OffscreenDib;
use crate::ui::surface_draw::{
    draw_hline, draw_toggle_switch, fill_circle, fill_rounded_rect, stroke_rounded_rect,
};
use crate::ui::theme::{
    ACCENT, ACCENT_HOVER, ACCENT_SOFT_TEXT, BG_ACTIVE_PILL, BG_HOVER, BG_PAPER, BG_SEGMENT_TRACK,
    BG_SURFACE, BORDER_STRONG, BORDER_SUBTLE, CHART_CPU, DIVIDER, SHADOW_TINT, STATUS_OK_BG,
    STATUS_OK_DOT, STATUS_OK_TEXT, STATUS_WARN_BG, STATUS_WARN_DOT, STATUS_WARN_TEXT, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY, TRACK_INACTIVE, UI_FONT_FAMILY,
};
use crate::win32::scale_dpi;

pub const MANUAL_QUICK_STEPS: [i32; 5] = [20, 40, 60, 80, 100];
pub const RANGE_SHORT_LABELS: [&str; 8] = ["1m", "5m", "15m", "30m", "1h", "2h", "4h", "8h"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanMode {
    Curve,
    Target,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartTab {
    Curve,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashHit {
    OemToggle,
    ModeSeg(FanMode),
    ManualQuick(i32),
    ChartTab(ChartTab),
    HistoryRange(usize),
}

pub struct DashSnapshot {
    pub hw_ok: bool,
    pub hw_status: String,
    pub oem_released: bool,
    pub cpu_text: String,
    pub cpu_hot: bool,
    pub gpu_text: String,
    pub gpu_hot: bool,
    pub duty_text: String,
    pub duty_accent: bool,
    pub rpm_text: String,
    pub mode: FanMode,
    pub manual_speed: i32,
    pub chart_tab: ChartTab,
    pub range_idx: usize,
    pub hovered: Option<DashHit>,
}

#[derive(Clone, Copy)]
pub struct CurvePointRow {
    pub temp_rc: RECT,
    pub temp_unit_rc: RECT,
    pub speed_rc: RECT,
    pub speed_unit_rc: RECT,
}

pub struct FanDashLayout {
    pub status_pill: RECT,
    pub oem_label_rc: RECT,
    pub oem_switch_rc: RECT,
    pub oem_hit_rc: RECT,

    pub kpi_cards: [RECT; 4],

    pub mode_card: RECT,
    pub mode_seg_track: RECT,
    pub mode_segs: [RECT; 3],

    // Mode Row 2 — Curve controls
    pub preset_lbl_rc: RECT,
    pub preset_combo_rc: RECT,
    pub save_btn_rc: RECT,
    pub add_btn_rc: RECT,
    pub aux_btn_rc: RECT,
    pub curve_strat_lbl_rc: RECT,
    pub curve_strat_combo_rc: RECT,

    // Mode Row 2 — Target controls
    pub t_temp_lbl_rc: RECT,
    pub t_temp_edit_rc: RECT,
    pub t_hyst_lbl_rc: RECT,
    pub t_hyst_edit_rc: RECT,
    pub t_kp_lbl_rc: RECT,
    pub t_kp_edit_rc: RECT,
    pub target_strat_lbl_rc: RECT,
    pub target_strat_combo_rc: RECT,

    // Mode Row 2 — Manual controls
    pub manual_slider_rc: RECT,
    pub manual_pct_rc: RECT,
    pub manual_quick_pills: [RECT; 5],

    // Chart Card
    pub chart_card: RECT,
    pub chart_tab_track: RECT,
    pub chart_tabs: [RECT; 2],
    pub reset_curve_btn_rc: RECT,
    pub curve_hint_rc: RECT,
    pub range_pills: [RECT; 8],
    pub chart_divider_y: i32,
    pub curve_canvas_rc: RECT,
    pub curve_pt_rows: [CurvePointRow; 5],
    pub hist_canvas_rc: RECT,
}

impl FanDashLayout {
    pub fn compute(w: i32, h: i32, dpi: i32) -> Self {
        let s = |px: i32| scale_dpi(px, dpi);
        let mx = s(18);
        let top_y = s(10);
        let cw = (w - mx * 2).max(s(380));
        let card_gap = s(10);
        let inner_pad = s(14);

        // 1. Top status & OEM release toggle strip
        let strip_h = s(30);
        let switch_w = s(38);
        let switch_h = s(20);
        let oem_lbl_w = s(126);
        let oem_switch_rc = RECT {
            left: mx + cw - switch_w,
            top: top_y + (strip_h - switch_h) / 2,
            right: mx + cw,
            bottom: top_y + (strip_h + switch_h) / 2,
        };
        let oem_label_rc = RECT {
            left: oem_switch_rc.left - s(8) - oem_lbl_w,
            top: top_y,
            right: oem_switch_rc.left - s(8),
            bottom: top_y + strip_h,
        };
        let oem_hit_rc = RECT {
            left: oem_label_rc.left,
            top: top_y,
            right: oem_switch_rc.right,
            bottom: top_y + strip_h,
        };
        let status_pill = RECT {
            left: mx,
            top: top_y + s(2),
            right: (oem_label_rc.left - s(12)).max(mx + s(160)),
            bottom: top_y + strip_h - s(2),
        };

        // 2. 4 KPI cards row
        let kpi_y = top_y + strip_h + s(8);
        let kpi_h = s(64);
        let kpi_gap = s(10);
        let kpi_w = (cw - kpi_gap * 3) / 4;
        let mut kpi_cards = [RECT::default(); 4];
        for (i, slot) in kpi_cards.iter_mut().enumerate() {
            let x0 = mx + (i as i32) * (kpi_w + kpi_gap);
            let x1 = if i == 3 { mx + cw } else { x0 + kpi_w };
            *slot = RECT {
                left: x0,
                top: kpi_y,
                right: x1,
                bottom: kpi_y + kpi_h,
            };
        }

        // 3. Mode & Parameters card
        let mode_y = kpi_y + kpi_h + card_gap;
        let mode_h = s(100);
        let mode_card = RECT {
            left: mx,
            top: mode_y,
            right: mx + cw,
            bottom: mode_y + mode_h,
        };
        let ix0 = mode_card.left + inner_pad;
        let ix1 = mode_card.right - inner_pad;
        let iw = (ix1 - ix0).max(s(240));

        let seg_y = mode_card.top + s(11);
        let seg_h = s(34);
        let mode_seg_track = RECT {
            left: ix0,
            top: seg_y,
            right: ix1,
            bottom: seg_y + seg_h,
        };
        let seg_pad = s(3);
        let seg_inner_w = (iw - seg_pad * 2).max(30);
        let seg_w = seg_inner_w / 3;
        let mode_segs = [
            RECT {
                left: ix0 + seg_pad,
                top: seg_y + seg_pad,
                right: ix0 + seg_pad + seg_w,
                bottom: seg_y + seg_h - seg_pad,
            },
            RECT {
                left: ix0 + seg_pad + seg_w,
                top: seg_y + seg_pad,
                right: ix0 + seg_pad + seg_w * 2,
                bottom: seg_y + seg_h - seg_pad,
            },
            RECT {
                left: ix0 + seg_pad + seg_w * 2,
                top: seg_y + seg_pad,
                right: ix1 - seg_pad,
                bottom: seg_y + seg_h - seg_pad,
            },
        ];

        // Mode Row 2 — shared vertical baseline
        let r2_y = seg_y + seg_h + s(13);
        let ctrl_h = s(28);
        let combo_h = s(26);
        let combo_y = r2_y + (ctrl_h - combo_h) / 2;

        // Curve controls
        let preset_lbl_rc = rect(ix0, r2_y, s(32), ctrl_h);
        let preset_combo_w = s(134).min((iw - s(260)).max(s(90)));
        let preset_combo_rc = rect(preset_lbl_rc.right + s(4), combo_y, preset_combo_w, combo_h);
        let save_btn_rc = rect(preset_combo_rc.right + s(8), r2_y, s(54), ctrl_h);
        let add_btn_rc = rect(save_btn_rc.right + s(6), r2_y, s(58), ctrl_h);
        let aux_btn_rc = rect(add_btn_rc.right + s(6), r2_y, s(72), ctrl_h);
        let curve_strat_lbl_rc = rect(aux_btn_rc.right + s(14), r2_y, s(32), ctrl_h);
        let curve_strat_combo_rc = RECT {
            left: curve_strat_lbl_rc.right + s(4),
            top: combo_y,
            right: ix1.max(curve_strat_lbl_rc.right + s(60)),
            bottom: combo_y + combo_h,
        };

        // Target controls
        let edit_h = s(25);
        let edit_y = r2_y + (ctrl_h - edit_h) / 2;
        let t_temp_lbl_rc = rect(ix0, r2_y, s(78), ctrl_h);
        let t_temp_edit_rc = rect(t_temp_lbl_rc.right + s(4), edit_y, s(48), edit_h);
        let t_hyst_lbl_rc = rect(t_temp_edit_rc.right + s(12), r2_y, s(54), ctrl_h);
        let t_hyst_edit_rc = rect(t_hyst_lbl_rc.right + s(4), edit_y, s(46), edit_h);
        let t_kp_lbl_rc = rect(t_hyst_edit_rc.right + s(12), r2_y, s(48), ctrl_h);
        let t_kp_edit_rc = rect(t_kp_lbl_rc.right + s(4), edit_y, s(46), edit_h);
        let target_strat_lbl_rc = rect(t_kp_edit_rc.right + s(16), r2_y, s(32), ctrl_h);
        let target_strat_combo_rc = RECT {
            left: target_strat_lbl_rc.right + s(4),
            top: combo_y,
            right: ix1.max(target_strat_lbl_rc.right + s(60)),
            bottom: combo_y + combo_h,
        };

        // Manual controls: slider + large % readout + 5 quick-step pills
        let pill_w = s(46);
        let pill_gap = s(6);
        let pills_total = pill_w * 5 + pill_gap * 4;
        let pct_w = s(52);
        let slider_w = (iw - pills_total - pct_w - s(20)).max(s(120));
        let manual_slider_rc = rect(ix0, r2_y, slider_w, ctrl_h);
        let manual_pct_rc = rect(manual_slider_rc.right + s(8), r2_y, pct_w, ctrl_h);
        let mut manual_quick_pills = [RECT::default(); 5];
        let pills_x0 = ix1 - pills_total;
        for (i, slot) in manual_quick_pills.iter_mut().enumerate() {
            *slot = rect(
                pills_x0 + (i as i32) * (pill_w + pill_gap),
                r2_y + s(1),
                pill_w,
                ctrl_h - s(2),
            );
        }

        // 4. Unified Tabbed Chart Card
        let chart_y = mode_card.bottom + card_gap;
        let chart_bottom = (h - s(12)).max(chart_y + s(210));
        let chart_card = RECT {
            left: mx,
            top: chart_y,
            right: mx + cw,
            bottom: chart_bottom,
        };

        let hdr_y = chart_card.top + s(10);
        let hdr_h = s(30);
        let tab_track_w = s(248).min(iw / 2);
        let chart_tab_track = rect(ix0, hdr_y, tab_track_w, hdr_h);
        let tp = s(3);
        let half_tw = (tab_track_w - tp * 2) / 2;
        let chart_tabs = [
            RECT {
                left: ix0 + tp,
                top: hdr_y + tp,
                right: ix0 + tp + half_tw,
                bottom: hdr_y + hdr_h - tp,
            },
            RECT {
                left: ix0 + tp + half_tw,
                top: hdr_y + tp,
                right: ix0 + tab_track_w - tp,
                bottom: hdr_y + hdr_h - tp,
            },
        ];

        let reset_w = s(96);
        let reset_curve_btn_rc = rect(ix1 - reset_w, hdr_y + s(1), reset_w, hdr_h - s(2));
        let curve_hint_rc = RECT {
            left: chart_tab_track.right + s(10),
            top: hdr_y,
            right: (reset_curve_btn_rc.left - s(10)).max(chart_tab_track.right + s(12)),
            bottom: hdr_y + hdr_h,
        };

        // 8 compact history range pills right-aligned in chart card header
        let rp_gap = s(4);
        let rp_avail = (ix1 - chart_tab_track.right - s(12)).max(s(160));
        let rp_w = ((rp_avail - rp_gap * 7) / 8).clamp(s(24), s(38));
        let rp_total = rp_w * 8 + rp_gap * 7;
        let rp_x0 = ix1 - rp_total;
        let mut range_pills = [RECT::default(); 8];
        for (i, slot) in range_pills.iter_mut().enumerate() {
            *slot = rect(
                rp_x0 + (i as i32) * (rp_w + rp_gap),
                hdr_y + s(3),
                rp_w,
                hdr_h - s(6),
            );
        }

        let chart_divider_y = hdr_y + hdr_h + s(9);
        let body_top = chart_divider_y + s(8);
        let body_bottom = (chart_card.bottom - s(10)).max(body_top + s(100));

        // Curve body: canvas + compact 5-node numeric row
        let pt_row_h = s(24);
        let curve_canvas_rc = RECT {
            left: ix0 - s(4),
            top: body_top,
            right: ix1 + s(4),
            bottom: (body_bottom - pt_row_h - s(8)).max(body_top + s(80)),
        };

        let pt_y = body_bottom - pt_row_h;
        let slot_gap = s(8);
        let slot_w = (iw - slot_gap * 4) / 5;
        let mut curve_pt_rows = [CurvePointRow {
            temp_rc: RECT::default(),
            temp_unit_rc: RECT::default(),
            speed_rc: RECT::default(),
            speed_unit_rc: RECT::default(),
        }; 5];
        for (i, slot) in curve_pt_rows.iter_mut().enumerate() {
            let sx = ix0 + (i as i32) * (slot_w + slot_gap);
            let u1 = s(18);
            let u2 = s(13);
            let inner_gap = s(4);
            let ew = ((slot_w - u1 - u2 - inner_gap * 2) / 2).max(s(28));
            let temp_rc = rect(sx, pt_y, ew, pt_row_h);
            let temp_unit_rc = rect(temp_rc.right + s(2), pt_y, u1, pt_row_h);
            let speed_rc = rect(temp_unit_rc.right + inner_gap, pt_y, ew, pt_row_h);
            let speed_unit_rc = rect(speed_rc.right + s(2), pt_y, u2, pt_row_h);
            *slot = CurvePointRow {
                temp_rc,
                temp_unit_rc,
                speed_rc,
                speed_unit_rc,
            };
        }

        let hist_canvas_rc = RECT {
            left: ix0 - s(4),
            top: body_top,
            right: ix1 + s(4),
            bottom: body_bottom,
        };

        Self {
            status_pill,
            oem_label_rc,
            oem_switch_rc,
            oem_hit_rc,
            kpi_cards,
            mode_card,
            mode_seg_track,
            mode_segs,
            preset_lbl_rc,
            preset_combo_rc,
            save_btn_rc,
            add_btn_rc,
            aux_btn_rc,
            curve_strat_lbl_rc,
            curve_strat_combo_rc,
            t_temp_lbl_rc,
            t_temp_edit_rc,
            t_hyst_lbl_rc,
            t_hyst_edit_rc,
            t_kp_lbl_rc,
            t_kp_edit_rc,
            target_strat_lbl_rc,
            target_strat_combo_rc,
            manual_slider_rc,
            manual_pct_rc,
            manual_quick_pills,
            chart_card,
            chart_tab_track,
            chart_tabs,
            reset_curve_btn_rc,
            curve_hint_rc,
            range_pills,
            chart_divider_y,
            curve_canvas_rc,
            curve_pt_rows,
            hist_canvas_rc,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32, mode: FanMode, chart_tab: ChartTab) -> Option<DashHit> {
        if pt_in_rect(self.oem_hit_rc, x, y) {
            return Some(DashHit::OemToggle);
        }
        let modes = [FanMode::Curve, FanMode::Target, FanMode::Manual];
        for (i, &r) in self.mode_segs.iter().enumerate() {
            if pt_in_rect(r, x, y) {
                return Some(DashHit::ModeSeg(modes[i]));
            }
        }
        if mode == FanMode::Manual {
            for (i, &r) in self.manual_quick_pills.iter().enumerate() {
                if pt_in_rect(r, x, y) {
                    return Some(DashHit::ManualQuick(MANUAL_QUICK_STEPS[i]));
                }
            }
        }
        let tabs = [ChartTab::Curve, ChartTab::History];
        for (i, &r) in self.chart_tabs.iter().enumerate() {
            if pt_in_rect(r, x, y) {
                return Some(DashHit::ChartTab(tabs[i]));
            }
        }
        if chart_tab == ChartTab::History {
            for (i, &r) in self.range_pills.iter().enumerate() {
                if pt_in_rect(r, x, y) {
                    return Some(DashHit::HistoryRange(i));
                }
            }
        }
        None
    }
}

pub fn paint_fan_dashboard(
    dc: HDC,
    w: i32,
    h: i32,
    dpi: i32,
    layout: &FanDashLayout,
    snap: &DashSnapshot,
) {
    let Some(mut dib) = OffscreenDib::new(dc, w, h) else {
        return;
    };
    let s = |px: i32| scale_dpi(px, dpi);
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    let card_r = f(11.0);

    dib.fill_solid(BG_PAPER);

    // --- 1. Status pill & OEM toggle switch ---
    {
        let (pill_bg, dot_col, txt_col) = if snap.hw_ok && !snap.oem_released {
            (STATUS_OK_BG, STATUS_OK_DOT, STATUS_OK_TEXT)
        } else {
            (STATUS_WARN_BG, STATUS_WARN_DOT, STATUS_WARN_TEXT)
        };
        let sp = layout.status_pill;
        let pill_h = (sp.bottom - sp.top) as f32;
        fill_rounded_rect(
            dib.pixels_mut(),
            w,
            h,
            sp.left as f32,
            sp.top as f32,
            sp.right as f32,
            sp.bottom as f32,
            pill_h * 0.5,
            pill_bg,
            255,
        );
        fill_circle(
            dib.pixels_mut(),
            w,
            h,
            (sp.left + s(12)) as f32,
            ((sp.top + sp.bottom) as f32) * 0.5,
            f(3.6),
            dot_col,
            255,
        );
        let st_rc = RECT {
            left: sp.left + s(22),
            top: sp.top,
            right: (sp.right - s(10)).max(sp.left + s(30)),
            bottom: sp.bottom,
        };
        let _ = draw_text_dwrite_px(
            dib.pixels_mut(),
            w,
            h,
            UI_FONT_FAMILY,
            f(11.5),
            600,
            &snap.hw_status,
            st_rc,
            txt_col,
            TextHAlign::Left,
        );

        let _ = draw_text_dwrite_px(
            dib.pixels_mut(),
            w,
            h,
            UI_FONT_FAMILY,
            f(11.8),
            500,
            "释放交还原厂 (0xFF)",
            layout.oem_label_rc,
            TEXT_SECONDARY,
            TextHAlign::Right,
        );
        let sw = layout.oem_switch_rc;
        draw_toggle_switch(
            dib.pixels_mut(),
            w,
            h,
            sw.left as f32,
            sw.top as f32,
            sw.right as f32,
            sw.bottom as f32,
            snap.oem_released,
            snap.hovered == Some(DashHit::OemToggle),
            ACCENT,
            ACCENT_HOVER,
            TRACK_INACTIVE,
            BG_SURFACE,
        );
    }

    // --- 2. 4 KPI Metric Cards ---
    let kpi_data = [
        (
            "CPU 温度",
            snap.cpu_text.as_str(),
            if snap.cpu_hot {
                CHART_CPU
            } else {
                TEXT_PRIMARY
            },
            f(21.0),
        ),
        (
            "GPU 温度",
            snap.gpu_text.as_str(),
            if snap.gpu_hot {
                CHART_CPU
            } else {
                TEXT_PRIMARY
            },
            f(21.0),
        ),
        (
            "当前占空比",
            snap.duty_text.as_str(),
            if snap.duty_accent {
                ACCENT
            } else {
                TEXT_PRIMARY
            },
            f(21.0),
        ),
        (
            "双风扇转速 (RPM)",
            snap.rpm_text.as_str(),
            TEXT_PRIMARY,
            f(17.5),
        ),
    ];
    for (idx, (label, val, val_col, val_px)) in kpi_data.iter().enumerate() {
        let cr = layout.kpi_cards[idx];
        draw_card(dib.pixels_mut(), w, h, cr, card_r, f(1.0));
        let lbl_rc = RECT {
            left: cr.left + s(13),
            top: cr.top + s(8),
            right: cr.right - s(10),
            bottom: cr.top + s(24),
        };
        let _ = draw_text_dwrite_px(
            dib.pixels_mut(),
            w,
            h,
            UI_FONT_FAMILY,
            f(11.0),
            500,
            label,
            lbl_rc,
            TEXT_MUTED,
            TextHAlign::Left,
        );
        let val_rc = RECT {
            left: cr.left + s(13),
            top: cr.top + s(25),
            right: cr.right - s(10),
            bottom: cr.bottom - s(7),
        };
        let _ = draw_text_dwrite_px(
            dib.pixels_mut(),
            w,
            h,
            UI_FONT_FAMILY,
            *val_px,
            700,
            val,
            val_rc,
            *val_col,
            TextHAlign::Left,
        );
    }

    // --- 3. Mode & Parameters Card ---
    draw_card(dib.pixels_mut(), w, h, layout.mode_card, card_r, f(1.0));
    paint_segmented_control(
        &mut dib,
        w,
        h,
        dpi,
        layout.mode_seg_track,
        &layout.mode_segs,
        &["自动阶梯曲线", "目标温度闭环", "手动固定转速"],
        match snap.mode {
            FanMode::Curve => 0,
            FanMode::Target => 1,
            FanMode::Manual => 2,
        },
        match snap.hovered {
            Some(DashHit::ModeSeg(FanMode::Curve)) => Some(0),
            Some(DashHit::ModeSeg(FanMode::Target)) => Some(1),
            Some(DashHit::ModeSeg(FanMode::Manual)) => Some(2),
            _ => None,
        },
    );

    match snap.mode {
        FanMode::Curve => {
            draw_field_label(&mut dib, w, h, dpi, layout.preset_lbl_rc, "预设");
            draw_field_label(&mut dib, w, h, dpi, layout.curve_strat_lbl_rc, "策略");
        }
        FanMode::Target => {
            draw_field_label(&mut dib, w, h, dpi, layout.t_temp_lbl_rc, "目标温度(°C)");
            draw_field_label(&mut dib, w, h, dpi, layout.t_hyst_lbl_rc, "回差(°C)");
            draw_field_label(&mut dib, w, h, dpi, layout.t_kp_lbl_rc, "增益 Kp");
            draw_field_label(&mut dib, w, h, dpi, layout.target_strat_lbl_rc, "策略");
        }
        FanMode::Manual => {
            let pct_txt = format!("{}%", snap.manual_speed.clamp(0, 100));
            let _ = draw_text_dwrite_px(
                dib.pixels_mut(),
                w,
                h,
                UI_FONT_FAMILY,
                f(16.0),
                700,
                &pct_txt,
                layout.manual_pct_rc,
                ACCENT,
                TextHAlign::Center,
            );
            for (i, &step) in MANUAL_QUICK_STEPS.iter().enumerate() {
                let pr = layout.manual_quick_pills[i];
                let active = snap.manual_speed == step;
                let hovered = snap.hovered == Some(DashHit::ManualQuick(step));
                let (bg, border, fg) = if active {
                    (BG_ACTIVE_PILL, ACCENT, ACCENT_SOFT_TEXT)
                } else if hovered {
                    (BG_HOVER, BORDER_STRONG, TEXT_PRIMARY)
                } else {
                    (BG_PAPER, BORDER_SUBTLE, TEXT_SECONDARY)
                };
                let r = f(6.5);
                fill_rounded_rect(
                    dib.pixels_mut(),
                    w,
                    h,
                    pr.left as f32,
                    pr.top as f32,
                    pr.right as f32,
                    pr.bottom as f32,
                    r,
                    bg,
                    255,
                );
                stroke_rounded_rect(
                    dib.pixels_mut(),
                    w,
                    h,
                    pr.left as f32,
                    pr.top as f32,
                    pr.right as f32,
                    pr.bottom as f32,
                    r,
                    f(1.0),
                    border,
                    255,
                );
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    f(11.2),
                    if active { 600 } else { 500 },
                    &format!("{step}%"),
                    pr,
                    fg,
                    TextHAlign::Center,
                );
            }
        }
    }

    // --- 4. Unified Tabbed Chart Card ---
    draw_card(dib.pixels_mut(), w, h, layout.chart_card, card_r, f(1.0));
    paint_segmented_control(
        &mut dib,
        w,
        h,
        dpi,
        layout.chart_tab_track,
        &layout.chart_tabs,
        &["5 点曲线编辑", "实时历史趋势"],
        match snap.chart_tab {
            ChartTab::Curve => 0,
            ChartTab::History => 1,
        },
        match snap.hovered {
            Some(DashHit::ChartTab(ChartTab::Curve)) => Some(0),
            Some(DashHit::ChartTab(ChartTab::History)) => Some(1),
            _ => None,
        },
    );

    match snap.chart_tab {
        ChartTab::Curve => {
            if layout.curve_hint_rc.right - layout.curve_hint_rc.left > s(80) {
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    f(11.0),
                    400,
                    "直接拖拽曲线节点可实时调整转速",
                    layout.curve_hint_rc,
                    TEXT_MUTED,
                    TextHAlign::Right,
                );
            }
            for row in &layout.curve_pt_rows {
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    f(11.0),
                    500,
                    "°C",
                    row.temp_unit_rc,
                    TEXT_MUTED,
                    TextHAlign::Left,
                );
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    f(11.0),
                    500,
                    "%",
                    row.speed_unit_rc,
                    TEXT_MUTED,
                    TextHAlign::Left,
                );
            }
        }
        ChartTab::History => {
            for (i, &lbl) in RANGE_SHORT_LABELS.iter().enumerate() {
                let pr = layout.range_pills[i];
                let active = snap.range_idx == i;
                let hovered = snap.hovered == Some(DashHit::HistoryRange(i));
                let (bg, border, fg) = if active {
                    (BG_ACTIVE_PILL, ACCENT, ACCENT_SOFT_TEXT)
                } else if hovered {
                    (BG_HOVER, BORDER_SUBTLE, TEXT_PRIMARY)
                } else {
                    (BG_SURFACE, BORDER_SUBTLE, TEXT_SECONDARY)
                };
                let r = f(6.0);
                fill_rounded_rect(
                    dib.pixels_mut(),
                    w,
                    h,
                    pr.left as f32,
                    pr.top as f32,
                    pr.right as f32,
                    pr.bottom as f32,
                    r,
                    bg,
                    255,
                );
                if active || hovered {
                    stroke_rounded_rect(
                        dib.pixels_mut(),
                        w,
                        h,
                        pr.left as f32,
                        pr.top as f32,
                        pr.right as f32,
                        pr.bottom as f32,
                        r,
                        f(1.0),
                        border,
                        255,
                    );
                }
                let _ = draw_text_dwrite_px(
                    dib.pixels_mut(),
                    w,
                    h,
                    UI_FONT_FAMILY,
                    f(11.0),
                    if active { 600 } else { 400 },
                    lbl,
                    pr,
                    fg,
                    TextHAlign::Center,
                );
            }
        }
    }

    draw_hline(
        dib.pixels_mut(),
        w,
        h,
        layout.chart_card.left + s(14),
        layout.chart_card.right - s(14),
        layout.chart_divider_y,
        1,
        DIVIDER,
        255,
    );

    dib.blit(dc);
}

fn draw_card(buf: &mut [u8], w: i32, h: i32, rc: RECT, radius: f32, border_px: f32) {
    fill_rounded_rect(
        buf,
        w,
        h,
        rc.left as f32,
        rc.top as f32,
        rc.right as f32,
        rc.bottom as f32,
        radius,
        BG_SURFACE,
        255,
    );
    stroke_rounded_rect(
        buf,
        w,
        h,
        rc.left as f32,
        rc.top as f32,
        rc.right as f32,
        rc.bottom as f32,
        radius,
        border_px,
        BORDER_SUBTLE,
        255,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_segmented_control(
    dib: &mut OffscreenDib,
    w: i32,
    h: i32,
    dpi: i32,
    track: RECT,
    segs: &[RECT],
    labels: &[&str],
    active_idx: usize,
    hover_idx: Option<usize>,
) {
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    fill_rounded_rect(
        dib.pixels_mut(),
        w,
        h,
        track.left as f32,
        track.top as f32,
        track.right as f32,
        track.bottom as f32,
        f(8.5),
        BG_SEGMENT_TRACK,
        255,
    );

    for (i, &sr) in segs.iter().enumerate() {
        let is_active = i == active_idx;
        let is_hovered = hover_idx == Some(i);
        if is_active {
            // Subtle bottom shadow + crisp pure-white elevated pill
            fill_rounded_rect(
                dib.pixels_mut(),
                w,
                h,
                sr.left as f32,
                sr.top as f32 + f(1.0),
                sr.right as f32,
                sr.bottom as f32 + f(1.0),
                f(6.5),
                SHADOW_TINT,
                16,
            );
            fill_rounded_rect(
                dib.pixels_mut(),
                w,
                h,
                sr.left as f32,
                sr.top as f32,
                sr.right as f32,
                sr.bottom as f32,
                f(6.5),
                BG_SURFACE,
                255,
            );
            stroke_rounded_rect(
                dib.pixels_mut(),
                w,
                h,
                sr.left as f32,
                sr.top as f32,
                sr.right as f32,
                sr.bottom as f32,
                f(6.5),
                f(1.0),
                BORDER_SUBTLE,
                255,
            );
        } else if is_hovered {
            fill_rounded_rect(
                dib.pixels_mut(),
                w,
                h,
                sr.left as f32,
                sr.top as f32,
                sr.right as f32,
                sr.bottom as f32,
                f(6.5),
                BG_HOVER,
                180,
            );
        }
        let col = if is_active {
            ACCENT_SOFT_TEXT
        } else if is_hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };
        let weight = if is_active { 600 } else { 500 };
        let _ = draw_text_dwrite_px(
            dib.pixels_mut(),
            w,
            h,
            UI_FONT_FAMILY,
            f(12.2),
            weight,
            labels.get(i).copied().unwrap_or(""),
            sr,
            col,
            TextHAlign::Center,
        );
    }
}

fn draw_field_label(dib: &mut OffscreenDib, w: i32, h: i32, dpi: i32, rc: RECT, text: &str) {
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    let _ = draw_text_dwrite_px(
        dib.pixels_mut(),
        w,
        h,
        UI_FONT_FAMILY,
        f(11.8),
        500,
        text,
        rc,
        TEXT_SECONDARY,
        TextHAlign::Right,
    );
}

#[inline]
const fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

#[inline]
const fn pt_in_rect(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}
