//! Crisp 32-bit BGRA anti-aliased + DirectWrite embedded plots (5-point draggable fan curve
//! and 4-series real-time temperature/fan history chart) inside the native Options Fan tab.

use crate::ecc::types::{CURVE_SPEED_MAX, CURVE_SPEED_MIN, CURVE_TEMP_MAX, CURVE_TEMP_MIN, Point};
use crate::win32::scale_dpi;

#[derive(Debug, Clone, Copy, Default)]
pub struct PlotRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PlotRect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }
}

pub fn curve_plot_rect(w: i32, h: i32, dpi: i32) -> PlotRect {
    let ml = scale_dpi(34, dpi);
    let mt = scale_dpi(12, dpi);
    let mr = scale_dpi(12, dpi);
    let mb = scale_dpi(20, dpi);
    PlotRect::new(ml, mt, (w - mr).max(ml + 20), (h - mb).max(mt + 20))
}

pub fn temp_speed_to_xy(plot: PlotRect, temp: f64, speed: f64) -> (i32, i32) {
    let tx = ((temp - CURVE_TEMP_MIN) / (CURVE_TEMP_MAX - CURVE_TEMP_MIN)).clamp(0.0, 1.0);
    let sy = ((speed - CURVE_SPEED_MIN) / (CURVE_SPEED_MAX - CURVE_SPEED_MIN)).clamp(0.0, 1.0);
    let x = plot.left + (tx * f64::from(plot.width())).round() as i32;
    let y = plot.bottom - (sy * f64::from(plot.height())).round() as i32;
    (x, y)
}

pub fn xy_to_temp_speed(plot: PlotRect, x: i32, y: i32) -> (f64, f64) {
    let w = plot.width().max(1) as f64;
    let h = plot.height().max(1) as f64;
    let tx = (f64::from(x - plot.left) / w).clamp(0.0, 1.0);
    let sy = (f64::from(plot.bottom - y) / h).clamp(0.0, 1.0);
    let temp = ((CURVE_TEMP_MIN + tx * (CURVE_TEMP_MAX - CURVE_TEMP_MIN)) * 10.0).round() / 10.0;
    let speed = (CURVE_SPEED_MIN + sy * (CURVE_SPEED_MAX - CURVE_SPEED_MIN)).round();
    (temp, speed)
}

pub fn hit_test_curve_point(
    w: i32,
    h: i32,
    dpi: i32,
    curve: &[Point],
    mx: i32,
    my: i32,
) -> Option<usize> {
    let plot = curve_plot_rect(w, h, dpi);
    let hit_r = scale_dpi(10, dpi);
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
pub mod render {
    use std::ffi::c_void;

    use chrono::Local;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SRCCOPY, SelectObject,
    };

    use crate::ecc::types::{HistorySample, Point};
    use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px};
    use crate::ui::surface_draw::{fill_rounded_rect, stroke_rounded_rect};
    use crate::ui::theme::{
        ACCENT, BG_PAPER, BG_SURFACE, BORDER_SUBTLE, CHART_CPU, CHART_FAN, CHART_GPU,
        CHART_TARGET, CHART_WARN_BG, DIVIDER, TEXT_MUTED, TEXT_PRIMARY, UI_FONT_FAMILY,
    };
    use crate::win32::scale_dpi;

    use super::{PlotRect, curve_plot_rect, temp_speed_to_xy};

    const FONT_FAMILY: &str = UI_FONT_FAMILY;
    const COL_BG: u32 = BG_SURFACE;
    const COL_GRID: u32 = DIVIDER;
    const COL_AXIS: u32 = TEXT_MUTED;
    const COL_TEXT: u32 = TEXT_PRIMARY;
    const COL_ACCENT: u32 = ACCENT;
    const COL_CPU: u32 = CHART_CPU;
    const COL_GPU: u32 = CHART_GPU;
    const COL_TARGET: u32 = CHART_TARGET;
    const COL_FAN: u32 = CHART_FAN;
    const COL_WARN_BG: u32 = CHART_WARN_BG;

    pub struct PlotCanvas {
        target_dc: HDC,
        mem_dc: HDC,
        bitmap: HBITMAP,
        old_obj: HGDIOBJ,
        pixels: *mut u8,
        width: i32,
        height: i32,
    }

    impl PlotCanvas {
        pub fn new(target_dc: HDC, width: i32, height: i32) -> Option<Self> {
            if width <= 0 || height <= 0 {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            // SAFETY: Creating top-down 32-bit BGRA DIB section matched to `target_dc`.
            unsafe {
                let mem_dc = CreateCompatibleDC(target_dc);
                if mem_dc.is_invalid() {
                    return None;
                }
                let Ok(bitmap) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                else {
                    let _ = DeleteDC(mem_dc);
                    return None;
                };
                if bitmap.is_invalid() || bits.is_null() {
                    let _ = DeleteObject(bitmap);
                    let _ = DeleteDC(mem_dc);
                    return None;
                }
                let old_obj = SelectObject(mem_dc, bitmap);
                Some(Self {
                    target_dc,
                    mem_dc,
                    bitmap,
                    old_obj,
                    pixels: bits.cast::<u8>(),
                    width,
                    height,
                })
            }
        }

        fn slice_mut(&mut self) -> &mut [u8] {
            let len = (self.width as usize)
                .saturating_mul(self.height as usize)
                .saturating_mul(4);
            // SAFETY: Valid DIB pixel allocation of `width * height * 4` bytes.
            unsafe { std::slice::from_raw_parts_mut(self.pixels, len) }
        }

        fn clear(&mut self, colorref: u32) {
            let (r, g, b) = split_rgb(colorref);
            let px = [b, g, r, 255u8];
            let (chunks, _) = self.slice_mut().as_chunks_mut::<4>();
            for dst in chunks {
                *dst = px;
            }
        }

        #[inline]
        fn blend(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, alpha: u8) {
            if alpha == 0 || x < 0 || y < 0 || x >= self.width || y >= self.height {
                return;
            }
            let idx = ((y * self.width + x) * 4) as usize;
            let buf = self.slice_mut();
            if idx + 3 >= buf.len() {
                return;
            }
            if alpha == 255 {
                buf[idx] = b;
                buf[idx + 1] = g;
                buf[idx + 2] = r;
                buf[idx + 3] = 255;
                return;
            }
            let a = u32::from(alpha);
            let inv = 255 - a;
            buf[idx] = ((u32::from(b) * a + u32::from(buf[idx]) * inv + 127) / 255) as u8;
            buf[idx + 1] = ((u32::from(g) * a + u32::from(buf[idx + 1]) * inv + 127) / 255) as u8;
            buf[idx + 2] = ((u32::from(r) * a + u32::from(buf[idx + 2]) * inv + 127) / 255) as u8;
            buf[idx + 3] = 255;
        }

        fn fill_card_surface(&mut self, radius: f32) {
            self.clear(BG_PAPER);
            let w = self.width;
            let h = self.height;
            let buf = self.slice_mut();
            fill_rounded_rect(
                buf,
                w,
                h,
                0.5,
                0.5,
                (w as f32) - 0.5,
                (h as f32) - 0.5,
                radius,
                COL_BG,
                255,
            );
            stroke_rounded_rect(
                buf,
                w,
                h,
                0.5,
                0.5,
                (w as f32) - 0.5,
                (h as f32) - 0.5,
                radius,
                1.0,
                BORDER_SUBTLE,
                255,
            );
        }

        fn fill_rounded_pill(&mut self, rc: PlotRect, radius: f32, colorref: u32, alpha: u8) {
            let w = self.width;
            let h = self.height;
            fill_rounded_rect(
                self.slice_mut(),
                w,
                h,
                rc.left as f32,
                rc.top as f32,
                rc.right as f32,
                rc.bottom as f32,
                radius,
                colorref,
                alpha,
            );
        }

        fn draw_line(&mut self, from: (f32, f32), to: (f32, f32), thick: f32, col: u32, alpha: u8) {
            let (r, g, b) = split_rgb(col);
            let half_t = thick.max(0.8) * 0.5;
            let pad = half_t + 1.5;
            let x0 = (from.0.min(to.0) - pad).floor().max(0.0) as i32;
            let y0 = (from.1.min(to.1) - pad).floor().max(0.0) as i32;
            let x1 = ((from.0.max(to.0) + pad).ceil() as i32).min(self.width);
            let y1 = ((from.1.max(to.1) + pad).ceil() as i32).min(self.height);
            let vx = to.0 - from.0;
            let vy = to.1 - from.1;
            let len_sq = vx * vx + vy * vy;
            let af = f32::from(alpha);
            for py in y0..y1 {
                let pyf = py as f32 + 0.5;
                for px in x0..x1 {
                    let pxf = px as f32 + 0.5;
                    let t = if len_sq > 1e-4 {
                        (((pxf - from.0) * vx + (pyf - from.1) * vy) / len_sq).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let dx = pxf - (from.0 + t * vx);
                    let dy = pyf - (from.1 + t * vy);
                    let cov = (half_t + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(px, py, r, g, b, (cov * af).round() as u8);
                    }
                }
            }
        }

        fn draw_dashed(
            &mut self,
            from: (f32, f32),
            to: (f32, f32),
            thick: f32,
            col: u32,
            alpha: u8,
        ) {
            let dx = to.0 - from.0;
            let dy = to.1 - from.1;
            let total = (dx * dx + dy * dy).sqrt();
            if total < 0.5 {
                return;
            }
            let ux = dx / total;
            let uy = dy / total;
            let mut pos = 0.0;
            while pos < total {
                let end = (pos + 5.0).min(total);
                self.draw_line(
                    (from.0 + ux * pos, from.1 + uy * pos),
                    (from.0 + ux * end, from.1 + uy * end),
                    thick,
                    col,
                    alpha,
                );
                pos += 8.5;
            }
        }

        fn draw_polyline(&mut self, pts: &[(f32, f32)], thick: f32, col: u32, dashed: bool) {
            for seg in pts.windows(2) {
                if dashed {
                    self.draw_dashed(seg[0], seg[1], thick, col, 240);
                } else {
                    self.draw_line(seg[0], seg[1], thick, col, 255);
                }
            }
        }

        fn fill_area(&mut self, pts: &[(f32, f32)], base_y: i32, col: u32) {
            let (r, g, b) = split_rgb(col);
            let min_y = pts.iter().map(|p| p.1).fold(base_y as f32, f32::min);
            let span = ((base_y as f32) - min_y).max(1.0);
            let y_max = base_y.min(self.height);
            for seg in pts.windows(2) {
                let (x0, y0) = seg[0];
                let (x1, y1) = seg[1];
                if (x1 - x0).abs() < 0.01 {
                    continue;
                }
                let c0 = (x0.ceil() as i32).max(0);
                let c1 = (x1.floor() as i32).min(self.width - 1);
                for px in c0..=c1 {
                    let t = ((px as f32 - x0) / (x1 - x0)).clamp(0.0, 1.0);
                    let top_f = y0 + t * (y1 - y0);
                    let ys = (top_f.floor() as i32).max(0);
                    for py in ys..y_max {
                        let edge = (py as f32 + 1.0 - top_f).clamp(0.0, 1.0);
                        let grad = (((py as f32) - min_y) / span).clamp(0.0, 1.0);
                        let a = ((38.0 * (1.0 - grad) + 4.0 * grad) * edge).round() as u8;
                        self.blend(px, py, r, g, b, a);
                    }
                }
            }
        }

        fn fill_circle(&mut self, cx: f32, cy: f32, rad: f32, col: u32, alpha: u8) {
            let (r, g, b) = split_rgb(col);
            let x0 = ((cx - rad - 1.5).floor() as i32).max(0);
            let y0 = ((cy - rad - 1.5).floor() as i32).max(0);
            let x1 = ((cx + rad + 1.5).ceil() as i32).min(self.width);
            let y1 = ((cy + rad + 1.5).ceil() as i32).min(self.height);
            let af = f32::from(alpha);
            for py in y0..y1 {
                let dy = py as f32 + 0.5 - cy;
                for px in x0..x1 {
                    let dx = px as f32 + 0.5 - cx;
                    let cov = (0.5 - ((dx * dx + dy * dy).sqrt() - rad)).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(px, py, r, g, b, (cov * af).round() as u8);
                    }
                }
            }
        }

        fn stroke_circle(&mut self, cx: f32, cy: f32, rad: f32, thick: f32, col: u32) {
            let (r, g, b) = split_rgb(col);
            let half_t = thick.max(1.0) * 0.5;
            let outer = rad + half_t + 1.5;
            let x0 = ((cx - outer).floor() as i32).max(0);
            let y0 = ((cy - outer).floor() as i32).max(0);
            let x1 = ((cx + outer).ceil() as i32).min(self.width);
            let y1 = ((cy + outer).ceil() as i32).min(self.height);
            for py in y0..y1 {
                let dy = py as f32 + 0.5 - cy;
                for px in x0..x1 {
                    let dx = px as f32 + 0.5 - cx;
                    let d = ((dx * dx + dy * dy).sqrt() - rad).abs();
                    let cov = (half_t + 0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(px, py, r, g, b, (cov * 255.0).round() as u8);
                    }
                }
            }
        }

        fn draw_text(
            &mut self,
            text: &str,
            rc: PlotRect,
            px_size: f32,
            weight: i32,
            col: u32,
            align: TextHAlign,
        ) {
            if text.is_empty() || rc.width() <= 0 || rc.height() <= 0 {
                return;
            }
            let w = self.width;
            let h = self.height;
            let win_rc = RECT {
                left: rc.left,
                top: rc.top,
                right: rc.right,
                bottom: rc.bottom,
            };
            let _ = draw_text_dwrite_px(
                self.slice_mut(),
                w,
                h,
                FONT_FAMILY,
                px_size,
                weight,
                text,
                win_rc,
                col,
                align,
            );
        }
    }

    impl Drop for PlotCanvas {
        fn drop(&mut self) {
            // SAFETY: Blitting completed DIB to target HDC and releasing GDI resources.
            unsafe {
                let _ = BitBlt(
                    self.target_dc,
                    0,
                    0,
                    self.width,
                    self.height,
                    self.mem_dc,
                    0,
                    0,
                    SRCCOPY,
                );
                SelectObject(self.mem_dc, self.old_obj);
                let _ = DeleteObject(self.bitmap);
                let _ = DeleteDC(self.mem_dc);
            }
        }
    }

    #[inline]
    fn split_rgb(colorref: u32) -> (u8, u8, u8) {
        (
            (colorref & 0xFF) as u8,
            ((colorref >> 8) & 0xFF) as u8,
            ((colorref >> 16) & 0xFF) as u8,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_curve_plot(
        dc: HDC,
        w: i32,
        h: i32,
        dpi: i32,
        curve: &[Point],
        current_temp: Option<f64>,
        dragging: Option<usize>,
        hovered: Option<usize>,
    ) {
        let Some(mut canvas) = PlotCanvas::new(dc, w, h) else {
            return;
        };
        let s = |px: i32| scale_dpi(px, dpi);
        let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
        canvas.fill_card_surface(f(10.0));

        let plot = curve_plot_rect(w, h, dpi);
        for pct in (0..=100).step_by(25) {
            let (_, y) = temp_speed_to_xy(plot, 30.0, f64::from(pct));
            canvas.draw_line(
                (plot.left as f32, y as f32),
                (plot.right as f32, y as f32),
                1.0,
                COL_GRID,
                255,
            );
            canvas.draw_text(
                &format!("{pct}%"),
                PlotRect::new(2, y - s(7), plot.left - s(4), y + s(7)),
                f(10.0),
                400,
                COL_AXIS,
                TextHAlign::Right,
            );
        }
        for deg in (30..=100).step_by(10) {
            let (x, _) = temp_speed_to_xy(plot, f64::from(deg), 0.0);
            canvas.draw_line(
                (x as f32, plot.top as f32),
                (x as f32, plot.bottom as f32),
                1.0,
                COL_GRID,
                255,
            );
            canvas.draw_text(
                &format!("{deg}°"),
                PlotRect::new(x - s(14), plot.bottom + s(2), x + s(14), h - 1),
                f(10.0),
                400,
                COL_AXIS,
                TextHAlign::Center,
            );
        }

        if curve.is_empty() {
            return;
        }
        let mut pts = Vec::with_capacity(curve.len() + 2);
        if let Some(&[ft, fs]) = curve.first()
            && ft > 30.0
        {
            let (x0, y0) = temp_speed_to_xy(plot, 30.0, fs);
            pts.push((x0 as f32, y0 as f32));
        }
        for &[t, spd] in curve {
            let (x, y) = temp_speed_to_xy(plot, t, spd);
            pts.push((x as f32, y as f32));
        }
        if let Some(&[lt, ls]) = curve.last()
            && lt < 100.0
        {
            let (x1, y1) = temp_speed_to_xy(plot, 100.0, ls);
            pts.push((x1 as f32, y1 as f32));
        }
        canvas.fill_area(&pts, plot.bottom, COL_ACCENT);
        canvas.draw_polyline(&pts, f(2.0), COL_ACCENT, false);

        if let Some(cur_t) = current_temp {
            let (cx, _) = temp_speed_to_xy(plot, cur_t, 50.0);
            canvas.draw_dashed(
                (cx as f32, plot.top as f32),
                (cx as f32, plot.bottom as f32),
                f(1.2),
                COL_TARGET,
                220,
            );
            let pw = s(58);
            let ph = s(16);
            let px0 = (cx + s(4)).min(plot.right - pw - 2);
            let pill = PlotRect::new(px0, plot.top + 2, px0 + pw, plot.top + 2 + ph);
            canvas.fill_rounded_pill(pill, f(6.0), COL_WARN_BG, 240);
            canvas.draw_text(
                &format!("{cur_t:.0}°C"),
                pill,
                f(10.0),
                600,
                COL_TARGET,
                TextHAlign::Center,
            );
        }

        for (idx, &[t, spd]) in curve.iter().enumerate() {
            let (px, py) = temp_speed_to_xy(plot, t, spd);
            let active = dragging == Some(idx) || hovered == Some(idx);
            let r_node = if active { f(5.8) } else { f(4.4) };
            if active {
                canvas.fill_circle(px as f32, py as f32, f(10.0), COL_ACCENT, 45);
            }
            canvas.fill_circle(px as f32, py as f32, r_node, COL_BG, 255);
            canvas.stroke_circle(px as f32, py as f32, r_node, f(1.8), COL_ACCENT);
            if active {
                let tw = s(76);
                let th = s(16);
                let tx = (px - tw / 2).clamp(plot.left + 2, plot.right - tw - 2);
                let ty = (py - s(22)).max(plot.top + 2);
                let tr = PlotRect::new(tx, ty, tx + tw, ty + th);
                canvas.fill_rounded_pill(tr, f(6.0), COL_TEXT, 240);
                canvas.draw_text(
                    &format!("P{} {t:.0}°·{spd:.0}%", idx + 1),
                    tr,
                    f(10.0),
                    500,
                    COL_BG,
                    TextHAlign::Center,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_history_plot(
        dc: HDC,
        w: i32,
        h: i32,
        dpi: i32,
        hist: &[HistorySample],
        history_minutes: i32,
        hover_x: Option<i32>,
    ) -> Option<String> {
        let mut canvas = PlotCanvas::new(dc, w, h)?;
        let s = |px: i32| scale_dpi(px, dpi);
        let f = |px: f32| px * (dpi.max(96) as f32) / 96.0;
        canvas.fill_card_surface(f(10.0));

        // Compact legend bar at top
        let leg_h = s(16);
        let mut lx = s(8);
        let items = [
            ("CPU", COL_CPU, false),
            ("GPU", COL_GPU, false),
            ("合成", COL_TARGET, true),
            ("风扇%", COL_FAN, false),
        ];
        for (name, col, dashed) in items {
            let mid = (s(4) + leg_h / 2) as f32;
            if dashed {
                canvas.draw_dashed(
                    (lx as f32, mid),
                    ((lx + s(12)) as f32, mid),
                    f(1.8),
                    col,
                    255,
                );
            } else {
                canvas.draw_line(
                    (lx as f32, mid),
                    ((lx + s(12)) as f32, mid),
                    f(1.8),
                    col,
                    255,
                );
            }
            lx += s(15);
            let tw = s(36);
            canvas.draw_text(
                name,
                PlotRect::new(lx, s(3), lx + tw, s(3) + leg_h),
                f(10.0),
                500,
                COL_TEXT,
                TextHAlign::Left,
            );
            lx += tw + s(4);
        }

        let plot = PlotRect::new(
            s(28),
            leg_h + s(6),
            (w - s(10)).max(s(60)),
            (h - s(20)).max(leg_h + s(30)),
        );

        for val in (0..=100).step_by(25) {
            let y = plot.bottom - (plot.height() * val) / 100;
            canvas.draw_line(
                (plot.left as f32, y as f32),
                (plot.right as f32, y as f32),
                1.0,
                COL_GRID,
                255,
            );
            canvas.draw_text(
                &val.to_string(),
                PlotRect::new(1, y - s(7), plot.left - s(4), y + s(7)),
                f(9.5),
                400,
                COL_AXIS,
                TextHAlign::Right,
            );
        }

        let now_ms = Local::now().timestamp_millis();
        let span_ms = (i64::from(history_minutes.max(1)) * 60 * 1000).max(60_000);
        let start_ms = now_ms - span_ms;

        for i in 0..=4 {
            let ratio = f64::from(i) / 4.0;
            let x = plot.left + (ratio * f64::from(plot.width())).round() as i32;
            canvas.draw_line(
                (x as f32, plot.top as f32),
                (x as f32, plot.bottom as f32),
                1.0,
                COL_GRID,
                255,
            );
            let ts = start_ms + (ratio * (span_ms as f64)).round() as i64;
            let label = chrono::DateTime::from_timestamp_millis(ts)
                .map(|dt| dt.with_timezone(&Local).format("%H:%M:%S").to_string())
                .unwrap_or_default();
            let (align, lr) = if i == 0 {
                (
                    TextHAlign::Left,
                    PlotRect::new(plot.left, plot.bottom + 2, plot.left + s(56), h - 1),
                )
            } else if i == 4 {
                (
                    TextHAlign::Right,
                    PlotRect::new(plot.right - s(56), plot.bottom + 2, plot.right, h - 1),
                )
            } else {
                (
                    TextHAlign::Center,
                    PlotRect::new(x - s(28), plot.bottom + 2, x + s(28), h - 1),
                )
            };
            canvas.draw_text(&label, lr, f(9.5), 400, COL_AXIS, align);
        }

        if hist.len() < 2 {
            canvas.draw_text(
                "正在采集实时温度与转速数据...",
                plot,
                f(11.0),
                400,
                COL_AXIS,
                TextHAlign::Center,
            );
            return None;
        }

        let lw = f(1.7);
        draw_series(
            &mut canvas,
            plot,
            hist,
            start_ms,
            span_ms,
            COL_CPU,
            lw,
            false,
            |sp| sp.cpu,
        );
        draw_series(
            &mut canvas,
            plot,
            hist,
            start_ms,
            span_ms,
            COL_GPU,
            lw,
            false,
            |sp| sp.gpu,
        );
        draw_series(
            &mut canvas,
            plot,
            hist,
            start_ms,
            span_ms,
            COL_TARGET,
            f(1.4),
            true,
            |sp| sp.target_temp,
        );
        draw_series(
            &mut canvas,
            plot,
            hist,
            start_ms,
            span_ms,
            COL_FAN,
            lw,
            false,
            |sp| Some(f64::from(sp.speed.clamp(0, 100))),
        );

        if let Some(hx) = hover_x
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
                let sr = ((sample.time.timestamp_millis() - start_ms) as f64 / (span_ms as f64))
                    .clamp(0.0, 1.0);
                let sx = plot.left as f32 + (sr * f64::from(plot.width())) as f32;
                canvas.draw_dashed(
                    (sx, plot.top as f32),
                    (sx, plot.bottom as f32),
                    1.0,
                    COL_AXIS,
                    200,
                );
                let y_of = |v: f64| {
                    plot.bottom as f32
                        - ((v.clamp(0.0, 100.0) / 100.0) * f64::from(plot.height())) as f32
                };
                if let Some(v) = sample.cpu {
                    canvas.fill_circle(sx, y_of(v), f(3.2), COL_CPU, 255);
                }
                if let Some(v) = sample.gpu {
                    canvas.fill_circle(sx, y_of(v), f(3.2), COL_GPU, 255);
                }
                canvas.fill_circle(
                    sx,
                    y_of(f64::from(sample.speed.clamp(0, 100))),
                    f(3.2),
                    COL_FAN,
                    255,
                );
                return Some(format!(
                    "{} CPU {} GPU {} 风扇 {}%{}",
                    sample.time.format("%H:%M:%S"),
                    sample
                        .cpu
                        .map_or_else(|| "--".to_owned(), |v| format!("{v:.0}°")),
                    sample
                        .gpu
                        .map_or_else(|| "--".to_owned(), |v| format!("{v:.0}°")),
                    sample.speed.clamp(0, 100),
                    sample
                        .actual_rpm
                        .map_or_else(String::new, |r| format!(" {r}RPM")),
                ));
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_series<F>(
        canvas: &mut PlotCanvas,
        plot: PlotRect,
        hist: &[HistorySample],
        start_ms: i64,
        span_ms: i64,
        col: u32,
        thick: f32,
        dashed: bool,
        extract: F,
    ) where
        F: Fn(&HistorySample) -> Option<f64>,
    {
        let mut pts: Vec<(f32, f32)> = Vec::new();
        let max_pts = plot.width().max(100) as usize;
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
                canvas.draw_polyline(&pts, thick, col, dashed);
                pts.clear();
            } else {
                pts.clear();
            }
        }
        if pts.len() >= 2 {
            canvas.draw_polyline(&pts, thick, col, dashed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clamp_dragged_point, curve_plot_rect, temp_speed_to_xy, xy_to_temp_speed};

    #[test]
    fn curve_coordinate_roundtrip_and_drag_clamping() {
        let plot = curve_plot_rect(420, 160, 96);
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
        assert_eq!(clamp_dragged_point(&curve, 2, 99.0, 120.0), [79.5, 100.0]);
        assert_eq!(clamp_dragged_point(&curve, 2, 40.0, -10.0), [55.5, 0.0]);
    }
}
