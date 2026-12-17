//! Modern zero-scroll Warm Paper & Terracotta card-grid layout, hit-testing, and 32-bit
//! anti-aliased DirectWrite rendering for the Options -> Taskbar Settings tab.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::HDC;

use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px};
use crate::ui::dialogs::modern_controls::OffscreenDib;
use crate::ui::surface_draw::{draw_hline, fill_rounded_rect, stroke_rounded_rect};
use crate::ui::theme::{
    ACCENT, ACCENT_SOFT_TEXT, BG_ACTIVE_PILL, BG_HOVER, BG_PAPER, BG_SEGMENT_TRACK, BG_SURFACE,
    BORDER_STRONG, BORDER_SUBTLE, DIVIDER, SHADOW_TINT, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
    UI_FONT_FAMILY, split_colorref,
};
use crate::win32::scale_dpi;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarHit {
    Preset(usize),
    TextColor,
    BackColor,
    GraphColor,
    UnitByte(bool),
    GraphPlot(bool),
}

pub struct TaskbarDashSnapshot {
    pub text_color: u32,
    pub back_color: u32,
    pub graph_color: u32,
    pub transparent_bg: bool,
    pub unit_byte: bool,
    pub cm_graph_type: bool,
    pub active_preset: Option<usize>,
    pub hovered: Option<TaskbarHit>,
    pub preview_font: String,
}

pub struct TaskbarDashLayout {
    pub card_appearance: RECT,
    pub card_display: RECT,
    pub card_unit_graph: RECT,
    pub card_position: RECT,

    // Card 1: Appearance, Font & Colors
    pub preview_pill: RECT,
    pub preset_pills: [RECT; 4],
    pub app_divider_y: i32,
    pub font_lbl: RECT,
    pub font_edit: RECT,
    pub size_lbl: RECT,
    pub size_edit: RECT,
    pub font_btn: RECT,
    pub order_btn: RECT,
    pub disp_text_btn: RECT,
    pub text_color_pill: RECT,
    pub back_color_pill: RECT,
    pub specify_color_chk: RECT,
    pub transparent_chk: RECT,
    pub auto_adapt_chk: RECT,
    pub auto_bg_chk: RECT,
    pub adapt_btn: RECT,

    // Card 2: Display & Layout
    pub disp_divider_y: i32,
    pub short_mode_chk: RECT,
    pub right_align_chk: RECT,
    pub horiz_chk: RECT,
    pub space_unit_chk: RECT,
    pub tooltip_chk: RECT,
    pub mem_lbl: RECT,
    pub mem_combo: RECT,
    pub digits_lbl: RECT,
    pub digits_combo: RECT,
    pub item_space_lbl: RECT,
    pub item_space_edit: RECT,
    pub item_space_px: RECT,
    pub vmargin_lbl: RECT,
    pub vmargin_edit: RECT,
    pub vmargin_px: RECT,

    // Card 3: Unit & Usage Graph
    pub ug_divider_y: i32,
    pub ug_mid_divider_y: i32,
    pub unit_seg_track: RECT,
    pub unit_segs: [RECT; 2],
    pub unit_combo: RECT,
    pub hide_unit_chk: RECT,
    pub hide_pct_chk: RECT,
    pub status_bar_chk: RECT,
    pub dashed_box_chk: RECT,
    pub net_graph_chk: RECT,
    pub max_val_lbl: RECT,
    pub max_val_edit: RECT,
    pub max_val_unit_combo: RECT,
    pub graph_color_pill: RECT,
    pub graph_follow_sys_chk: RECT,
    pub graph_seg_track: RECT,
    pub graph_segs: [RECT; 2],

    // Card 4: Position & Interaction
    pub pos_divider_y: i32,
    pub win11_btn: RECT,
    pub monitor_lbl: RECT,
    pub monitor_combo: RECT,
    pub on_left_chk: RECT,
    pub dblclk_lbl: RECT,
    pub dblclk_combo: RECT,
    pub exe_lbl: RECT,
    pub exe_edit: RECT,
    pub browse_btn: RECT,
}

impl TaskbarDashLayout {
    pub fn compute(w: i32, _h: i32, dpi: i32) -> Self {
        let s = |px: i32| scale_dpi(px, dpi);
        let mx = s(18);
        let top_y = s(10);
        let cw = (w - mx * 2).max(s(560));
        let card_gap = s(10);
        let pad = s(14);
        let col_gap = s(10);

        // --- Card 1: Appearance & Colors (full width) ---
        let c1_h = s(150);
        let card_appearance = rect(mx, top_y, cw, c1_h);
        let c1_x0 = card_appearance.left + pad;
        let c1_x1 = card_appearance.right - pad;
        let c1_iw = (c1_x1 - c1_x0).max(s(460));
        let app_divider_y = card_appearance.top + s(38);

        let pill_h = s(22);
        let pill_y = card_appearance.top + s(8);
        let preset_w = s(48);
        let preset_gap = s(5);
        let presets_total = preset_w * 4 + preset_gap * 3;
        let presets_x0 = c1_x1 - presets_total;
        let mut preset_pills = [RECT::default(); 4];
        for (i, slot) in preset_pills.iter_mut().enumerate() {
            *slot = rect(
                presets_x0 + (i as i32) * (preset_w + preset_gap),
                pill_y,
                preset_w,
                pill_h,
            );
        }

        let preview_left = c1_x0 + s(88);
        let preview_max_w = (presets_x0 - preview_left - s(12)).max(s(120));
        let preview_w = preview_max_w.min(s(210));
        let preview_pill = rect(preview_left, pill_y, preview_w, pill_h);

        let r1_y = app_divider_y + s(9);
        let btn_h = s(26);
        let edit_h = s(24);
        let edit_off = (btn_h - edit_h) / 2;

        let disp_text_btn = rect(c1_x1 - s(80), r1_y, s(80), btn_h);
        let order_btn = rect(disp_text_btn.left - s(6) - s(108), r1_y, s(108), btn_h);

        let font_lbl = rect(c1_x0, r1_y, s(28), btn_h);
        let font_edit_w = ((order_btn.left - font_lbl.right - s(170)).clamp(s(92), s(148)))
            .min(c1_iw / 3);
        let font_edit = rect(font_lbl.right + s(4), r1_y + edit_off, font_edit_w, edit_h);
        let size_lbl = rect(font_edit.right + s(10), r1_y, s(28), btn_h);
        let size_edit = rect(size_lbl.right + s(4), r1_y + edit_off, s(38), edit_h);
        let font_btn = rect(size_edit.right + s(6), r1_y, s(76), btn_h);

        let r2_y = r1_y + s(34);
        let chk_h = s(22);
        let chk_off = (btn_h - chk_h) / 2;
        let text_color_pill = rect(c1_x0, r2_y, s(104), btn_h);
        let back_color_pill = rect(text_color_pill.right + s(8), r2_y, s(104), btn_h);
        let specify_color_chk = rect(back_color_pill.right + s(14), r2_y + chk_off, s(152), chk_h);
        let transparent_chk = RECT {
            left: specify_color_chk.right + s(8),
            top: r2_y + chk_off,
            right: c1_x1.max(specify_color_chk.right + s(90)),
            bottom: r2_y + chk_off + chk_h,
        };

        let r3_y = r2_y + s(33);
        let adapt_btn = rect(c1_x1 - s(92), r3_y, s(92), btn_h);
        let auto_adapt_chk = rect(c1_x0, r3_y + chk_off, s(212), chk_h);
        let auto_bg_chk = RECT {
            left: auto_adapt_chk.right + s(10),
            top: r3_y + chk_off,
            right: (adapt_btn.left - s(8)).max(auto_adapt_chk.right + s(110)),
            bottom: r3_y + chk_off + chk_h,
        };

        // --- Middle Row: 2 Equal Side-by-Side Cards ---
        let mid_y = card_appearance.bottom + card_gap;
        let mid_h = s(202);
        let col_w = (cw - col_gap) / 2;
        let card_display = rect(mx, mid_y, col_w, mid_h);
        let card_unit_graph = rect(mx + col_w + col_gap, mid_y, cw - col_w - col_gap, mid_h);

        // Card 2: Display & Layout
        let d_x0 = card_display.left + pad;
        let d_x1 = card_display.right - pad;
        let d_iw = (d_x1 - d_x0).max(s(220));
        let d_half = (d_iw - s(6)) / 2;
        let disp_divider_y = card_display.top + s(34);

        let d_r1 = disp_divider_y + s(8);
        let short_mode_chk = rect(d_x0, d_r1, d_half, chk_h);
        let right_align_chk = rect(d_x0 + d_half + s(6), d_r1, d_iw - d_half - s(6), chk_h);

        let d_r2 = d_r1 + s(26);
        let horiz_chk = rect(d_x0, d_r2, d_half, chk_h);
        let space_unit_chk = rect(d_x0 + d_half + s(6), d_r2, d_iw - d_half - s(6), chk_h);

        let d_r3 = d_r2 + s(26);
        let tooltip_chk = rect(d_x0, d_r3, d_iw, chk_h);

        let d_r4 = d_r3 + s(29);
        let combo_h = s(24);
        let combo_off = (btn_h - combo_h) / 2;
        let digits_combo = rect(d_x1 - s(46), d_r4 + combo_off, s(46), combo_h);
        let digits_lbl = rect(digits_combo.left - s(4) - s(52), d_r4, s(52), btn_h);
        let mem_lbl = rect(d_x0, d_r4, s(52), btn_h);
        let mem_combo = RECT {
            left: mem_lbl.right + s(4),
            top: d_r4 + combo_off,
            right: (digits_lbl.left - s(8)).max(mem_lbl.right + s(72)),
            bottom: d_r4 + combo_off + combo_h,
        };

        let d_r5 = d_r4 + s(35);
        let item_space_lbl = rect(d_x0, d_r5, s(52), btn_h);
        let item_space_edit = rect(item_space_lbl.right + s(4), d_r5 + edit_off, s(42), edit_h);
        let item_space_px = rect(item_space_edit.right + s(4), d_r5, s(18), btn_h);

        let vmargin_lbl = rect(item_space_px.right + s(12), d_r5, s(52), btn_h);
        let vmargin_edit = rect(vmargin_lbl.right + s(4), d_r5 + edit_off, s(42), edit_h);
        let vmargin_px = rect(vmargin_edit.right + s(4), d_r5, s(18), btn_h);

        // Card 3: Unit & Usage Graph
        let u_x0 = card_unit_graph.left + pad;
        let u_x1 = card_unit_graph.right - pad;
        let u_iw = (u_x1 - u_x0).max(s(220));
        let u_half = (u_iw - s(6)) / 2;
        let ug_divider_y = card_unit_graph.top + s(34);

        let u_r1 = ug_divider_y + s(8);
        let unit_seg_w = s(134).min(u_iw / 2);
        let unit_seg_track = rect(u_x0, u_r1, unit_seg_w, btn_h);
        let unit_segs = split_two_segments(unit_seg_track, s(2));
        let unit_combo = RECT {
            left: unit_seg_track.right + s(8),
            top: u_r1 + combo_off,
            right: u_x1.max(unit_seg_track.right + s(78)),
            bottom: u_r1 + combo_off + combo_h,
        };

        let u_r2 = u_r1 + s(32);
        let hide_unit_chk = rect(u_x0, u_r2, u_half, chk_h);
        let hide_pct_chk = rect(u_x0 + u_half + s(6), u_r2, u_iw - u_half - s(6), chk_h);

        let ug_mid_divider_y = u_r2 + s(27);

        let u_r3 = ug_mid_divider_y + s(7);
        let status_bar_chk = rect(u_x0, u_r3, u_half, chk_h);
        let dashed_box_chk = rect(u_x0 + u_half + s(6), u_r3, u_iw - u_half - s(6), chk_h);

        let u_r4 = u_r3 + s(26);
        let net_graph_chk = rect(u_x0, u_r4 + chk_off, s(96), chk_h);
        let max_val_unit_combo = rect(u_x1 - s(54), u_r4 + combo_off, s(54), combo_h);
        let max_val_edit = rect(
            max_val_unit_combo.left - s(5) - s(50),
            u_r4 + edit_off,
            s(50),
            edit_h,
        );
        let max_val_lbl = rect(max_val_edit.left - s(4) - s(28), u_r4, s(28), btn_h);

        let u_r5 = u_r4 + s(32);
        let graph_color_pill = rect(u_x0, u_r5, s(82), btn_h);
        let graph_seg_w = s(92);
        let graph_seg_track = rect(u_x1 - graph_seg_w, u_r5, graph_seg_w, btn_h);
        let graph_segs = split_two_segments(graph_seg_track, s(2));
        let graph_follow_sys_chk = RECT {
            left: graph_color_pill.right + s(8),
            top: u_r5 + chk_off,
            right: (graph_seg_track.left - s(6)).max(graph_color_pill.right + s(76)),
            bottom: u_r5 + chk_off + chk_h,
        };

        // --- Card 4: Position & Interaction (full width) ---
        let c4_y = card_display.bottom + card_gap;
        let c4_h = s(114);
        let card_position = rect(mx, c4_y, cw, c4_h);
        let p_x0 = card_position.left + pad;
        let p_x1 = card_position.right - pad;
        let pos_divider_y = card_position.top + s(36);

        let win11_btn = rect(p_x1 - s(132), card_position.top + s(6), s(132), s(24));

        let p_r1 = pos_divider_y + s(9);
        let monitor_lbl = rect(p_x0, p_r1, s(44), btn_h);
        let monitor_combo = rect(monitor_lbl.right + s(4), p_r1 + combo_off, s(156), combo_h);
        let on_left_chk = RECT {
            left: monitor_combo.right + s(16),
            top: p_r1 + chk_off,
            right: p_x1.max(monitor_combo.right + s(180)),
            bottom: p_r1 + chk_off + chk_h,
        };

        let p_r2 = p_r1 + s(34);
        let dblclk_lbl = rect(p_x0, p_r2, s(54), btn_h);
        let dblclk_combo = rect(dblclk_lbl.right + s(4), p_r2 + combo_off, s(146), combo_h);
        let exe_lbl = rect(dblclk_combo.right + s(14), p_r2, s(54), btn_h);
        let browse_btn = rect(p_x1 - s(64), p_r2, s(64), btn_h);
        let exe_edit = RECT {
            left: exe_lbl.right + s(4),
            top: p_r2 + edit_off,
            right: (browse_btn.left - s(6)).max(exe_lbl.right + s(80)),
            bottom: p_r2 + edit_off + edit_h,
        };

        Self {
            card_appearance,
            card_display,
            card_unit_graph,
            card_position,
            preview_pill,
            preset_pills,
            app_divider_y,
            font_lbl,
            font_edit,
            size_lbl,
            size_edit,
            font_btn,
            order_btn,
            disp_text_btn,
            text_color_pill,
            back_color_pill,
            specify_color_chk,
            transparent_chk,
            auto_adapt_chk,
            auto_bg_chk,
            adapt_btn,
            disp_divider_y,
            short_mode_chk,
            right_align_chk,
            horiz_chk,
            space_unit_chk,
            tooltip_chk,
            mem_lbl,
            mem_combo,
            digits_lbl,
            digits_combo,
            item_space_lbl,
            item_space_edit,
            item_space_px,
            vmargin_lbl,
            vmargin_edit,
            vmargin_px,
            ug_divider_y,
            ug_mid_divider_y,
            unit_seg_track,
            unit_segs,
            unit_combo,
            hide_unit_chk,
            hide_pct_chk,
            status_bar_chk,
            dashed_box_chk,
            net_graph_chk,
            max_val_lbl,
            max_val_edit,
            max_val_unit_combo,
            graph_color_pill,
            graph_follow_sys_chk,
            graph_seg_track,
            graph_segs,
            pos_divider_y,
            win11_btn,
            monitor_lbl,
            monitor_combo,
            on_left_chk,
            dblclk_lbl,
            dblclk_combo,
            exe_lbl,
            exe_edit,
            browse_btn,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32) -> Option<TaskbarHit> {
        for (i, r) in self.preset_pills.iter().enumerate() {
            if pt_in_rect(r, x, y) {
                return Some(TaskbarHit::Preset(i));
            }
        }
        if pt_in_rect(&self.text_color_pill, x, y) {
            return Some(TaskbarHit::TextColor);
        }
        if pt_in_rect(&self.back_color_pill, x, y) {
            return Some(TaskbarHit::BackColor);
        }
        if pt_in_rect(&self.graph_color_pill, x, y) {
            return Some(TaskbarHit::GraphColor);
        }
        if pt_in_rect(&self.unit_segs[0], x, y) {
            return Some(TaskbarHit::UnitByte(true));
        }
        if pt_in_rect(&self.unit_segs[1], x, y) {
            return Some(TaskbarHit::UnitByte(false));
        }
        if pt_in_rect(&self.graph_segs[0], x, y) {
            return Some(TaskbarHit::GraphPlot(false));
        }
        if pt_in_rect(&self.graph_segs[1], x, y) {
            return Some(TaskbarHit::GraphPlot(true));
        }
        None
    }
}

pub fn paint_taskbar_dashboard(
    hdc: HDC,
    w: i32,
    h: i32,
    dpi: i32,
    l: &TaskbarDashLayout,
    snap: &TaskbarDashSnapshot,
) {
    let Some(mut dib) = OffscreenDib::new(hdc, w, h) else {
        return;
    };
    let s = |px: i32| scale_dpi(px, dpi);
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    let card_r = f(10.0);

    dib.fill_solid(BG_PAPER);
    let buf = dib.pixels_mut();

    // 1. Card surfaces with delicate warm elevation
    for c in [
        &l.card_appearance,
        &l.card_display,
        &l.card_unit_graph,
        &l.card_position,
    ] {
        draw_card_surface(buf, w, h, c, card_r, f(1.0));
    }

    // 2. Card headers & dividers
    draw_card_header(
        buf,
        w,
        h,
        &l.card_appearance,
        l.app_divider_y,
        "外观与配色",
        dpi,
    );
    draw_card_header(
        buf,
        w,
        h,
        &l.card_display,
        l.disp_divider_y,
        "显示与排版",
        dpi,
    );
    draw_card_header(
        buf,
        w,
        h,
        &l.card_unit_graph,
        l.ug_divider_y,
        "单位与资源图",
        dpi,
    );
    draw_card_header(
        buf,
        w,
        h,
        &l.card_position,
        l.pos_divider_y,
        "位置与交互",
        dpi,
    );

    // Subtle mid divider inside Card 3 separating Units from Usage Graph
    draw_hline(
        buf,
        w,
        h,
        l.card_unit_graph.left + s(14),
        l.card_unit_graph.right - s(14),
        l.ug_mid_divider_y,
        1,
        DIVIDER,
        220,
    );

    // 3. Live Taskbar Style Preview Pill in Card 1 header
    draw_preview_pill(buf, w, h, &l.preview_pill, snap, dpi);

    // 4. Inline Preset Style Pills (预设 1..4)
    for (i, pr) in l.preset_pills.iter().enumerate() {
        let active = snap.active_preset == Some(i);
        let hovered = snap.hovered == Some(TaskbarHit::Preset(i));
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
        let label = format!("预设 {}", i + 1);
        let _ = draw_text_dwrite_px(
            buf,
            w,
            h,
            UI_FONT_FAMILY,
            f(11.0),
            if active { 600 } else { 500 },
            &label,
            *pr,
            fg,
            TextHAlign::Center,
        );
    }

    // 5. Rounded Color Swatch Pills
    draw_color_pill(
        buf,
        w,
        h,
        &l.text_color_pill,
        snap.text_color,
        "文字颜色",
        snap.hovered == Some(TaskbarHit::TextColor),
        dpi,
    );
    draw_color_pill(
        buf,
        w,
        h,
        &l.back_color_pill,
        snap.back_color,
        "背景颜色",
        snap.hovered == Some(TaskbarHit::BackColor),
        dpi,
    );
    draw_color_pill(
        buf,
        w,
        h,
        &l.graph_color_pill,
        snap.graph_color,
        "图表色",
        snap.hovered == Some(TaskbarHit::GraphColor),
        dpi,
    );

    // 6. Segmented controls (Byte/Bit & Bar/Plot)
    draw_two_segment(
        buf,
        w,
        h,
        &l.unit_seg_track,
        &l.unit_segs,
        ["字节 B/s", "比特 b/s"],
        if snap.unit_byte { 0 } else { 1 },
        match snap.hovered {
            Some(TaskbarHit::UnitByte(true)) => Some(0),
            Some(TaskbarHit::UnitByte(false)) => Some(1),
            _ => None,
        },
        dpi,
    );
    draw_two_segment(
        buf,
        w,
        h,
        &l.graph_seg_track,
        &l.graph_segs,
        ["柱状", "曲线"],
        usize::from(snap.cm_graph_type),
        match snap.hovered {
            Some(TaskbarHit::GraphPlot(false)) => Some(0),
            Some(TaskbarHit::GraphPlot(true)) => Some(1),
            _ => None,
        },
        dpi,
    );

    // 7. Inline field labels
    let labels = [
        (&l.font_lbl, "字体", TextHAlign::Left, TEXT_SECONDARY),
        (&l.size_lbl, "字号", TextHAlign::Left, TEXT_SECONDARY),
        (&l.mem_lbl, "内存显示", TextHAlign::Left, TEXT_SECONDARY),
        (&l.digits_lbl, "网速位数", TextHAlign::Left, TEXT_SECONDARY),
        (
            &l.item_space_lbl,
            "项目间距",
            TextHAlign::Left,
            TEXT_SECONDARY,
        ),
        (&l.item_space_px, "px", TextHAlign::Left, TEXT_MUTED),
        (&l.vmargin_lbl, "垂直边距", TextHAlign::Left, TEXT_SECONDARY),
        (&l.vmargin_px, "px", TextHAlign::Left, TEXT_MUTED),
        (&l.max_val_lbl, "上限", TextHAlign::Right, TEXT_SECONDARY),
        (&l.monitor_lbl, "显示在", TextHAlign::Left, TEXT_SECONDARY),
        (&l.dblclk_lbl, "双击动作", TextHAlign::Left, TEXT_SECONDARY),
        (&l.exe_lbl, "指定程序", TextHAlign::Left, TEXT_SECONDARY),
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

fn draw_preview_pill(
    buf: &mut [u8],
    w: i32,
    h: i32,
    r: &RECT,
    snap: &TaskbarDashSnapshot,
    dpi: i32,
) {
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    let bg = if snap.transparent_bg {
        let (tr, tg, tb) = split_colorref(snap.text_color);
        let luma = (u32::from(tr) * 299 + u32::from(tg) * 587 + u32::from(tb) * 114) / 1000;
        if luma > 135 {
            0x0024_2220 // Deep espresso slate so light text reads clearly
        } else {
            0x00E4_E0D9 // Soft warm taskbar grey so dark text reads clearly
        }
    } else {
        snap.back_color
    };
    fill_rounded_rect(
        buf,
        w,
        h,
        r.left as f32,
        r.top as f32,
        r.right as f32,
        r.bottom as f32,
        f(6.0),
        bg,
        255,
    );
    // Subtle usage-graph accent indicator along bottom-left of preview pill
    let bar_w = ((r.right - r.left) as f32 * 0.34).max(16.0);
    fill_rounded_rect(
        buf,
        w,
        h,
        r.left as f32 + f(6.0),
        r.bottom as f32 - f(3.5),
        r.left as f32 + f(6.0) + bar_w,
        r.bottom as f32 - f(1.5),
        f(1.0),
        snap.graph_color,
        220,
    );
    stroke_rounded_rect(
        buf,
        w,
        h,
        r.left as f32,
        r.top as f32,
        r.right as f32,
        r.bottom as f32,
        f(6.0),
        f(1.0),
        BORDER_SUBTLE,
        220,
    );
    let family = if snap.preview_font.trim().is_empty() {
        UI_FONT_FAMILY
    } else {
        snap.preview_font.trim()
    };
    let _ = draw_text_dwrite_px(
        buf,
        w,
        h,
        family,
        f(10.5),
        500,
        "↑ 2.4M  ↓ 18.6M  CPU 24%",
        *r,
        snap.text_color,
        TextHAlign::Center,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_color_pill(
    buf: &mut [u8],
    w: i32,
    h: i32,
    r: &RECT,
    swatch_col: u32,
    label: &str,
    hovered: bool,
    dpi: i32,
) {
    let s = |px: i32| scale_dpi(px, dpi);
    let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
    let bg = if hovered { BG_HOVER } else { BG_PAPER };
    let border = if hovered { ACCENT } else { BORDER_SUBTLE };

    fill_rounded_rect(
        buf,
        w,
        h,
        r.left as f32,
        r.top as f32,
        r.right as f32,
        r.bottom as f32,
        f(6.5),
        bg,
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
        f(6.5),
        f(1.0),
        border,
        255,
    );

    let sw = s(14);
    let sx0 = r.left + s(7);
    let sy0 = r.top + (r.bottom - r.top - sw) / 2;
    fill_rounded_rect(
        buf,
        w,
        h,
        sx0 as f32,
        sy0 as f32,
        (sx0 + sw) as f32,
        (sy0 + sw) as f32,
        f(4.0),
        swatch_col,
        255,
    );
    stroke_rounded_rect(
        buf,
        w,
        h,
        sx0 as f32,
        sy0 as f32,
        (sx0 + sw) as f32,
        (sy0 + sw) as f32,
        f(4.0),
        f(1.0),
        BORDER_STRONG,
        210,
    );

    let tr = RECT {
        left: sx0 + sw + s(7),
        top: r.top,
        right: r.right - s(6),
        bottom: r.bottom,
    };
    let _ = draw_text_dwrite_px(
        buf,
        w,
        h,
        UI_FONT_FAMILY,
        f(11.5),
        500,
        label,
        tr,
        TEXT_PRIMARY,
        TextHAlign::Left,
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
    fn taskbar_dashboard_cards_fit_default_viewport_without_overlap() {
        let l = TaskbarDashLayout::compute(700, 520, 96);
        assert!(l.card_appearance.bottom < l.card_display.top);
        assert!(l.card_display.right < l.card_unit_graph.left);
        assert!(l.card_display.bottom < l.card_position.top);
        assert!(l.card_position.bottom <= 515);

        // Verify hit-testing hits custom interactive regions cleanly
        let pcx = (l.preset_pills[2].left + l.preset_pills[2].right) / 2;
        let pcy = (l.preset_pills[2].top + l.preset_pills[2].bottom) / 2;
        assert_eq!(l.hit_test(pcx, pcy), Some(TaskbarHit::Preset(2)));

        let tcx = (l.text_color_pill.left + l.text_color_pill.right) / 2;
        let tcy = (l.text_color_pill.top + l.text_color_pill.bottom) / 2;
        assert_eq!(l.hit_test(tcx, tcy), Some(TaskbarHit::TextColor));

        let gcx = (l.graph_segs[1].left + l.graph_segs[1].right) / 2;
        let gcy = (l.graph_segs[1].top + l.graph_segs[1].bottom) / 2;
        assert_eq!(l.hit_test(gcx, gcy), Some(TaskbarHit::GraphPlot(true)));
    }
}
