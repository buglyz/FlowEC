//! Double-buffered GDI rendering for telemetry cards, interactive 5-point fan curve canvas,
//! and multi-series real-time temperature/fan history chart.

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
        left: scale_dpi(38, dpi),
        top: scale_dpi(18, dpi),
        right: scale_dpi(14, dpi),
        bottom: scale_dpi(24, dpi),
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
    let hit_r = scale_dpi(11, dpi);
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
    use windows::Win32::Foundation::{COLORREF, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        CreatePen, CreateSolidBrush, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
        DT_SINGLELINE, DT_VCENTER, DeleteObject, Ellipse, HDC, HFONT, PS_DASH, PS_SOLID, Polygon,
        Polyline, SelectObject, SetBkMode, TRANSPARENT,
    };

    use crate::ecc::types::{CONTROL_MODE_TARGET, FanPanelState, HistorySample, Point};
    use crate::ui::fan_wnd::layout::{FanLayout, UiRect};
    use crate::ui::fan_wnd::theme::FanTheme;
    use crate::ui::fan_wnd::theme::gdi::{draw_card, draw_line, draw_text, fill_rect_solid};
    use crate::win32::scale_dpi;

    use super::{curve_plot_rect, temp_speed_to_xy};

    pub struct PaintFonts {
        pub title: HFONT,
        pub metric: HFONT,
        pub body: HFONT,
        pub small: HFONT,
    }

    pub struct PaintContext<'a> {
        pub dc: HDC,
        pub client_w: i32,
        pub client_h: i32,
        pub dpi: i32,
        pub theme: FanTheme,
        pub fonts: &'a PaintFonts,
        pub layout: &'a FanLayout,
        pub state: &'a FanPanelState,
        pub working_curve: &'a [Point],
        pub dragging_point: Option<usize>,
        pub hovered_point: Option<usize>,
        pub history_hover_x: Option<i32>,
        pub history_minutes: i32,
        pub status_message: &'a str,
    }

    pub fn paint_window(ctx: &PaintContext<'_>) {
        let s = |px: i32| scale_dpi(px, ctx.dpi);
        let full = RECT {
            left: 0,
            top: 0,
            right: ctx.client_w,
            bottom: ctx.client_h,
        };
        fill_rect_solid(ctx.dc, full, ctx.theme.window_bg);

        paint_header(ctx);
        paint_metric_cards(ctx);

        let r = s(8);
        draw_card(
            ctx.dc,
            ctx.layout.left_card.to_win32(),
            ctx.theme.card_bg,
            ctx.theme.border,
            r,
        );
        draw_card(
            ctx.dc,
            ctx.layout.right_card.to_win32(),
            ctx.theme.card_bg,
            ctx.theme.border,
            r,
        );

        paint_curve_section(ctx);
        paint_point_headers(ctx);
        paint_status_banner(ctx);
        paint_history_section(ctx);
    }

    fn paint_header(ctx: &PaintContext<'_>) {
        let s = |px: i32| scale_dpi(px, ctx.dpi);
        let hrc = ctx.layout.header_title;
        let title_rc = RECT {
            left: hrc.left,
            top: hrc.top,
            right: hrc.left + s(270),
            bottom: hrc.bottom,
        };
        draw_text(
            ctx.dc,
            ctx.fonts.title,
            "TrafficMonitor-ECC 风扇控制",
            title_rc,
            ctx.theme.text_primary,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        let (status_txt, status_col) = if ctx.state.oem_released {
            ("● 原厂 EC 接管中".to_owned(), ctx.theme.warn)
        } else if !ctx.state.hardware_ready {
            let reason = ctx
                .state
                .hardware_error
                .as_deref()
                .unwrap_or("PawnIO 未就绪");
            (format!("● {reason}"), ctx.theme.danger)
        } else {
            let ago = (Local::now() - ctx.state.latest.last_ec_write)
                .num_seconds()
                .max(0);
            (
                format!("● PawnIO 已就绪 · 0x2C/0x2D · 上次写入 {ago}s 前"),
                ctx.theme.ok,
            )
        };
        let badge_rc = RECT {
            left: title_rc.right + s(4),
            top: hrc.top,
            right: hrc.right,
            bottom: hrc.bottom,
        };
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            &status_txt,
            badge_rc,
            status_col,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }

    fn paint_metric_cards(ctx: &PaintContext<'_>) {
        let s = |px: i32| scale_dpi(px, ctx.dpi);
        let rad = s(8);
        let (cpu_avg, cpu_max) = temp_stats(&ctx.state.history, |h| h.cpu);
        let (gpu_avg, gpu_max) = temp_stats(&ctx.state.history, |h| h.gpu);

        // Card 0: CPU Temp
        let c0 = ctx.layout.metric_cards[0];
        draw_card(
            ctx.dc,
            c0.to_win32(),
            ctx.theme.card_bg,
            ctx.theme.border,
            rad,
        );
        let cpu_val = ctx
            .state
            .latest
            .cpu
            .map(|v| format!("{v:.0} °C"))
            .unwrap_or_else(|| "-- °C".to_owned());
        let cpu_foot = match (cpu_avg, cpu_max) {
            (Some(a), Some(m)) => format!("均 {a:.0}°C · 峰 {m:.0}°C"),
            _ => "等待采样".to_owned(),
        };
        paint_simple_metric(
            ctx,
            c0,
            "CPU 温度 (EC 0x58)",
            &cpu_val,
            temp_color(ctx.theme, ctx.state.latest.cpu),
            &cpu_foot,
        );

        // Card 1: GPU Temp
        let c1 = ctx.layout.metric_cards[1];
        draw_card(
            ctx.dc,
            c1.to_win32(),
            ctx.theme.card_bg,
            ctx.theme.border,
            rad,
        );
        let gpu_val = ctx
            .state
            .latest
            .gpu
            .map(|v| format!("{v:.0} °C"))
            .unwrap_or_else(|| "-- °C".to_owned());
        let gpu_foot = match (gpu_avg, gpu_max) {
            (Some(a), Some(m)) => format!("均 {a:.0}°C · 峰 {m:.0}°C"),
            _ => "等待采样".to_owned(),
        };
        paint_simple_metric(
            ctx,
            c1,
            "GPU 温度",
            &gpu_val,
            temp_color(ctx.theme, ctx.state.latest.gpu),
            &gpu_foot,
        );

        // Card 2: Target / Combined Temp
        let c2 = ctx.layout.metric_cards[2];
        draw_card(
            ctx.dc,
            c2.to_win32(),
            ctx.theme.card_bg,
            ctx.theme.border,
            rad,
        );
        let target_val = ctx
            .state
            .latest
            .target_temp
            .map(|v| format!("{v:.0} °C"))
            .unwrap_or_else(|| "-- °C".to_owned());
        let target_foot = if ctx.state.config.control_mode == CONTROL_MODE_TARGET {
            format!("较高值 · 设定 {:.0}°C", ctx.state.config.target_temp)
        } else {
            format!("策略：{}", strategy_short(&ctx.state.config.strategy))
        };
        paint_simple_metric(
            ctx,
            c2,
            "控制参考温度",
            &target_val,
            temp_color(ctx.theme, ctx.state.latest.target_temp),
            &target_foot,
        );

        // Card 3: Fan Speed + RPM + Progress Bar
        let c3 = ctx.layout.metric_cards[3];
        draw_card(
            ctx.dc,
            c3.to_win32(),
            ctx.theme.card_bg,
            ctx.theme.border,
            rad,
        );
        let p = s(10);
        let mode_str = friendly_mode(&ctx.state.latest.mode, ctx.state.oem_released);
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            &format!("风扇上限 · {mode_str}"),
            RECT {
                left: c3.left + p,
                top: c3.top + s(7),
                right: c3.right - p,
                bottom: c3.top + s(23),
            },
            ctx.theme.text_secondary,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        let (spd_txt, spd_pct) = if ctx.state.oem_released {
            ("原厂".to_owned(), 0)
        } else {
            match ctx.state.latest.speed {
                Some(v) if v >= 0xFF => ("保护".to_owned(), 100),
                Some(v) => (format!("{v}%"), v.clamp(0, 100)),
                None => ("--".to_owned(), 0),
            }
        };
        draw_text(
            ctx.dc,
            ctx.fonts.metric,
            &spd_txt,
            RECT {
                left: c3.left + p,
                top: c3.top + s(24),
                right: c3.left + s(112),
                bottom: c3.top + s(56),
            },
            ctx.theme.accent,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        let rpm_txt = match (ctx.state.cpu_rpm, ctx.state.gpu_rpm) {
            (Some(c), Some(g)) => format!("CPU {c} / GPU {g} RPM"),
            (Some(c), None) => format!("{c} RPM"),
            (None, Some(g)) => format!("{g} RPM"),
            (None, None) => "RPM --".to_owned(),
        };
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            &rpm_txt,
            RECT {
                left: c3.left + s(108),
                top: c3.top + s(32),
                right: c3.right - p,
                bottom: c3.top + s(52),
            },
            ctx.theme.text_secondary,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        let bar_y = c3.bottom - s(13);
        let bar_h = s(5);
        let track = RECT {
            left: c3.left + p,
            top: bar_y,
            right: c3.right - p,
            bottom: bar_y + bar_h,
        };
        fill_rect_solid(ctx.dc, track, ctx.theme.bar_track);
        let fill_w = ((track.right - track.left) * spd_pct) / 100;
        if fill_w > 0 {
            fill_rect_solid(
                ctx.dc,
                RECT {
                    left: track.left,
                    top: track.top,
                    right: track.left + fill_w,
                    bottom: track.bottom,
                },
                ctx.theme.accent,
            );
        }
    }

    fn paint_simple_metric(
        ctx: &PaintContext<'_>,
        card: UiRect,
        label: &str,
        value: &str,
        value_color: u32,
        foot: &str,
    ) {
        let s = |px: i32| scale_dpi(px, ctx.dpi);
        let p = s(10);
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            label,
            RECT {
                left: card.left + p,
                top: card.top + s(7),
                right: card.right - p,
                bottom: card.top + s(23),
            },
            ctx.theme.text_secondary,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        draw_text(
            ctx.dc,
            ctx.fonts.metric,
            value,
            RECT {
                left: card.left + p,
                top: card.top + s(24),
                right: card.right - p,
                bottom: card.top + s(56),
            },
            value_color,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            foot,
            RECT {
                left: card.left + p,
                top: card.bottom - s(22),
                right: card.right - p,
                bottom: card.bottom - s(5),
            },
            ctx.theme.text_muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }

    fn paint_curve_section(ctx: &PaintContext<'_>) {
        let s = |px: i32| scale_dpi(px, ctx.dpi);
        let canvas = ctx.layout.curve_canvas;
        draw_card(
            ctx.dc,
            canvas.to_win32(),
            ctx.theme.canvas_bg,
            ctx.theme.border,
            s(6),
        );

        let plot = curve_plot_rect(canvas, ctx.dpi);

        // Horizontal grid (0%..100% step 20%)
        for pct in (0..=100).step_by(20) {
            let (_, y) = temp_speed_to_xy(plot, 30.0, f64::from(pct));
            draw_line(
                ctx.dc,
                (plot.left, y),
                (plot.right, y),
                ctx.theme.grid_line,
                1,
                false,
            );
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                &format!("{pct}%"),
                RECT {
                    left: canvas.left + s(2),
                    top: y - s(8),
                    right: plot.left - s(4),
                    bottom: y + s(8),
                },
                ctx.theme.text_muted,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // Vertical grid (30°C..100°C step 10°C)
        for deg in (30..=100).step_by(10) {
            let (x, _) = temp_speed_to_xy(plot, f64::from(deg), 0.0);
            draw_line(
                ctx.dc,
                (x, plot.top),
                (x, plot.bottom),
                ctx.theme.grid_line,
                1,
                false,
            );
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                &format!("{deg}°"),
                RECT {
                    left: x - s(16),
                    top: plot.bottom + s(3),
                    right: x + s(16),
                    bottom: canvas.bottom - s(2),
                },
                ctx.theme.text_muted,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        let curve = ctx.working_curve;
        if curve.len() >= 2 {
            // Area fill under curve
            let mut poly = Vec::with_capacity(curve.len() + 4);
            let (first_x, first_y) = temp_speed_to_xy(plot, curve[0][0], curve[0][1]);
            let (last_x, last_y) =
                temp_speed_to_xy(plot, curve[curve.len() - 1][0], curve[curve.len() - 1][1]);
            poly.push(POINT {
                x: plot.left,
                y: plot.bottom,
            });
            poly.push(POINT {
                x: plot.left,
                y: first_y,
            });
            for &[t, sp] in curve {
                let (px, py) = temp_speed_to_xy(plot, t, sp);
                poly.push(POINT { x: px, y: py });
            }
            poly.push(POINT {
                x: plot.right,
                y: last_y,
            });
            poly.push(POINT {
                x: plot.right,
                y: plot.bottom,
            });
            // SAFETY: Drawing polygon on valid DC with temporary brush/pen.
            unsafe {
                let brush = CreateSolidBrush(COLORREF(ctx.theme.accent_soft));
                let pen = CreatePen(PS_SOLID, 1, COLORREF(ctx.theme.accent_soft));
                let old_b = SelectObject(ctx.dc, brush);
                let old_p = SelectObject(ctx.dc, pen);
                let _ = Polygon(ctx.dc, &poly);
                SelectObject(ctx.dc, old_p);
                SelectObject(ctx.dc, old_b);
                let _ = DeleteObject(pen);
                let _ = DeleteObject(brush);
            }

            // Extended polyline from 30°C to 100°C
            let mut line_pts = Vec::with_capacity(curve.len() + 2);
            line_pts.push(POINT {
                x: plot.left,
                y: first_y,
            });
            for &[t, sp] in curve {
                let (px, py) = temp_speed_to_xy(plot, t, sp);
                line_pts.push(POINT { x: px, y: py });
            }
            line_pts.push(POINT {
                x: plot.right,
                y: last_y,
            });
            let _ = first_x;
            let _ = last_x;
            // SAFETY: Drawing curve polyline with 2px accent pen.
            unsafe {
                let pen = CreatePen(PS_SOLID, s(2).max(2), COLORREF(ctx.theme.accent));
                let old_p = SelectObject(ctx.dc, pen);
                let _ = Polyline(ctx.dc, &line_pts);
                SelectObject(ctx.dc, old_p);
                let _ = DeleteObject(pen);
            }
        }

        // Current temperature vertical marker
        if let Some(cur_t) = ctx.state.latest.target_temp {
            let (cx, _) = temp_speed_to_xy(plot, cur_t, 50.0);
            draw_line(
                ctx.dc,
                (cx, plot.top),
                (cx, plot.bottom),
                ctx.theme.target_line,
                1,
                true,
            );
            let label = format!("当前 {cur_t:.0}°C");
            let lx = (cx + s(4)).min(plot.right - s(64));
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                &label,
                RECT {
                    left: lx,
                    top: plot.top + s(2),
                    right: lx + s(64),
                    bottom: plot.top + s(18),
                },
                ctx.theme.target_line,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // Control point handles + labels
        for (idx, &[t, sp]) in curve.iter().enumerate() {
            let (px, py) = temp_speed_to_xy(plot, t, sp);
            let active = ctx.dragging_point == Some(idx) || ctx.hovered_point == Some(idx);
            let rad = if active { s(7) } else { s(5) };
            // SAFETY: Drawing circular control handle with accent border.
            unsafe {
                let pen = CreatePen(PS_SOLID, s(2).max(2), COLORREF(ctx.theme.accent));
                let fill = if active {
                    ctx.theme.accent
                } else {
                    ctx.theme.card_bg
                };
                let brush = CreateSolidBrush(COLORREF(fill));
                let old_p = SelectObject(ctx.dc, pen);
                let old_b = SelectObject(ctx.dc, brush);
                let _ = Ellipse(ctx.dc, px - rad, py - rad, px + rad, py + rad);
                SelectObject(ctx.dc, old_b);
                SelectObject(ctx.dc, old_p);
                let _ = DeleteObject(brush);
                let _ = DeleteObject(pen);
            }

            let lbl = format!("{t:.0}°/{sp:.0}%");
            let l_left = (px - s(28)).clamp(plot.left, plot.right - s(56));
            let l_top = if py - s(22) >= plot.top {
                py - s(22)
            } else {
                py + s(8)
            };
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                &lbl,
                RECT {
                    left: l_left,
                    top: l_top,
                    right: l_left + s(58),
                    bottom: l_top + s(16),
                },
                if active {
                    ctx.theme.text_primary
                } else {
                    ctx.theme.text_secondary
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // Mode overlay notice if curve is inactive
        if ctx.state.oem_released
            || ctx.state.config.manual_enabled
            || ctx.state.config.control_mode == CONTROL_MODE_TARGET
        {
            let note = if ctx.state.oem_released {
                "原厂 EC 接管中，曲线暂不生效"
            } else if ctx.state.config.manual_enabled {
                "手动锁定优先，曲线暂不参与调速"
            } else {
                "目标温度模式运行中，曲线已保留但不参与调速"
            };
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                note,
                RECT {
                    left: plot.left + s(4),
                    top: plot.bottom - s(18),
                    right: plot.right - s(4),
                    bottom: plot.bottom - s(2),
                },
                ctx.theme.warn,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
    }

    fn paint_point_headers(ctx: &PaintContext<'_>) {
        for (i, rc) in ctx.layout.point_headers.iter().enumerate() {
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                &format!("P{} (°C / %)", i + 1),
                rc.to_win32(),
                ctx.theme.text_secondary,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }

    fn paint_status_banner(ctx: &PaintContext<'_>) {
        let msg = if !ctx.status_message.is_empty() {
            ctx.status_message
        } else {
            "提示：可直接拖拽画布节点 P1–P5 或修改下方数字，配置自动保存到 config.json"
        };
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            msg,
            ctx.layout.status_banner.to_win32(),
            ctx.theme.text_muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }

    fn paint_history_section(ctx: &PaintContext<'_>) {
        let s = |px: i32| scale_dpi(px, ctx.dpi);
        let canvas = ctx.layout.history_canvas;
        draw_card(
            ctx.dc,
            canvas.to_win32(),
            ctx.theme.canvas_bg,
            ctx.theme.border,
            s(6),
        );

        // Legend bar at top of history canvas
        let leg_y = canvas.top + s(6);
        let leg_h = s(18);
        let mut lx = canvas.left + s(12);
        let items = [
            ("CPU", ctx.theme.cpu_line, false),
            ("GPU", ctx.theme.gpu_line, false),
            ("目标温度", ctx.theme.target_line, true),
            ("风扇上限", ctx.theme.fan_line, false),
        ];
        for (name, col, dashed) in items {
            let mid_y = leg_y + leg_h / 2;
            draw_line(
                ctx.dc,
                (lx, mid_y),
                (lx + s(14), mid_y),
                col,
                s(2).max(2),
                dashed,
            );
            lx += s(18);
            let txt_w = s(56);
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                name,
                RECT {
                    left: lx,
                    top: leg_y,
                    right: lx + txt_w,
                    bottom: leg_y + leg_h,
                },
                ctx.theme.text_secondary,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            lx += txt_w;
        }
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            "纵轴: °C / %",
            RECT {
                left: canvas.right - s(92),
                top: leg_y,
                right: canvas.right - s(10),
                bottom: leg_y + leg_h,
            },
            ctx.theme.text_muted,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        let plot = UiRect::new(
            canvas.left + s(34),
            leg_y + leg_h + s(8),
            (canvas.right - s(12)).max(canvas.left + s(60)),
            (canvas.bottom - s(42)).max(leg_y + leg_h + s(40)),
        );

        // Horizontal grid 0..100 step 20
        for val in (0..=100).step_by(20) {
            let y = plot.bottom - (plot.height() * val) / 100;
            draw_line(
                ctx.dc,
                (plot.left, y),
                (plot.right, y),
                ctx.theme.grid_line,
                1,
                false,
            );
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                &val.to_string(),
                RECT {
                    left: canvas.left + s(2),
                    top: y - s(8),
                    right: plot.left - s(5),
                    bottom: y + s(8),
                },
                ctx.theme.text_muted,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        let hist = &ctx.state.history;
        let now_ms = Local::now().timestamp_millis();
        let span_ms = (i64::from(ctx.history_minutes.max(1)) * 60 * 1000).max(60_000);
        let start_ms = now_ms - span_ms;

        // Time axis ticks (5 ticks)
        for i in 0..=4 {
            let ratio = f64::from(i) / 4.0;
            let x = plot.left + (ratio * f64::from(plot.width())).round() as i32;
            draw_line(
                ctx.dc,
                (x, plot.top),
                (x, plot.bottom),
                ctx.theme.grid_line,
                1,
                false,
            );
            let ts = start_ms + (ratio * (span_ms as f64)).round() as i64;
            let label = chrono::DateTime::from_timestamp_millis(ts)
                .map(|dt| dt.with_timezone(&Local).format("%H:%M:%S").to_string())
                .unwrap_or_default();
            let align = if i == 0 {
                DT_LEFT
            } else if i == 4 {
                DT_RIGHT
            } else {
                DT_CENTER
            };
            let box_l = if i == 0 {
                x
            } else if i == 4 {
                x - s(64)
            } else {
                x - s(32)
            };
            draw_text(
                ctx.dc,
                ctx.fonts.small,
                &label,
                RECT {
                    left: box_l,
                    top: plot.bottom + s(3),
                    right: box_l + s(64),
                    bottom: plot.bottom + s(19),
                },
                ctx.theme.text_muted,
                align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        if hist.len() >= 2 {
            let step = (hist.len() / (plot.width().max(1) as usize)).max(1);
            draw_series(
                ctx.dc,
                plot,
                hist,
                start_ms,
                span_ms,
                step,
                ctx.theme.cpu_line,
                2,
                false,
                |h| h.cpu,
            );
            draw_series(
                ctx.dc,
                plot,
                hist,
                start_ms,
                span_ms,
                step,
                ctx.theme.gpu_line,
                2,
                false,
                |h| h.gpu,
            );
            draw_series(
                ctx.dc,
                plot,
                hist,
                start_ms,
                span_ms,
                step,
                ctx.theme.target_line,
                1,
                true,
                |h| h.target_temp,
            );
            draw_series(
                ctx.dc,
                plot,
                hist,
                start_ms,
                span_ms,
                step,
                ctx.theme.fan_line,
                2,
                false,
                |h| Some(f64::from(h.speed.clamp(0, 100))),
            );
        } else {
            draw_text(
                ctx.dc,
                ctx.fonts.body,
                "正在采集实时温度与风扇样本…",
                plot.to_win32(),
                ctx.theme.text_muted,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // Hover crosshair & readout
        if let Some(hx) = ctx.history_hover_x
            && hx >= plot.left
            && hx <= plot.right
            && !hist.is_empty()
        {
            let ratio = f64::from(hx - plot.left) / f64::from(plot.width().max(1));
            let target_ms = start_ms + (ratio * (span_ms as f64)).round() as i64;
            if let Some(sample) = hist
                .iter()
                .min_by_key(|h| (h.time.timestamp_millis() - target_ms).abs())
            {
                let sx_ratio = ((sample.time.timestamp_millis() - start_ms) as f64
                    / (span_ms as f64))
                    .clamp(0.0, 1.0);
                let sx = plot.left + (sx_ratio * f64::from(plot.width())).round() as i32;
                draw_line(
                    ctx.dc,
                    (sx, plot.top),
                    (sx, plot.bottom),
                    ctx.theme.text_muted,
                    1,
                    true,
                );

                let tip = format!(
                    "{}  CPU {}  GPU {}  风扇 {}%{}",
                    sample.time.format("%H:%M:%S"),
                    sample
                        .cpu
                        .map(|v| format!("{v:.0}°"))
                        .unwrap_or_else(|| "--".to_owned()),
                    sample
                        .gpu
                        .map(|v| format!("{v:.0}°"))
                        .unwrap_or_else(|| "--".to_owned()),
                    sample.speed.clamp(0, 100),
                    sample
                        .actual_rpm
                        .map(|r| format!(" ({r} RPM)"))
                        .unwrap_or_default()
                );
                let tip_rc = RECT {
                    left: plot.left + s(6),
                    top: plot.top + s(4),
                    right: plot.right - s(6),
                    bottom: plot.top + s(22),
                };
                draw_text(
                    ctx.dc,
                    ctx.fonts.small,
                    &tip,
                    tip_rc,
                    ctx.theme.text_primary,
                    DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                );
            }
        }

        // Footer summary
        let foot_y = canvas.bottom - s(20);
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            &format!("共 {} 样本 · 回溯 {} 分钟", hist.len(), ctx.history_minutes),
            RECT {
                left: canvas.left + s(12),
                top: foot_y,
                right: canvas.left + s(220),
                bottom: canvas.bottom - s(4),
            },
            ctx.theme.text_muted,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        draw_text(
            ctx.dc,
            ctx.fonts.small,
            "退出自动退还固件 0xFF",
            RECT {
                left: canvas.right - s(160),
                top: foot_y,
                right: canvas.right - s(12),
                bottom: canvas.bottom - s(4),
            },
            ctx.theme.text_muted,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_series<F>(
        dc: HDC,
        plot: UiRect,
        hist: &[HistorySample],
        start_ms: i64,
        span_ms: i64,
        step: usize,
        color: u32,
        width: i32,
        dashed: bool,
        getter: F,
    ) where
        F: Fn(&HistorySample) -> Option<f64>,
    {
        let mut pts = Vec::with_capacity(hist.len() / step + 2);
        let style = if dashed { PS_DASH } else { PS_SOLID };
        // SAFETY: Drawing polyline segments with temporary GDI pen.
        unsafe {
            let pen = CreatePen(style, width, COLORREF(color));
            let old_p = SelectObject(dc, pen);
            SetBkMode(dc, TRANSPARENT);
            for (idx, sample) in hist.iter().enumerate() {
                if !idx.is_multiple_of(step) && idx + 1 != hist.len() {
                    continue;
                }
                if let Some(val) = getter(sample) {
                    let rx = ((sample.time.timestamp_millis() - start_ms) as f64
                        / (span_ms as f64))
                        .clamp(0.0, 1.0);
                    let ry = (val / 100.0).clamp(0.0, 1.0);
                    let x = plot.left + (rx * f64::from(plot.width())).round() as i32;
                    let y = plot.bottom - (ry * f64::from(plot.height())).round() as i32;
                    pts.push(POINT { x, y });
                } else if pts.len() >= 2 {
                    let _ = Polyline(dc, &pts);
                    pts.clear();
                } else {
                    pts.clear();
                }
            }
            if pts.len() >= 2 {
                let _ = Polyline(dc, &pts);
            }
            SelectObject(dc, old_p);
            let _ = DeleteObject(pen);
        }
    }

    fn temp_stats<F>(hist: &[HistorySample], getter: F) -> (Option<f64>, Option<f64>)
    where
        F: Fn(&HistorySample) -> Option<f64>,
    {
        let mut sum = 0.0;
        let mut count = 0usize;
        let mut max_v = f64::NEG_INFINITY;
        for sample in hist {
            if let Some(v) = getter(sample) {
                sum += v;
                count += 1;
                if v > max_v {
                    max_v = v;
                }
            }
        }
        if count == 0 {
            (None, None)
        } else {
            (Some(sum / (count as f64)), Some(max_v))
        }
    }

    fn temp_color(theme: FanTheme, temp: Option<f64>) -> u32 {
        match temp {
            Some(v) if v >= 80.0 => theme.danger,
            Some(v) if v >= 65.0 => theme.warn,
            _ => theme.text_primary,
        }
    }

    fn strategy_short(key: &str) -> &'static str {
        match key {
            "max" => "最大值",
            "cpu" => "仅 CPU",
            "gpu" => "仅 GPU",
            _ => "加权",
        }
    }

    fn friendly_mode(mode: &str, oem_released: bool) -> String {
        if oem_released || mode == "oem" {
            return "原厂接管".to_owned();
        }
        if let Some(strat) = mode.strip_prefix("auto:") {
            return format!("曲线 · {}", strategy_short(strat));
        }
        match mode {
            "target" => "目标温控".to_owned(),
            "manual" => "手动锁定".to_owned(),
            "safety" => "高温保护".to_owned(),
            "init" => "初始化".to_owned(),
            _ => "自动".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_coordinate_roundtrip_and_drag_clamping() {
        let canvas = UiRect::new(0, 0, 500, 260);
        let plot = curve_plot_rect(canvas, 96);
        let (x, y) = temp_speed_to_xy(plot, 65.0, 50.0);
        let (t, s) = xy_to_temp_speed(plot, x, y);
        assert!((t - 65.0).abs() <= 0.3);
        assert!((s - 50.0).abs() <= 1.0);

        let curve = [
            [40.0, 20.0],
            [55.0, 40.0],
            [70.0, 60.0],
            [80.0, 85.0],
            [90.0, 100.0],
        ];
        assert_eq!(hit_test_curve_point(canvas, 96, &curve, x, y), None);
        let (px, py) = temp_speed_to_xy(plot, 55.0, 40.0);
        assert_eq!(
            hit_test_curve_point(canvas, 96, &curve, px + 2, py - 2),
            Some(1)
        );

        let clamped = clamp_dragged_point(&curve, 1, 75.0, 120.0);
        assert_eq!(clamped[0], 69.5);
        assert_eq!(clamped[1], 100.0);
    }
}
