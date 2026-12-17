//! Modern zero-scroll Warm Paper & Terracotta card-grid layout, hit-testing, and 32-bit
//! anti-aliased DirectWrite rendering for the Options -> General Settings tab.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::config::TemperatureUnit;
use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px};
use crate::ui::dialogs::modern_controls::OffscreenDib;
use crate::ui::surface_draw::{draw_hline, fill_rounded_rect, stroke_rounded_rect};
use crate::ui::theme::{
    ACCENT, ACCENT_SOFT_TEXT, BG_ACTIVE_PILL, BG_HOVER, BG_PAPER, BG_SEGMENT_TRACK, BG_SURFACE,
    BORDER_SUBTLE, DIVIDER, SHADOW_TINT, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY, UI_FONT_FAMILY,
};
use crate::win32::scale_dpi;

pub const INTERVAL_PRESETS: [u32; 3] = [500, 1000, 2000];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneralHit {
    TempUnit(TemperatureUnit),
    CpuByPdh(bool),
    IntervalPreset(u32),
}

pub struct GeneralDashSnapshot {
    pub temp_unit: TemperatureUnit,
    pub cpu_by_pdh: bool,
    pub refresh_interval_ms: u32,
    pub hovered: Option<GeneralHit>,
}

#[derive(Clone, Copy)]
pub struct AlertRowLayout {
    pub row_y: i32,
    pub check_rc: RECT,
    pub edit_rc: RECT,
    pub unit_rc: RECT,
}

pub struct GeneralDashLayout {
    pub card_app: RECT,
    pub card_alerts: RECT,
    pub card_hardware: RECT,
    pub card_network: RECT,

    // Card 1: Application & Autostart
    pub app_divider_y: i32,
    pub open_cfg_btn: RECT,
    pub check_update_btn: RECT,
    pub auto_run_chk: RECT,
    pub reset_auto_run_btn: RECT,
    pub show_tray_chk: RECT,
    pub lang_lbl: RECT,
    pub lang_combo: RECT,
    pub data_dir_hint: RECT,

    // Card 2: Alert Notification Threshold Table (6 perfectly aligned rows)
    pub alerts_divider_y: i32,
    pub alerts_sub_rc: RECT,
    pub alert_rows: [AlertRowLayout; 6],

    // Card 3: Hardware Sensors & Sampling
    pub hw_divider_y: i32,
    pub hw_caption_rc: RECT,
    pub cpu_chk: RECT,
    pub gpu_chk: RECT,
    pub hdd_chk: RECT,
    pub mbd_chk: RECT,
    pub hw_div1_y: i32,
    pub temp_unit_lbl: RECT,
    pub temp_seg_track: RECT,
    pub temp_segs: [RECT; 2],
    pub hw_div2_y: i32,
    pub cpu_mode_lbl: RECT,
    pub cpu_seg_track: RECT,
    pub cpu_segs: [RECT; 2],
    pub hw_note_rc: RECT,

    // Card 4: Network & Refresh Rate
    pub net_divider_y: i32,
    pub select_conn_btn: RECT,
    pub interval_lbl: RECT,
    pub interval_edit: RECT,
    pub interval_ms_lbl: RECT,
    pub interval_pills: [RECT; 3],
    pub restore_interval_btn: RECT,
    pub show_all_conn_chk: RECT,
    pub interval_hint_rc: RECT,
}

impl GeneralDashLayout {
    pub fn compute(w: i32, _h: i32, dpi: i32) -> Self {
        let s = |px: i32| scale_dpi(px, dpi);
        let mx = s(18);
        let top_y = s(10);
        let cw = (w - mx * 2).max(s(560));
        let card_gap = s(10);
        let pad = s(14);
        let col_gap = s(10);
        let btn_h = s(26);
        let edit_h = s(23);
        let combo_h = s(24);
        let chk_h = s(22);
        let edit_off = (btn_h - edit_h) / 2;
        let combo_off = (btn_h - combo_h) / 2;
        let chk_off = (btn_h - chk_h) / 2;

        // --- Card 1: Application & Autostart (full width) ---
        let c1_h = s(118);
        let card_app = rect(mx, top_y, cw, c1_h);
        let c1_x0 = card_app.left + pad;
        let c1_x1 = card_app.right - pad;
        let app_divider_y = card_app.top + s(36);

        let check_update_btn = rect(c1_x1 - s(80), card_app.top + s(6), s(80), s(24));
        let open_cfg_btn = rect(
            check_update_btn.left - s(6) - s(96),
            card_app.top + s(6),
            s(96),
            s(24),
        );

        let a_r1 = app_divider_y + s(9);
        let show_tray_chk = rect(c1_x1 - s(132), a_r1 + chk_off, s(132), chk_h);
        let reset_auto_run_btn = rect(show_tray_chk.left - s(14) - s(76), a_r1, s(76), btn_h);
        let auto_run_chk = RECT {
            left: c1_x0,
            top: a_r1 + chk_off,
            right: (reset_auto_run_btn.left - s(8)).max(c1_x0 + s(200)),
            bottom: a_r1 + chk_off + chk_h,
        };

        let a_r2 = a_r1 + s(34);
        let lang_lbl = rect(c1_x0, a_r2, s(54), btn_h);
        let lang_combo = rect(lang_lbl.right + s(4), a_r2 + combo_off, s(148), combo_h);
        let data_dir_hint = RECT {
            left: lang_combo.right + s(16),
            top: a_r2,
            right: c1_x1.max(lang_combo.right + s(80)),
            bottom: a_r2 + btn_h,
        };

        // --- Middle Row: 2 Side-by-Side Cards ---
        let mid_y = card_app.bottom + card_gap;
        let mid_h = s(244);
        let col_w = (cw - col_gap) / 2;
        let card_alerts = rect(mx, mid_y, col_w, mid_h);
        let card_hardware = rect(mx + col_w + col_gap, mid_y, cw - col_w - col_gap, mid_h);

        // Card 2: Alert Notification Threshold Table (6 rows, strict pixel alignment)
        let al_x0 = card_alerts.left + pad;
        let al_x1 = card_alerts.right - pad;
        let alerts_divider_y = card_alerts.top + s(34);
        let alerts_sub_rc = RECT {
            left: al_x0 + s(94),
            top: card_alerts.top + s(4),
            right: al_x1,
            bottom: alerts_divider_y,
        };

        let unit_w = s(50);
        let edit_w = s(54);
        let unit_x = al_x1 - unit_w;
        let edit_x = unit_x - s(6) - edit_w;
        let row_h = s(32);
        let row_start = alerts_divider_y + s(7);
        let mut alert_rows = [AlertRowLayout {
            row_y: 0,
            check_rc: RECT::default(),
            edit_rc: RECT::default(),
            unit_rc: RECT::default(),
        }; 6];
        for (i, slot) in alert_rows.iter_mut().enumerate() {
            let ry = row_start + (i as i32) * row_h;
            let row_chk_y = ry + (row_h - chk_h) / 2;
            let row_edit_y = ry + (row_h - edit_h) / 2;
            let row_unit_y = if i == 0 {
                ry + (row_h - combo_h) / 2
            } else {
                ry
            };
            let row_unit_h = if i == 0 { combo_h } else { row_h };
            *slot = AlertRowLayout {
                row_y: ry,
                check_rc: RECT {
                    left: al_x0,
                    top: row_chk_y,
                    right: (edit_x - s(8)).max(al_x0 + s(100)),
                    bottom: row_chk_y + chk_h,
                },
                edit_rc: rect(edit_x, row_edit_y, edit_w, edit_h),
                unit_rc: rect(unit_x, row_unit_y, unit_w, row_unit_h),
            };
        }

        // Card 3: Hardware Sensors & Sampling
        let h_x0 = card_hardware.left + pad;
        let h_x1 = card_hardware.right - pad;
        let h_iw = (h_x1 - h_x0).max(s(220));
        let h_half = (h_iw - s(8)) / 2;
        let hw_divider_y = card_hardware.top + s(34);

        let hw_caption_rc = rect(h_x0, hw_divider_y + s(7), h_iw, s(18));
        let hw_r1 = hw_caption_rc.bottom + s(6);
        let cpu_chk = rect(h_x0, hw_r1, h_half, chk_h);
        let gpu_chk = rect(h_x0 + h_half + s(8), hw_r1, h_iw - h_half - s(8), chk_h);
        let hw_r2 = hw_r1 + s(27);
        let hdd_chk = rect(h_x0, hw_r2, h_half, chk_h);
        let mbd_chk = rect(h_x0 + h_half + s(8), hw_r2, h_iw - h_half - s(8), chk_h);

        let hw_div1_y = hw_r2 + s(30);
        let seg_w = s(172).min((h_iw - s(66)).max(s(124)));
        let temp_y = hw_div1_y + s(11);
        let temp_unit_lbl = rect(h_x0, temp_y, s(60), btn_h);
        let temp_seg_track = rect(h_x1 - seg_w, temp_y, seg_w, btn_h);
        let temp_segs = split_two_segments(temp_seg_track, s(2));

        let hw_div2_y = temp_y + btn_h + s(11);
        let cpu_y = hw_div2_y + s(11);
        let cpu_mode_lbl = rect(h_x0, cpu_y, s(60), btn_h);
        let cpu_seg_track = rect(h_x1 - seg_w, cpu_y, seg_w, btn_h);
        let cpu_segs = split_two_segments(cpu_seg_track, s(2));

        let hw_note_rc = RECT {
            left: h_x0,
            top: cpu_y + btn_h + s(7),
            right: h_x1,
            bottom: card_hardware.bottom - s(6),
        };

        // --- Card 4: Network & Refresh Rate (full width) ---
        let c4_y = card_alerts.bottom + card_gap;
        let c4_h = s(112);
        let card_network = rect(mx, c4_y, cw, c4_h);
        let n_x0 = card_network.left + pad;
        let n_x1 = card_network.right - pad;
        let net_divider_y = card_network.top + s(36);

        let select_conn_btn = rect(n_x1 - s(116), card_network.top + s(6), s(116), s(24));

        let n_r1 = net_divider_y + s(9);
        let interval_lbl = rect(n_x0, n_r1, s(56), btn_h);
        let interval_edit = rect(interval_lbl.right + s(4), n_r1 + edit_off, s(62), edit_h);
        let interval_ms_lbl = rect(interval_edit.right + s(5), n_r1, s(24), btn_h);

        let restore_interval_btn = rect(n_x1 - s(76), n_r1, s(76), btn_h);
        let pill_w = s(56);
        let pill_gap = s(6);
        let pill_y = n_r1 + (btn_h - s(22)) / 2;
        let pills_x0 = interval_ms_lbl.right + s(14);
        let mut interval_pills = [RECT::default(); 3];
        for (i, slot) in interval_pills.iter_mut().enumerate() {
            *slot = rect(
                pills_x0 + (i as i32) * (pill_w + pill_gap),
                pill_y,
                pill_w,
                s(22),
            );
        }

        let n_r2 = n_r1 + s(34);
        let interval_hint_rc = rect(n_x1 - s(200), n_r2, s(200), chk_h);
        let show_all_conn_chk = RECT {
            left: n_x0,
            top: n_r2,
            right: (interval_hint_rc.left - s(10)).max(n_x0 + s(240)),
            bottom: n_r2 + chk_h,
        };

        Self {
            card_app,
            card_alerts,
            card_hardware,
            card_network,
            app_divider_y,
            open_cfg_btn,
            check_update_btn,
            auto_run_chk,
            reset_auto_run_btn,
            show_tray_chk,
            lang_lbl,
            lang_combo,
            data_dir_hint,
            alerts_divider_y,
            alerts_sub_rc,
            alert_rows,
            hw_divider_y,
            hw_caption_rc,
            cpu_chk,
            gpu_chk,
            hdd_chk,
            mbd_chk,
            hw_div1_y,
            temp_unit_lbl,
            temp_seg_track,
            temp_segs,
            hw_div2_y,
            cpu_mode_lbl,
            cpu_seg_track,
            cpu_segs,
            hw_note_rc,
            net_divider_y,
            select_conn_btn,
            interval_lbl,
            interval_edit,
            interval_ms_lbl,
            interval_pills,
            restore_interval_btn,
            show_all_conn_chk,
            interval_hint_rc,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32) -> Option<GeneralHit> {
        if pt_in_rect(&self.temp_segs[0], x, y) {
            return Some(GeneralHit::TempUnit(TemperatureUnit::Celsius));
        }
        if pt_in_rect(&self.temp_segs[1], x, y) {
            return Some(GeneralHit::TempUnit(TemperatureUnit::Fahrenheit));
        }
        if pt_in_rect(&self.cpu_segs[0], x, y) {
            return Some(GeneralHit::CpuByPdh(false));
        }
        if pt_in_rect(&self.cpu_segs[1], x, y) {
            return Some(GeneralHit::CpuByPdh(true));
        }
        for (i, r) in self.interval_pills.iter().enumerate() {
            if pt_in_rect(r, x, y) {
                return Some(GeneralHit::IntervalPreset(INTERVAL_PRESETS[i]));
            }
        }
        None
    }
}

pub fn paint_general_dashboard(
    hdc: HDC,
    w: i32,
    h: i32,
    dpi: i32,
    l: &GeneralDashLayout,
    snap: &GeneralDashSnapshot,
) {
    let Some(mut dib) = OffscreenDib::new(hdc, w, h) else {
        return;
    };
    let s = |px: i32| scale_dpi(px, dpi);
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    let card_r = f(10.0);

    dib.fill_solid(BG_PAPER);
    let buf = dib.pixels_mut();

    // 1. Card surfaces
    for c in [
        &l.card_app,
        &l.card_alerts,
        &l.card_hardware,
        &l.card_network,
    ] {
        draw_card_surface(buf, w, h, c, card_r, f(1.0));
    }

    // 2. Card headers & dividers
    draw_card_header(
        buf,
        w,
        h,
        &l.card_app,
        l.app_divider_y,
        "应用与开机自启",
        dpi,
    );
    draw_card_header(
        buf,
        w,
        h,
        &l.card_alerts,
        l.alerts_divider_y,
        "告警通知阈值",
        dpi,
    );
    draw_card_header(
        buf,
        w,
        h,
        &l.card_hardware,
        l.hw_divider_y,
        "硬件监控",
        dpi,
    );
    draw_card_header(
        buf,
        w,
        h,
        &l.card_network,
        l.net_divider_y,
        "网络与采样频率",
        dpi,
    );

    // Card 1: muted config location hint
    let _ = draw_text_dwrite_px(
        buf,
        w,
        h,
        UI_FONT_FAMILY,
        f(11.0),
        400,
        "配置保存在程序目录 · 风扇配置位于 %LOCALAPPDATA%\\FanController",
        l.data_dir_hint,
        TEXT_MUTED,
        TextHAlign::Right,
    );

    // Card 2: Alert table subtitle, subtle row dividers, and aligned unit labels
    let _ = draw_text_dwrite_px(
        buf,
        w,
        h,
        UI_FONT_FAMILY,
        f(10.8),
        400,
        "超过阈值时系统托盘提醒",
        l.alerts_sub_rc,
        TEXT_MUTED,
        TextHAlign::Right,
    );
    let unit_texts = ["", "%", "°C", "°C", "°C", "°C"];
    for (i, row) in l.alert_rows.iter().enumerate() {
        if i > 0 {
            draw_hline(
                buf,
                w,
                h,
                l.card_alerts.left + s(14),
                l.card_alerts.right - s(14),
                row.row_y,
                1,
                DIVIDER,
                130,
            );
        }
        if !unit_texts[i].is_empty() {
            let _ = draw_text_dwrite_px(
                buf,
                w,
                h,
                UI_FONT_FAMILY,
                f(11.5),
                400,
                unit_texts[i],
                row.unit_rc,
                TEXT_MUTED,
                TextHAlign::Left,
            );
        }
    }

    // Card 3: Hardware caption, inner dividers, segmented controls, and footer note
    let _ = draw_text_dwrite_px(
        buf,
        w,
        h,
        UI_FONT_FAMILY,
        f(11.0),
        400,
        "任务栏显示或告警时启用以下温度传感器：",
        l.hw_caption_rc,
        TEXT_MUTED,
        TextHAlign::Left,
    );
    for dy in [l.hw_div1_y, l.hw_div2_y] {
        draw_hline(
            buf,
            w,
            h,
            l.card_hardware.left + s(14),
            l.card_hardware.right - s(14),
            dy,
            1,
            DIVIDER,
            210,
        );
    }
    draw_two_segment(
        buf,
        w,
        h,
        &l.temp_seg_track,
        &l.temp_segs,
        ["摄氏度 °C", "华氏度 °F"],
        usize::from(snap.temp_unit == TemperatureUnit::Fahrenheit),
        match snap.hovered {
            Some(GeneralHit::TempUnit(TemperatureUnit::Celsius)) => Some(0),
            Some(GeneralHit::TempUnit(TemperatureUnit::Fahrenheit)) => Some(1),
            _ => None,
        },
        dpi,
    );
    draw_two_segment(
        buf,
        w,
        h,
        &l.cpu_seg_track,
        &l.cpu_segs,
        ["内核时间", "PDH 计数器"],
        usize::from(snap.cpu_by_pdh),
        match snap.hovered {
            Some(GeneralHit::CpuByPdh(false)) => Some(0),
            Some(GeneralHit::CpuByPdh(true)) => Some(1),
            _ => None,
        },
        dpi,
    );
    let _ = draw_text_dwrite_px(
        buf,
        w,
        h,
        UI_FONT_FAMILY,
        f(10.5),
        400,
        "注：风扇温控始终通过 PawnIO EC 与 NVML/D3DKMT 独立采集",
        l.hw_note_rc,
        TEXT_MUTED,
        TextHAlign::Left,
    );

    // Card 4: Interval quick preset pills & range hint
    for (i, pr) in l.interval_pills.iter().enumerate() {
        let ms = INTERVAL_PRESETS[i];
        let active = snap.refresh_interval_ms == ms;
        let hovered = snap.hovered == Some(GeneralHit::IntervalPreset(ms));
        let bg = if active {
            BG_ACTIVE_PILL
        } else if hovered {
            BG_HOVER
        } else {
            BG_PAPER
        };
        let border = if active || hovered {
            ACCENT
        } else {
            BORDER_SUBTLE
        };
        let fg = if active {
            ACCENT_SOFT_TEXT
        } else {
            TEXT_SECONDARY
        };
        fill_rounded_rect(
            buf,
            w,
            h,
            pr.left as f32,
            pr.top as f32,
            pr.right as f32,
            pr.bottom as f32,
            f(6.0),
            bg,
            255,
        );
        stroke_rounded_rect(
            buf,
            w,
            h,
            pr.left as f32,
            pr.top as f32,
            pr.right as f32,
            pr.bottom as f32,
            f(6.0),
            f(1.0),
            border,
            if active { 200 } else { 255 },
        );
        let text = format!("{ms}ms");
        let _ = draw_text_dwrite_px(
            buf,
            w,
            h,
            UI_FONT_FAMILY,
            f(11.0),
            if active { 600 } else { 500 },
            &text,
            *pr,
            fg,
            TextHAlign::Center,
        );
    }
    let _ = draw_text_dwrite_px(
        buf,
        w,
        h,
        UI_FONT_FAMILY,
        f(10.8),
        400,
        "范围 200 – 30000 ms，建议 1000 ms",
        l.interval_hint_rc,
        TEXT_MUTED,
        TextHAlign::Right,
    );

    // Field labels
    let labels = [
        (&l.lang_lbl, "界面语言", TextHAlign::Left, TEXT_SECONDARY),
        (
            &l.temp_unit_lbl,
            "温度单位",
            TextHAlign::Left,
            TEXT_SECONDARY,
        ),
        (
            &l.cpu_mode_lbl,
            "CPU 采样",
            TextHAlign::Left,
            TEXT_SECONDARY,
        ),
        (
            &l.interval_lbl,
            "刷新间隔",
            TextHAlign::Left,
            TEXT_SECONDARY,
        ),
        (&l.interval_ms_lbl, "ms", TextHAlign::Left, TEXT_MUTED),
    ];
    for (rc, text, align, col) in labels {
        let _ = draw_text_dwrite_px(
            buf,
            w,
            h,
            UI_FONT_FAMILY,
            f(11.8),
            400,
            text,
            *rc,
            col,
            align,
        );
    }

    dib.blit(hdc);
}

fn draw_card_surface(buf: &mut [u8], w: i32, h: i32, r: &RECT, radius: f32, border_t: f32) {
    fill_rounded_rect(
        buf,
        w,
        h,
        r.left as f32,
        r.top as f32 + 1.5,
        r.right as f32,
        r.bottom as f32 + 1.5,
        radius,
        SHADOW_TINT,
        12,
    );
    fill_rounded_rect(
        buf,
        w,
        h,
        r.left as f32,
        r.top as f32,
        r.right as f32,
        r.bottom as f32,
        radius,
        BG_SURFACE,
        255,
    );
    stroke_rounded_rect(
        buf,
        w,
        h,
        r.left as f32,
        r.top as f32,
        r.right as f32,
        r.bottom as f32,
        radius,
        border_t,
        BORDER_SUBTLE,
        255,
    );
}

fn draw_card_header(
    buf: &mut [u8],
    w: i32,
    h: i32,
    card: &RECT,
    divider_y: i32,
    title: &str,
    dpi: i32,
) {
    let s = |px: i32| scale_dpi(px, dpi);
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    let tr = RECT {
        left: card.left + s(14),
        top: card.top + s(4),
        right: card.right - s(14),
        bottom: divider_y,
    };
    let _ = draw_text_dwrite_px(
        buf,
        w,
        h,
        UI_FONT_FAMILY,
        f(12.8),
        600,
        title,
        tr,
        TEXT_PRIMARY,
        TextHAlign::Left,
    );
    draw_hline(
        buf,
        w,
        h,
        card.left + s(14),
        card.right - s(14),
        divider_y,
        1,
        DIVIDER,
        255,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_two_segment(
    buf: &mut [u8],
    w: i32,
    h: i32,
    track: &RECT,
    segs: &[RECT; 2],
    labels: [&str; 2],
    active: usize,
    hovered: Option<usize>,
    dpi: i32,
) {
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    fill_rounded_rect(
        buf,
        w,
        h,
        track.left as f32,
        track.top as f32,
        track.right as f32,
        track.bottom as f32,
        f(7.0),
        BG_SEGMENT_TRACK,
        255,
    );
    for (i, sr) in segs.iter().enumerate() {
        let is_active = i == active;
        let is_hover = hovered == Some(i);
        if is_active {
            fill_rounded_rect(
                buf,
                w,
                h,
                sr.left as f32,
                sr.top as f32 + 0.8,
                sr.right as f32,
                sr.bottom as f32 + 0.8,
                f(5.5),
                SHADOW_TINT,
                16,
            );
            fill_rounded_rect(
                buf,
                w,
                h,
                sr.left as f32,
                sr.top as f32,
                sr.right as f32,
                sr.bottom as f32,
                f(5.5),
                BG_SURFACE,
                255,
            );
            stroke_rounded_rect(
                buf,
                w,
                h,
                sr.left as f32,
                sr.top as f32,
                sr.right as f32,
                sr.bottom as f32,
                f(5.5),
                f(1.0),
                BORDER_SUBTLE,
                255,
            );
        } else if is_hover {
            fill_rounded_rect(
                buf,
                w,
                h,
                sr.left as f32,
                sr.top as f32,
                sr.right as f32,
                sr.bottom as f32,
                f(5.5),
                BG_HOVER,
                180,
            );
        }
        let col = if is_active {
            ACCENT_SOFT_TEXT
        } else {
            TEXT_SECONDARY
        };
        let _ = draw_text_dwrite_px(
            buf,
            w,
            h,
            UI_FONT_FAMILY,
            f(11.3),
            if is_active { 600 } else { 500 },
            labels[i],
            *sr,
            col,
            TextHAlign::Center,
        );
    }
}

fn split_two_segments(track: RECT, pad: i32) -> [RECT; 2] {
    let inner_w = (track.right - track.left - pad * 2).max(20);
    let half = inner_w / 2;
    [
        RECT {
            left: track.left + pad,
            top: track.top + pad,
            right: track.left + pad + half,
            bottom: track.bottom - pad,
        },
        RECT {
            left: track.left + pad + half,
            top: track.top + pad,
            right: track.right - pad,
            bottom: track.bottom - pad,
        },
    ]
}

const fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

const fn pt_in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_dashboard_alert_table_is_aligned_and_fits_viewport() {
        let l = GeneralDashLayout::compute(700, 520, 96);
        assert!(l.card_app.bottom < l.card_alerts.top);
        assert!(l.card_alerts.right < l.card_hardware.left);
        assert!(l.card_alerts.bottom < l.card_network.top);
        assert!(l.card_network.bottom <= 515);

        // Every alert table row shares the exact same edit/unit column alignment
        let edit_left = l.alert_rows[0].edit_rc.left;
        let unit_left = l.alert_rows[0].unit_rc.left;
        for (i, row) in l.alert_rows.iter().enumerate() {
            assert_eq!(row.edit_rc.left, edit_left);
            assert_eq!(row.unit_rc.left, unit_left);
            assert!(row.check_rc.right < row.edit_rc.left);
            assert!(row.edit_rc.right < row.unit_rc.left);
            assert!(row.unit_rc.right <= l.card_alerts.right - 10);
            if i > 0 {
                assert!(row.row_y > l.alert_rows[i - 1].row_y);
            }
        }
        assert!(l.alert_rows[5].edit_rc.bottom < l.card_alerts.bottom);

        // Hit-test segmented pills and interval chips
        let fx = (l.temp_segs[1].left + l.temp_segs[1].right) / 2;
        let fy = (l.temp_segs[1].top + l.temp_segs[1].bottom) / 2;
        assert_eq!(
            l.hit_test(fx, fy),
            Some(GeneralHit::TempUnit(TemperatureUnit::Fahrenheit))
        );
        let px = (l.interval_pills[1].left + l.interval_pills[1].right) / 2;
        let py = (l.interval_pills[1].top + l.interval_pills[1].bottom) / 2;
        assert_eq!(l.hit_test(px, py), Some(GeneralHit::IntervalPreset(1000)));
    }
}
