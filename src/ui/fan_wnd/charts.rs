//! DirectWrite + 32-bit BGRA anti-aliased rendering for the entire Fan Control window:
//! header bar, Fluent toggle/segmented/slider controls, 4 KPI cards, interactive 5-point fan
//! curve canvas, and 4-series real-time temperature/fan history chart.

use crate::ecc::types::{CURVE_SPEED_MAX, CURVE_SPEED_MIN, CURVE_TEMP_MAX, CURVE_TEMP_MIN, Point};
use crate::win32::scale_dpi;

use super::layout::UiRect;

#[derive(Debug, Clone, Copy)]
pub struct PlotMargins {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub fn curve_plot_rect(canvas: UiRect, dpi: i32) -> UiRect {
    let m = PlotMargins {
        left: scale_dpi(40, dpi),
        top: scale_dpi(20, dpi),
        right: scale_dpi(16, dpi),
        bottom: scale_dpi(26, dpi),
    };
    UiRect::new(
        canvas.left + m.left,
        canvas.top + m.top,
        (canvas.right - m.right).max(canvas.left + m.left + 20),
        (canvas.bottom - m.bottom).max(canvas.top + m.top + 20),
    )
}

pub fn temp_speed_to_xy(plot: UiRect, temp: f64, speed: f64) -> (i32, i32) {
    let tx = ((temp - CURVE_TEMP_MIN) / (CURVE_TEMP_MAX - CURVE_TEMP_MIN)).clamp(0.0, 1.0);
    let sy = ((speed - CURVE_SPEED_MIN) / (CURVE_SPEED_MAX - CURVE_SPEED_MIN)).clamp(0.0, 1.0);
    let x = plot.left + (tx * f64::from(plot.width())).round() as i32;
    let y = plot.bottom - (sy * f64::from(plot.height())).round() as i32;
    (x, y)
}

pub fn xy_to_temp_speed(plot: UiRect, x: i32, y: i32) -> (f64, f64) {
    let w = plot.width().max(1) as f64;
    let h = plot.height().max(1) as f64;
    let tx = (f64::from(x - plot.left) / w).clamp(0.0, 1.0);
    let sy = (f64::from(plot.bottom - y) / h).clamp(0.0, 1.0);
    let temp = ((CURVE_TEMP_MIN + tx * (CURVE_TEMP_MAX - CURVE_TEMP_MIN)) * 10.0).round() / 10.0;
    let speed = (CURVE_SPEED_MIN + sy * (CURVE_SPEED_MAX - CURVE_SPEED_MIN)).round();
    (temp, speed)
}

pub fn hit_test_curve_point(
    canvas: UiRect,
    dpi: i32,
    curve: &[Point],
    mx: i32,
    my: i32,
) -> Option<usize> {
    let plot = curve_plot_rect(canvas, dpi);
    let hit_r = scale_dpi(12, dpi);
    let hit_r2 = hit_r * hit_r;
    let mut best: Option<(usize, i32)> = None;
    for (idx, &[t, s]) in curve.iter().enumerate() {
        let (px, py) = temp_speed_to_xy(plot, t, s);
        let dx = mx - px;
        let dy = my - py;
        let d2 = dx * dx + dy * dy;
        if d2 <= hit_r2 && best.is_none_or(|(_, bd)| d2 < bd) {
            best = Some((idx, d2));
        }
    }
    best.map(|(i, _)| i)
}

pub fn clamp_dragged_point(curve: &[Point], idx: usize, raw_temp: f64, raw_speed: f64) -> Point {
    let min_t = if idx > 0 {
        (curve[idx - 1][0] + 0.5).max(CURVE_TEMP_MIN)
    } else {
        CURVE_TEMP_MIN
    };
    let max_t = if idx + 1 < curve.len() {
        (curve[idx + 1][0] - 0.5).min(CURVE_TEMP_MAX)
    } else {
        CURVE_TEMP_MAX
    };
    let t = (raw_temp.clamp(min_t, max_t.max(min_t)) * 10.0).round() / 10.0;
    let s = (raw_speed.clamp(CURVE_SPEED_MIN, CURVE_SPEED_MAX) * 10.0).round() / 10.0;
    [t, s]
}

#[cfg(windows)]
pub mod paint {
    use chrono::Local;

    use crate::ecc::config::is_builtin_preset;
    use crate::ecc::types::{CONTROL_MODE_TARGET, FanPanelState, HistorySample, Point};
    use crate::ui::d2d_text::TextHAlign;
    use crate::ui::fan_wnd::canvas::surface::AaCanvas;
    use crate::ui::fan_wnd::layout::{FanLayout, RANGE_LABELS, RANGE_MINUTES, UiHitTarget, UiRect};
    use crate::ui::fan_wnd::theme::FanTheme;
    use crate::win32::scale_dpi;

    use super::{curve_plot_rect, temp_speed_to_xy};

    pub struct PaintContext<'a> {
        pub dpi: i32,
        pub theme: FanTheme,
        pub layout: &'a FanLayout,
        pub state: &'a FanPanelState,
        pub working_curve: &'a [Point],
        pub autostart_on: bool,
        pub manual_slider_override: Option<i32>,
        pub dragging_point: Option<usize>,
        pub hovered_point: Option<usize>,
        pub hovered_target: Option<UiHitTarget>,
        pub history_hover_x: Option<i32>,
        pub history_minutes: i32,
        pub status_message: &'a str,
    }

    impl PaintContext<'_> {
        #[inline]
        fn s(&self, px: i32) -> i32 {
            scale_dpi(px, self.dpi)
        }

        #[inline]
        fn f(&self, px: f32) -> f32 {
            px * (self.dpi.max(96) as f32) / 96.0
        }
    }

    pub fn paint_window(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        canvas.clear(ctx.theme.window_bg);

        paint_header(canvas, ctx);
        paint_metric_cards(canvas, ctx);

        let card_r = ctx.f(10.0);
        canvas.draw_card(
            ctx.layout.left_card,
            card_r,
            ctx.theme.card_bg,
            ctx.theme.border,
            ctx.theme.shadow_alpha,
        );
        canvas.draw_card(
            ctx.layout.right_card,
            card_r,
            ctx.theme.card_bg,
            ctx.theme.border,
            ctx.theme.shadow_alpha,
        );

        paint_left_controls(canvas, ctx);
        paint_curve_editor(canvas, ctx);
        paint_point_cards(canvas, ctx);
        paint_right_controls(canvas, ctx);
        paint_history_chart(canvas, ctx);
        paint_footer(canvas, ctx);
    }

    fn paint_header(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        canvas.draw_text(
            "风扇控制面板",
            ctx.layout.header_title,
            ctx.f(18.0),
            600,
            ctx.theme.text_primary,
            TextHAlign::Left,
        );

        let (status_txt, status_col, status_bg) = if ctx.state.oem_released {
            (
                "原厂 EC 接管中（已写回 0xFF）".to_owned(),
                ctx.theme.warn,
                ctx.theme.warn_soft,
            )
        } else if !ctx.state.hardware_ready {
            let reason = ctx
                .state
                .hardware_error
                .as_deref()
                .unwrap_or("PawnIO 未就绪");
            (reason.to_owned(), ctx.theme.danger, ctx.theme.danger_soft)
        } else {
            let ago = (Local::now() - ctx.state.latest.last_ec_write)
                .num_seconds()
                .max(0);
            (
                format!("PawnIO 已就绪 · 0x2C/0x2D · {ago}s 前写入"),
                ctx.theme.ok,
                ctx.theme.ok_soft,
            )
        };

        // Compact status badge pill
        let pill_w = ctx.layout.header_status.width().min(ctx.s(300));
        let pill = UiRect::new(
            ctx.layout.header_status.left,
            ctx.layout.header_status.top,
            ctx.layout.header_status.left + pill_w,
            ctx.layout.header_status.bottom,
        );
        canvas.fill_rounded_rect(pill, ctx.f(14.0), status_bg, 255);
        let dot_x = pill.left as f32 + ctx.f(12.0);
        let dot_y = (pill.top + pill.bottom) as f32 * 0.5;
        canvas.fill_circle(dot_x, dot_y, ctx.f(3.5), status_col, 255);
        canvas.draw_text(
            &status_txt,
            UiRect::new(
                pill.left + ctx.s(22),
                pill.top,
                pill.right - ctx.s(10),
                pill.bottom,
            ),
            ctx.f(12.0),
            500,
            status_col,
            TextHAlign::Left,
        );

        // Header right controls: Autostart toggle pill, OEM button, Theme button
        paint_toggle_pill(
            canvas,
            ctx,
            ctx.layout.btn_autostart,
            "一体自启",
            ctx.autostart_on,
            ctx.hovered_target == Some(UiHitTarget::AutostartToggle),
        );

        let oem_label = if ctx.state.oem_released {
            "恢复 ECC 接管"
        } else {
            "释放交还原厂"
        };
        paint_action_btn(
            canvas,
            ctx,
            ctx.layout.btn_oem,
            oem_label,
            ctx.hovered_target == Some(UiHitTarget::OemButton),
            if ctx.state.oem_released {
                BtnTone::Accent
            } else {
                BtnTone::Secondary
            },
        );

        let theme_label = if ctx.theme.is_dark {
            "浅色主题"
        } else {
            "深色主题"
        };
        paint_action_btn(
            canvas,
            ctx,
            ctx.layout.btn_theme,
            theme_label,
            ctx.hovered_target == Some(UiHitTarget::ThemeButton),
            BtnTone::Secondary,
        );
    }

    fn paint_metric_cards(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        let r = ctx.f(10.0);
        let pad_x = ctx.s(14);
        let pad_y = ctx.s(10);

        // Card 0: CPU Temp
        let c0 = ctx.layout.metric_cards[0];
        let cpu_t = ctx.state.latest.cpu;
        let cpu_val = cpu_t.map_or_else(|| "--°C".to_owned(), |v| format!("{v:.0}°C"));
        let cpu_col = temp_color(ctx.theme, cpu_t, 82.0, 90.0);
        paint_kpi_card(
            canvas,
            ctx,
            c0,
            r,
            pad_x,
            pad_y,
            "CPU 温度",
            &cpu_val,
            "ACPI EC / 传感器实时读数",
            cpu_col,
            ctx.theme.cpu_line,
            None,
        );

        // Card 1: GPU Temp
        let c1 = ctx.layout.metric_cards[1];
        let gpu_t = ctx.state.latest.gpu;
        let gpu_val = gpu_t.map_or_else(|| "--°C".to_owned(), |v| format!("{v:.0}°C"));
        let gpu_col = temp_color(ctx.theme, gpu_t, 78.0, 85.0);
        paint_kpi_card(
            canvas,
            ctx,
            c1,
            r,
            pad_x,
            pad_y,
            "GPU 温度",
            &gpu_val,
            "内置 NVML / D3DKMT 读数",
            gpu_col,
            ctx.theme.gpu_line,
            None,
        );

        // Card 2: Fan Speed Duty + smooth AA bar
        let c2 = ctx.layout.metric_cards[2];
        let speed = ctx.state.latest.speed;
        let (spd_txt, spd_pct, spd_col) = if ctx.state.oem_released {
            ("原厂".to_owned(), 0, ctx.theme.warn)
        } else if let Some(sp) = speed {
            if sp >= 0xFF {
                ("高温保护".to_owned(), 100, ctx.theme.danger)
            } else {
                (format!("{sp}%"), sp.clamp(0, 100), ctx.theme.accent)
            }
        } else {
            ("--".to_owned(), 0, ctx.theme.text_muted)
        };
        paint_kpi_card(
            canvas,
            ctx,
            c2,
            r,
            pad_x,
            pad_y,
            "风扇占空比上限",
            &spd_txt,
            "",
            spd_col,
            ctx.theme.fan_line,
            Some(spd_pct),
        );

        // Card 3: Dual Fan RPM + active mode
        let c3 = ctx.layout.metric_cards[3];
        let rpm_main = match (ctx.state.cpu_rpm, ctx.state.gpu_rpm) {
            (Some(a), Some(b)) => format!("{a} / {b}"),
            (Some(a), None) => format!("{a} RPM"),
            (None, Some(b)) => format!("{b} RPM"),
            (None, None) => "-- RPM".to_owned(),
        };
        let mode_sub = if ctx.state.oem_released {
            "模式: 原厂 EC 自动管理".to_owned()
        } else if ctx.state.config.manual_enabled {
            format!("模式: 手动锁定 {}%", ctx.state.config.manual_speed)
        } else if ctx.state.config.control_mode == CONTROL_MODE_TARGET {
            format!("模式: 目标温度 {:.0}°C", ctx.state.config.target_temp)
        } else {
            format!("挡位: {}", ctx.state.config.active_preset_label())
        };
        paint_kpi_card(
            canvas,
            ctx,
            c3,
            r,
            pad_x,
            pad_y,
            "风扇转速 (CPU / GPU)",
            &rpm_main,
            &mode_sub,
            ctx.theme.text_primary,
            ctx.theme.target_line,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_kpi_card(
        canvas: &mut AaCanvas,
        ctx: &PaintContext<'_>,
        rect: UiRect,
        radius: f32,
        pad_x: i32,
        pad_y: i32,
        label: &str,
        value: &str,
        subtitle: &str,
        value_color: u32,
        accent_dot: u32,
        progress_pct: Option<i32>,
    ) {
        canvas.draw_card(
            rect,
            radius,
            ctx.theme.card_bg,
            ctx.theme.border,
            ctx.theme.shadow_alpha,
        );

        // Clean small indicator dot next to card label
        let dot_x = (rect.left + pad_x) as f32 + ctx.f(4.0);
        let dot_y = (rect.top + pad_y) as f32 + ctx.f(9.0);
        canvas.fill_circle(dot_x, dot_y, ctx.f(3.2), accent_dot, 255);

        canvas.draw_text(
            label,
            UiRect::new(
                rect.left + pad_x + ctx.s(12),
                rect.top + pad_y,
                rect.right - pad_x,
                rect.top + pad_y + ctx.s(18),
            ),
            ctx.f(12.0),
            500,
            ctx.theme.text_secondary,
            TextHAlign::Left,
        );

        canvas.draw_text(
            value,
            UiRect::new(
                rect.left + pad_x,
                rect.top + pad_y + ctx.s(20),
                rect.right - pad_x,
                rect.top + pad_y + ctx.s(54),
            ),
            ctx.f(25.0),
            700,
            value_color,
            TextHAlign::Left,
        );

        if let Some(pct) = progress_pct {
            let track = UiRect::new(
                rect.left + pad_x,
                rect.bottom - ctx.s(18),
                rect.right - pad_x,
                rect.bottom - ctx.s(11),
            );
            let bar_r = (track.height() as f32) * 0.5;
            canvas.fill_rounded_rect(track, bar_r, ctx.theme.bar_track, 255);
            if pct > 0 {
                let fill_w = ((track.width() * pct) / 100).max(track.height());
                let fill = UiRect::new(
                    track.left,
                    track.top,
                    (track.left + fill_w).min(track.right),
                    track.bottom,
                );
                canvas.fill_rounded_rect(fill, bar_r, value_color, 255);
            }
        } else if !subtitle.is_empty() {
            canvas.draw_text(
                subtitle,
                UiRect::new(
                    rect.left + pad_x,
                    rect.bottom - ctx.s(24),
                    rect.right - pad_x,
                    rect.bottom - ctx.s(8),
                ),
                ctx.f(11.5),
                400,
                ctx.theme.text_muted,
                TextHAlign::Left,
            );
        }
    }

    fn paint_left_controls(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        let cfg = &ctx.state.config;
        let is_target = cfg.control_mode == CONTROL_MODE_TARGET;
        let auto_active = !cfg.manual_enabled && !ctx.state.oem_released;

        // Segmented mode control track
        canvas.fill_rounded_rect(
            ctx.layout.mode_track,
            ctx.f(7.0),
            ctx.theme.surface_subtle,
            255,
        );
        paint_segment_item(
            canvas,
            ctx,
            ctx.layout.btn_mode_curve,
            "阶梯曲线",
            !is_target && auto_active,
            ctx.hovered_target == Some(UiHitTarget::ModeCurve),
        );
        paint_segment_item(
            canvas,
            ctx,
            ctx.layout.btn_mode_target,
            "目标温度",
            is_target && auto_active,
            ctx.hovered_target == Some(UiHitTarget::ModeTarget),
        );

        // Manual override toggle + custom AA smooth slider
        paint_toggle_pill(
            canvas,
            ctx,
            ctx.layout.btn_manual_toggle,
            "手动锁定",
            cfg.manual_enabled,
            ctx.hovered_target == Some(UiHitTarget::ManualToggle),
        );

        let slider_val = ctx
            .manual_slider_override
            .unwrap_or(cfg.manual_speed)
            .clamp(0, 100);
        paint_manual_slider(
            canvas,
            ctx,
            ctx.layout.slider_manual,
            slider_val,
            cfg.manual_enabled,
            ctx.hovered_target == Some(UiHitTarget::ManualSlider)
                || ctx.manual_slider_override.is_some(),
        );
        canvas.draw_text(
            &format!("{slider_val}%"),
            ctx.layout.lbl_manual_val,
            ctx.f(13.0),
            600,
            if cfg.manual_enabled {
                ctx.theme.accent
            } else {
                ctx.theme.text_muted
            },
            TextHAlign::Right,
        );

        // Row 2: Preset label & action buttons
        canvas.draw_text(
            "挡位",
            ctx.layout.lbl_preset,
            ctx.f(12.5),
            500,
            ctx.theme.text_secondary,
            TextHAlign::Left,
        );
        paint_action_btn(
            canvas,
            ctx,
            ctx.layout.btn_preset_save,
            "保存",
            ctx.hovered_target == Some(UiHitTarget::PresetSave),
            BtnTone::Accent,
        );
        paint_action_btn(
            canvas,
            ctx,
            ctx.layout.btn_preset_add,
            "新建",
            ctx.hovered_target == Some(UiHitTarget::PresetAdd),
            BtnTone::Secondary,
        );
        let is_builtin = is_builtin_preset(&cfg.active_preset);
        paint_action_btn(
            canvas,
            ctx,
            ctx.layout.btn_preset_aux,
            if is_builtin {
                "恢复默认"
            } else {
                "删除挡位"
            },
            ctx.hovered_target == Some(UiHitTarget::PresetAux),
            if is_builtin {
                BtnTone::Secondary
            } else {
                BtnTone::Danger
            },
        );

        // Row 3: Target parameter strip
        let tb_bg = if is_target {
            ctx.theme.surface_subtle
        } else {
            ctx.theme.canvas_bg
        };
        canvas.fill_rounded_rect(ctx.layout.target_bar, ctx.f(7.0), tb_bg, 255);
        canvas.stroke_rounded_rect(
            ctx.layout.target_bar,
            ctx.f(7.0),
            if is_target {
                ctx.theme.accent
            } else {
                ctx.theme.border
            },
            1.0,
            if is_target { 120 } else { 200 },
        );
        let lbl_col = if is_target {
            ctx.theme.text_primary
        } else {
            ctx.theme.text_muted
        };
        canvas.draw_text(
            "目标 °C",
            ctx.layout.lbl_target_temp,
            ctx.f(12.0),
            500,
            lbl_col,
            TextHAlign::Left,
        );
        canvas.draw_text(
            "回差 °C",
            ctx.layout.lbl_target_hyst,
            ctx.f(12.0),
            500,
            lbl_col,
            TextHAlign::Left,
        );
        canvas.draw_text(
            "增益 Kp",
            ctx.layout.lbl_target_kp,
            ctx.f(12.0),
            500,
            lbl_col,
            TextHAlign::Left,
        );
        paint_action_btn(
            canvas,
            ctx,
            ctx.layout.btn_target_apply,
            "应用",
            ctx.hovered_target == Some(UiHitTarget::TargetApply),
            if is_target {
                BtnTone::Accent
            } else {
                BtnTone::Muted
            },
        );

        // Bottom strategy row
        canvas.draw_text(
            "合成策略",
            ctx.layout.lbl_strategy,
            ctx.f(12.5),
            500,
            ctx.theme.text_secondary,
            TextHAlign::Left,
        );
        paint_action_btn(
            canvas,
            ctx,
            ctx.layout.btn_reset_curve,
            "重置平衡曲线",
            ctx.hovered_target == Some(UiHitTarget::ResetCurve),
            BtnTone::Secondary,
        );
    }

    fn paint_curve_editor(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        let area = ctx.layout.curve_canvas;
        canvas.fill_rounded_rect(area, ctx.f(8.0), ctx.theme.canvas_bg, 255);
        canvas.stroke_rounded_rect(area, ctx.f(8.0), ctx.theme.border, 1.0, 255);

        let plot = curve_plot_rect(area, ctx.dpi);

        // Horizontal grid (0%..100% step 20%)
        for pct in (0..=100).step_by(20) {
            let (_, y) = temp_speed_to_xy(plot, 30.0, f64::from(pct));
            canvas.draw_line(
                (plot.left as f32, y as f32),
                (plot.right as f32, y as f32),
                1.0,
                ctx.theme.grid_line,
                255,
            );
            canvas.draw_text(
                &format!("{pct}%"),
                UiRect::new(
                    area.left + ctx.s(2),
                    y - ctx.s(8),
                    plot.left - ctx.s(6),
                    y + ctx.s(8),
                ),
                ctx.f(11.0),
                400,
                ctx.theme.text_muted,
                TextHAlign::Right,
            );
        }

        // Vertical grid (30°C..100°C step 10°C)
        for deg in (30..=100).step_by(10) {
            let (x, _) = temp_speed_to_xy(plot, f64::from(deg), 0.0);
            canvas.draw_line(
                (x as f32, plot.top as f32),
                (x as f32, plot.bottom as f32),
                1.0,
                ctx.theme.grid_line,
                255,
            );
            canvas.draw_text(
                &format!("{deg}°"),
                UiRect::new(
                    x - ctx.s(18),
                    plot.bottom + ctx.s(4),
                    x + ctx.s(18),
                    area.bottom - ctx.s(2),
                ),
                ctx.f(11.0),
                400,
                ctx.theme.text_muted,
                TextHAlign::Center,
            );
        }

        if ctx.working_curve.is_empty() {
            return;
        }

        // Build full curve path extending flat to left/right bounds
        let mut pts: Vec<(f32, f32)> = Vec::with_capacity(ctx.working_curve.len() + 2);
        if let Some(&[ft, fs]) = ctx.working_curve.first()
            && ft > 30.0
        {
            let (x0, y0) = temp_speed_to_xy(plot, 30.0, fs);
            pts.push((x0 as f32, y0 as f32));
        }
        for &[t, s] in ctx.working_curve {
            let (x, y) = temp_speed_to_xy(plot, t, s);
            pts.push((x as f32, y as f32));
        }
        if let Some(&[lt, ls]) = ctx.working_curve.last()
            && lt < 100.0
        {
            let (x1, y1) = temp_speed_to_xy(plot, 100.0, ls);
            pts.push((x1 as f32, y1 as f32));
        }

        // Smooth translucent vertical gradient fill under curve
        canvas.fill_area_under_polyline(
            &pts,
            plot.bottom,
            ctx.theme.accent,
            if ctx.theme.is_dark { 58 } else { 42 },
            4,
        );

        // Smooth 2.4px anti-aliased curve polyline
        canvas.draw_polyline(&pts, ctx.f(2.4), ctx.theme.accent, 255, false);

        // Current temperature vertical dashed indicator + floating pill
        if let Some(cur_t) = ctx.state.latest.target_temp {
            let (cx, _) = temp_speed_to_xy(plot, cur_t, 50.0);
            canvas.draw_dashed_line(
                (cx as f32, plot.top as f32),
                (cx as f32, plot.bottom as f32),
                ctx.f(1.3),
                ctx.theme.target_line,
                220,
                5.0,
                4.0,
            );
            let pill_w = ctx.s(74);
            let pill_h = ctx.s(20);
            let px0 = (cx + ctx.s(5)).min(plot.right - pill_w - ctx.s(2));
            let pill = UiRect::from_xywh(px0, plot.top + ctx.s(3), pill_w, pill_h);
            canvas.fill_rounded_rect(pill, ctx.f(5.0), ctx.theme.warn_soft, 235);
            canvas.draw_text(
                &format!("当前 {cur_t:.0}°C"),
                pill,
                ctx.f(11.0),
                600,
                ctx.theme.warn,
                TextHAlign::Center,
            );
        }

        // Draggable 5 control handles with smooth AA halos
        for (idx, &[t, spd]) in ctx.working_curve.iter().enumerate() {
            let (px, py) = temp_speed_to_xy(plot, t, spd);
            let active = ctx.dragging_point == Some(idx) || ctx.hovered_point == Some(idx);
            let r_outer = if active { ctx.f(7.2) } else { ctx.f(5.4) };
            if active {
                canvas.fill_circle(px as f32, py as f32, ctx.f(12.5), ctx.theme.accent, 48);
            }
            canvas.fill_circle(px as f32, py as f32, r_outer, ctx.theme.card_bg, 255);
            canvas.stroke_circle(
                px as f32,
                py as f32,
                r_outer,
                ctx.f(2.2),
                ctx.theme.accent,
                255,
            );

            if active {
                let tip_w = ctx.s(86);
                let tip_h = ctx.s(22);
                let tx = (px - tip_w / 2).clamp(plot.left + 2, plot.right - tip_w - 2);
                let ty = (py - ctx.s(30)).max(plot.top + 2);
                let tip_rc = UiRect::from_xywh(tx, ty, tip_w, tip_h);
                canvas.fill_rounded_rect(tip_rc, ctx.f(5.0), ctx.theme.text_primary, 235);
                canvas.draw_text(
                    &format!("P{} {t:.0}°·{spd:.0}%", idx + 1),
                    tip_rc,
                    ctx.f(11.0),
                    600,
                    ctx.theme.card_bg,
                    TextHAlign::Center,
                );
            }
        }
    }

    fn paint_point_cards(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        for (i, box_rc) in ctx.layout.point_boxes.iter().enumerate() {
            let active = ctx.dragging_point == Some(i) || ctx.hovered_point == Some(i);
            canvas.fill_rounded_rect(
                *box_rc,
                ctx.f(7.0),
                if active {
                    ctx.theme.accent_soft
                } else {
                    ctx.theme.canvas_bg
                },
                if active { 140 } else { 255 },
            );
            canvas.stroke_rounded_rect(
                *box_rc,
                ctx.f(7.0),
                if active {
                    ctx.theme.accent
                } else {
                    ctx.theme.border
                },
                1.0,
                255,
            );

            let header_rc = UiRect::new(
                box_rc.left + ctx.s(6),
                box_rc.top + ctx.s(4),
                box_rc.right - ctx.s(6),
                box_rc.top + ctx.s(22),
            );
            canvas.draw_text(
                &format!("P{}  °C / %", i + 1),
                header_rc,
                ctx.f(11.0),
                600,
                if active {
                    ctx.theme.accent
                } else {
                    ctx.theme.text_secondary
                },
                TextHAlign::Center,
            );
        }
    }

    fn paint_right_controls(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        canvas.draw_text(
            "实时监控历史",
            ctx.layout.range_title,
            ctx.f(14.0),
            600,
            ctx.theme.text_primary,
            TextHAlign::Left,
        );

        canvas.fill_rounded_rect(
            ctx.layout.range_track,
            ctx.f(7.0),
            ctx.theme.surface_subtle,
            255,
        );
        for (i, &rect) in ctx.layout.range_buttons.iter().enumerate() {
            let active = RANGE_MINUTES[i] == ctx.history_minutes;
            let hovered = ctx.hovered_target == Some(UiHitTarget::RangeChip(i));
            paint_segment_item(canvas, ctx, rect, RANGE_LABELS[i], active, hovered);
        }
    }

    fn paint_history_chart(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        let area = ctx.layout.history_canvas;
        canvas.fill_rounded_rect(area, ctx.f(8.0), ctx.theme.canvas_bg, 255);
        canvas.stroke_rounded_rect(area, ctx.f(8.0), ctx.theme.border, 1.0, 255);

        // Legend row
        let leg_y = area.top + ctx.s(8);
        let leg_h = ctx.s(20);
        let mut lx = area.left + ctx.s(12);
        let items = [
            ("CPU", ctx.theme.cpu_line, false),
            ("GPU", ctx.theme.gpu_line, false),
            ("合成温度", ctx.theme.target_line, true),
            ("风扇上限", ctx.theme.fan_line, false),
        ];
        for (name, col, dashed) in items {
            let mid_y = (leg_y + leg_h / 2) as f32;
            if dashed {
                canvas.draw_dashed_line(
                    (lx as f32, mid_y),
                    ((lx + ctx.s(16)) as f32, mid_y),
                    ctx.f(2.2),
                    col,
                    255,
                    4.0,
                    3.0,
                );
            } else {
                canvas.draw_line(
                    (lx as f32, mid_y),
                    ((lx + ctx.s(16)) as f32, mid_y),
                    ctx.f(2.2),
                    col,
                    255,
                );
            }
            lx += ctx.s(20);
            let txt_w = if name.len() <= 3 {
                ctx.s(36)
            } else {
                ctx.s(58)
            };
            canvas.draw_text(
                name,
                UiRect::new(lx, leg_y, lx + txt_w, leg_y + leg_h),
                ctx.f(11.5),
                500,
                ctx.theme.text_secondary,
                TextHAlign::Left,
            );
            lx += txt_w + ctx.s(4);
        }
        canvas.draw_text(
            "纵轴 °C / %",
            UiRect::new(
                area.right - ctx.s(84),
                leg_y,
                area.right - ctx.s(10),
                leg_y + leg_h,
            ),
            ctx.f(11.0),
            400,
            ctx.theme.text_muted,
            TextHAlign::Right,
        );

        let plot = UiRect::new(
            area.left + ctx.s(36),
            leg_y + leg_h + ctx.s(10),
            (area.right - ctx.s(14)).max(area.left + ctx.s(60)),
            (area.bottom - ctx.s(44)).max(leg_y + leg_h + ctx.s(40)),
        );

        // Horizontal grid 0..100 step 20
        for val in (0..=100).step_by(20) {
            let y = plot.bottom - (plot.height() * val) / 100;
            canvas.draw_line(
                (plot.left as f32, y as f32),
                (plot.right as f32, y as f32),
                1.0,
                ctx.theme.grid_line,
                255,
            );
            canvas.draw_text(
                &val.to_string(),
                UiRect::new(
                    area.left + ctx.s(2),
                    y - ctx.s(8),
                    plot.left - ctx.s(6),
                    y + ctx.s(8),
                ),
                ctx.f(11.0),
                400,
                ctx.theme.text_muted,
                TextHAlign::Right,
            );
        }

        let hist = &ctx.state.history;
        let now_ms = Local::now().timestamp_millis();
        let span_ms = (i64::from(ctx.history_minutes.max(1)) * 60 * 1000).max(60_000);
        let start_ms = now_ms - span_ms;

        // Time axis ticks
        for i in 0..=4 {
            let ratio = f64::from(i) / 4.0;
            let x = plot.left + (ratio * f64::from(plot.width())).round() as i32;
            canvas.draw_line(
                (x as f32, plot.top as f32),
                (x as f32, plot.bottom as f32),
                1.0,
                ctx.theme.grid_line,
                255,
            );
            let ts = start_ms + (ratio * (span_ms as f64)).round() as i64;
            let label = chrono::DateTime::from_timestamp_millis(ts)
                .map(|dt| dt.with_timezone(&Local).format("%H:%M:%S").to_string())
                .unwrap_or_default();
            let align = if i == 0 {
                TextHAlign::Left
            } else if i == 4 {
                TextHAlign::Right
            } else {
                TextHAlign::Center
            };
            let lr = if i == 0 {
                UiRect::new(
                    plot.left,
                    plot.bottom + ctx.s(4),
                    plot.left + ctx.s(68),
                    plot.bottom + ctx.s(20),
                )
            } else if i == 4 {
                UiRect::new(
                    plot.right - ctx.s(68),
                    plot.bottom + ctx.s(4),
                    plot.right,
                    plot.bottom + ctx.s(20),
                )
            } else {
                UiRect::new(
                    x - ctx.s(34),
                    plot.bottom + ctx.s(4),
                    x + ctx.s(34),
                    plot.bottom + ctx.s(20),
                )
            };
            canvas.draw_text(&label, lr, ctx.f(11.0), 400, ctx.theme.text_muted, align);
        }

        if hist.len() < 2 {
            canvas.draw_text(
                "正在采集实时温度与转速数据...",
                plot,
                ctx.f(13.0),
                400,
                ctx.theme.text_muted,
                TextHAlign::Center,
            );
            return;
        }

        let line_w = ctx.f(2.0);
        draw_history_series(
            canvas,
            plot,
            hist,
            start_ms,
            span_ms,
            ctx.theme.cpu_line,
            line_w,
            false,
            |sp| sp.cpu,
        );
        draw_history_series(
            canvas,
            plot,
            hist,
            start_ms,
            span_ms,
            ctx.theme.gpu_line,
            line_w,
            false,
            |sp| sp.gpu,
        );
        draw_history_series(
            canvas,
            plot,
            hist,
            start_ms,
            span_ms,
            ctx.theme.target_line,
            ctx.f(1.6),
            true,
            |sp| sp.target_temp,
        );
        draw_history_series(
            canvas,
            plot,
            hist,
            start_ms,
            span_ms,
            ctx.theme.fan_line,
            line_w,
            false,
            |sp| Some(f64::from(sp.speed.clamp(0, 100))),
        );

        // Hover crosshair + highlight dots + bottom readout
        let readout_rc = UiRect::new(
            area.left + ctx.s(12),
            area.bottom - ctx.s(22),
            area.right - ctx.s(12),
            area.bottom - ctx.s(4),
        );
        if let Some(hx) = ctx.history_hover_x
            && hx >= plot.left
            && hx <= plot.right
        {
            let ratio =
                (f64::from(hx - plot.left) / f64::from(plot.width().max(1))).clamp(0.0, 1.0);
            let target_ms = start_ms + (ratio * (span_ms as f64)).round() as i64;
            if let Some(sample) = hist
                .iter()
                .min_by_key(|sp| (sp.time.timestamp_millis() - target_ms).abs())
            {
                let sx_ratio = ((sample.time.timestamp_millis() - start_ms) as f64
                    / (span_ms as f64))
                    .clamp(0.0, 1.0);
                let sx = plot.left as f32 + (sx_ratio * f64::from(plot.width())) as f32;
                canvas.draw_dashed_line(
                    (sx, plot.top as f32),
                    (sx, plot.bottom as f32),
                    1.0,
                    ctx.theme.text_muted,
                    200,
                    4.0,
                    3.0,
                );

                // Smooth dots on active hovered sample
                let y_of = |v: f64| {
                    plot.bottom as f32
                        - ((v.clamp(0.0, 100.0) / 100.0) * f64::from(plot.height())) as f32
                };
                if let Some(v) = sample.cpu {
                    canvas.fill_circle(sx, y_of(v), ctx.f(3.8), ctx.theme.cpu_line, 255);
                }
                if let Some(v) = sample.gpu {
                    canvas.fill_circle(sx, y_of(v), ctx.f(3.8), ctx.theme.gpu_line, 255);
                }
                canvas.fill_circle(
                    sx,
                    y_of(f64::from(sample.speed.clamp(0, 100))),
                    ctx.f(3.8),
                    ctx.theme.fan_line,
                    255,
                );

                let tip = format!(
                    "{}   CPU {}   GPU {}   风扇 {}%{}",
                    sample.time.format("%H:%M:%S"),
                    sample
                        .cpu
                        .map_or_else(|| "--".to_owned(), |v| format!("{v:.0}°C")),
                    sample
                        .gpu
                        .map_or_else(|| "--".to_owned(), |v| format!("{v:.0}°C")),
                    sample.speed.clamp(0, 100),
                    sample
                        .actual_rpm
                        .map_or_else(String::new, |r| format!("  ({r} RPM)")),
                );
                canvas.draw_text(
                    &tip,
                    readout_rc,
                    ctx.f(11.5),
                    500,
                    ctx.theme.text_primary,
                    TextHAlign::Left,
                );
                return;
            }
        }

        canvas.draw_text(
            &format!(
                "共 {} 条采样 · 鼠标悬停图表查看历史任意时刻详情",
                hist.len()
            ),
            readout_rc,
            ctx.f(11.5),
            400,
            ctx.theme.text_muted,
            TextHAlign::Left,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_history_series<F>(
        canvas: &mut AaCanvas,
        plot: UiRect,
        hist: &[HistorySample],
        start_ms: i64,
        span_ms: i64,
        color: u32,
        thickness: f32,
        dashed: bool,
        extract: F,
    ) where
        F: Fn(&HistorySample) -> Option<f64>,
    {
        let mut pts: Vec<(f32, f32)> = Vec::new();
        let max_pts = plot.width().max(120) as usize;
        let stride = (hist.len() / max_pts).max(1);
        for (i, sample) in hist.iter().enumerate() {
            if i % stride != 0 && i + 1 != hist.len() {
                continue;
            }
            if let Some(val) = extract(sample) {
                let rx = ((sample.time.timestamp_millis() - start_ms) as f64 / (span_ms as f64))
                    .clamp(0.0, 1.0);
                let ry = (val / 100.0).clamp(0.0, 1.0);
                let x = plot.left as f32 + (rx * f64::from(plot.width())) as f32;
                let y = plot.bottom as f32 - (ry * f64::from(plot.height())) as f32;
                pts.push((x, y));
            } else if pts.len() >= 2 {
                canvas.draw_polyline(&pts, thickness, color, 255, dashed);
                pts.clear();
            } else {
                pts.clear();
            }
        }
        if pts.len() >= 2 {
            canvas.draw_polyline(&pts, thickness, color, 255, dashed);
        }
    }

    fn paint_footer(canvas: &mut AaCanvas, ctx: &PaintContext<'_>) {
        let f = ctx.layout.footer_bar;
        let left_rc = UiRect::new(f.left, f.top, f.left + (f.width() * 58) / 100, f.bottom);
        let right_rc = UiRect::new(left_rc.right + ctx.s(8), f.top, f.right, f.bottom);
        let msg = if ctx.status_message.is_empty() {
            "提示：拖拽曲线节点实时调速 · 松开自动写入并持久保存 · 点击任务栏或右键菜单同步生效"
        } else {
            ctx.status_message
        };
        canvas.draw_text(
            msg,
            left_rc,
            ctx.f(11.5),
            if ctx.status_message.is_empty() {
                400
            } else {
                500
            },
            if ctx.status_message.is_empty() {
                ctx.theme.text_muted
            } else {
                ctx.theme.accent
            },
            TextHAlign::Left,
        );
        canvas.draw_text(
            "Hasee QNLXS / NL5 · PawnIO EC (0x2C/0x2D) · 92°C / 87°C 硬件高温保护",
            right_rc,
            ctx.f(11.5),
            400,
            ctx.theme.text_muted,
            TextHAlign::Right,
        );
    }

    // ---- Custom Fluent AA Control Primitives ----

    #[derive(Clone, Copy)]
    enum BtnTone {
        Accent,
        Secondary,
        Danger,
        Muted,
    }

    fn paint_action_btn(
        canvas: &mut AaCanvas,
        ctx: &PaintContext<'_>,
        rect: UiRect,
        label: &str,
        hovered: bool,
        tone: BtnTone,
    ) {
        let r = ctx.f(6.0);
        let (bg, border, fg) = match tone {
            BtnTone::Accent => (
                if hovered {
                    ctx.theme.accent_hover
                } else {
                    ctx.theme.accent
                },
                ctx.theme.accent,
                ctx.theme.text_on_accent,
            ),
            BtnTone::Secondary => (
                if hovered {
                    ctx.theme.surface_hover
                } else {
                    ctx.theme.surface_subtle
                },
                if hovered {
                    ctx.theme.border_strong
                } else {
                    ctx.theme.border
                },
                ctx.theme.text_primary,
            ),
            BtnTone::Danger => (
                if hovered {
                    ctx.theme.danger
                } else {
                    ctx.theme.danger_soft
                },
                ctx.theme.danger,
                if hovered {
                    ctx.theme.text_on_accent
                } else {
                    ctx.theme.danger
                },
            ),
            BtnTone::Muted => (
                ctx.theme.surface_subtle,
                ctx.theme.border,
                ctx.theme.text_muted,
            ),
        };
        canvas.fill_rounded_rect(rect, r, bg, 255);
        canvas.stroke_rounded_rect(rect, r, border, 1.0, 200);
        canvas.draw_text(label, rect, ctx.f(12.5), 500, fg, TextHAlign::Center);
    }

    fn paint_segment_item(
        canvas: &mut AaCanvas,
        ctx: &PaintContext<'_>,
        rect: UiRect,
        label: &str,
        active: bool,
        hovered: bool,
    ) {
        let r = ctx.f(5.5);
        if active {
            canvas.fill_rounded_rect(rect, r, ctx.theme.card_bg, 255);
            canvas.stroke_rounded_rect(rect, r, ctx.theme.border, 1.0, 220);
        } else if hovered {
            canvas.fill_rounded_rect(rect, r, ctx.theme.surface_hover, 180);
        }
        canvas.draw_text(
            label,
            rect,
            ctx.f(12.0),
            if active { 600 } else { 500 },
            if active {
                ctx.theme.accent
            } else {
                ctx.theme.text_secondary
            },
            TextHAlign::Center,
        );
    }

    fn paint_toggle_pill(
        canvas: &mut AaCanvas,
        ctx: &PaintContext<'_>,
        rect: UiRect,
        label: &str,
        checked: bool,
        hovered: bool,
    ) {
        let r = ctx.f(7.0);
        canvas.fill_rounded_rect(
            rect,
            r,
            if hovered {
                ctx.theme.surface_hover
            } else {
                ctx.theme.surface_subtle
            },
            255,
        );
        canvas.stroke_rounded_rect(
            rect,
            r,
            if checked {
                ctx.theme.accent
            } else {
                ctx.theme.border
            },
            1.0,
            if checked { 160 } else { 220 },
        );

        let sw_w = ctx.s(30);
        let sw_h = ctx.s(16);
        let sw_x = rect.left + ctx.s(8);
        let sw_y = rect.top + (rect.height() - sw_h) / 2;
        let sw_rc = UiRect::from_xywh(sw_x, sw_y, sw_w, sw_h);
        canvas.fill_rounded_rect(
            sw_rc,
            sw_h as f32 * 0.5,
            if checked {
                ctx.theme.accent
            } else {
                ctx.theme.border_strong
            },
            255,
        );
        let knob_r = (sw_h as f32 * 0.5) - ctx.f(2.2);
        let knob_x = if checked {
            sw_rc.right as f32 - sw_h as f32 * 0.5
        } else {
            sw_rc.left as f32 + sw_h as f32 * 0.5
        };
        let knob_y = (sw_rc.top + sw_rc.bottom) as f32 * 0.5;
        canvas.fill_circle(knob_x, knob_y, knob_r, 0x00FF_FFFF, 255);

        canvas.draw_text(
            label,
            UiRect::new(
                sw_rc.right + ctx.s(6),
                rect.top,
                rect.right - ctx.s(6),
                rect.bottom,
            ),
            ctx.f(12.0),
            500,
            if checked {
                ctx.theme.text_primary
            } else {
                ctx.theme.text_secondary
            },
            TextHAlign::Left,
        );
    }

    fn paint_manual_slider(
        canvas: &mut AaCanvas,
        ctx: &PaintContext<'_>,
        rect: UiRect,
        value: i32,
        enabled: bool,
        hovered: bool,
    ) {
        let pad = ctx.s(8);
        let x0 = rect.left + pad;
        let x1 = (rect.right - pad).max(x0 + 1);
        let mid_y = (rect.top + rect.bottom) / 2;
        let track_h = ctx.s(5).max(4);
        let track = UiRect::new(x0, mid_y - track_h / 2, x1, mid_y + track_h / 2);
        let track_r = track.height() as f32 * 0.5;
        canvas.fill_rounded_rect(track, track_r, ctx.theme.bar_track, 255);

        let ratio = (f32::from(value.clamp(0, 100) as u8)) / 100.0;
        let thumb_x = x0 as f32 + ratio * (x1 - x0) as f32;
        let fill_col = if enabled {
            ctx.theme.accent
        } else {
            ctx.theme.text_muted
        };
        let fill_right = (thumb_x.round() as i32).clamp(x0, x1);
        if fill_right > x0 {
            canvas.fill_rounded_rect(
                UiRect::new(x0, track.top, fill_right, track.bottom),
                track_r,
                fill_col,
                255,
            );
        }

        if hovered && enabled {
            canvas.fill_circle(thumb_x, mid_y as f32, ctx.f(11.0), fill_col, 42);
        }
        let thumb_r = if hovered { ctx.f(6.5) } else { ctx.f(5.5) };
        canvas.fill_circle(thumb_x, mid_y as f32, thumb_r, ctx.theme.card_bg, 255);
        canvas.stroke_circle(thumb_x, mid_y as f32, thumb_r, ctx.f(2.2), fill_col, 255);
    }

    fn temp_color(theme: FanTheme, temp: Option<f64>, warn: f64, danger: f64) -> u32 {
        match temp {
            Some(t) if t >= danger => theme.danger,
            Some(t) if t >= warn => theme.warn,
            Some(_) => theme.text_primary,
            None => theme.text_muted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{UiRect, clamp_dragged_point, curve_plot_rect, temp_speed_to_xy, xy_to_temp_speed};

    #[test]
    fn curve_coordinate_roundtrip_and_drag_clamping() {
        let canvas = UiRect::new(0, 0, 500, 300);
        let plot = curve_plot_rect(canvas, 96);
        let (x, y) = temp_speed_to_xy(plot, 65.0, 50.0);
        let (t, s) = xy_to_temp_speed(plot, x, y);
        assert!((t - 65.0).abs() <= 0.6);
        assert!((s - 50.0).abs() <= 1.0);

        let curve = vec![
            [40.0, 20.0],
            [55.0, 35.0],
            [70.0, 55.0],
            [80.0, 80.0],
            [90.0, 100.0],
        ];
        let p = clamp_dragged_point(&curve, 2, 99.0, 120.0);
        assert_eq!(p, [79.5, 100.0]);
        let p_low = clamp_dragged_point(&curve, 2, 40.0, -10.0);
        assert_eq!(p_low, [55.5, 0.0]);
    }
}
