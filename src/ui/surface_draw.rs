//! Anti-aliased SDF drawing primitives for 32-bit premultiplied BGRA surfaces.
//! Used by the modern layered popup menu, Options sidebar navigation, and modern dialog controls.

use crate::ui::theme::split_colorref;

/// Source-over blend onto a premultiplied BGRA pixel buffer.
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn blend_pixel_premul(
    buf: &mut [u8],
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    r: u8,
    g: u8,
    b: u8,
    a: u8,
) {
    if a == 0 || x < 0 || y < 0 || x >= w || y >= h {
        return;
    }
    let idx = ((y * w + x) * 4) as usize;
    if idx + 3 >= buf.len() {
        return;
    }
    let sa = u32::from(a);
    let inv = 255 - sa;
    let sb = (u32::from(b) * sa + 127) / 255;
    let sg = (u32::from(g) * sa + 127) / 255;
    let sr = (u32::from(r) * sa + 127) / 255;

    buf[idx] = (sb + (u32::from(buf[idx]) * inv + 127) / 255).min(255) as u8;
    buf[idx + 1] = (sg + (u32::from(buf[idx + 1]) * inv + 127) / 255).min(255) as u8;
    buf[idx + 2] = (sr + (u32::from(buf[idx + 2]) * inv + 127) / 255).min(255) as u8;
    buf[idx + 3] = (sa + (u32::from(buf[idx + 3]) * inv + 127) / 255).min(255) as u8;
}

/// Signed distance from point `(px, py)` to a rounded rectangle `[x0, x1] x [y0, y1]`.
/// Negative inside, zero on boundary, positive outside.
#[inline]
pub fn rounded_rect_sdf(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, radius: f32) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0) * 0.5).max(0.0);
    let hy = ((y1 - y0) * 0.5).max(0.0);
    let r = radius.clamp(0.0, hx.min(hy));
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let out_x = qx.max(0.0);
    let out_y = qy.max(0.0);
    (out_x * out_x + out_y * out_y).sqrt() + qx.max(qy).min(0.0) - r
}

/// Render a soft diffused drop shadow behind a rounded rectangle using smooth Gaussian-like SDF falloff.
#[allow(clippy::too_many_arguments)]
pub fn draw_rounded_shadow(
    buf: &mut [u8],
    w: i32,
    h: i32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    offset_x: f32,
    offset_y: f32,
    blur: f32,
    colorref: u32,
    max_alpha: u8,
) {
    if blur <= 0.5 || max_alpha == 0 {
        return;
    }
    let (r, g, b) = split_colorref(colorref);
    let sx0 = x0 + offset_x;
    let sy0 = y0 + offset_y;
    let sx1 = x1 + offset_x;
    let sy1 = y1 + offset_y;

    let px0 = ((sx0 - blur - 1.0).floor() as i32).max(0);
    let py0 = ((sy0 - blur - 1.0).floor() as i32).max(0);
    let px1 = ((sx1 + blur + 1.0).ceil() as i32).min(w);
    let py1 = ((sy1 + blur + 1.0).ceil() as i32).min(h);
    let sigma = (blur * 0.42).max(1.0);
    let inv_two_sigma2 = 0.5 / (sigma * sigma);
    let af = f32::from(max_alpha);

    for py in py0..py1 {
        let pyf = py as f32 + 0.5;
        for px in px0..px1 {
            let pxf = px as f32 + 0.5;
            let d = rounded_rect_sdf(pxf, pyf, sx0, sy0, sx1, sy1, radius);
            if d >= blur {
                continue;
            }
            let atten = if d <= 0.0 {
                1.0
            } else {
                let edge_fade = (1.0 - d / blur).clamp(0.0, 1.0);
                (-d * d * inv_two_sigma2).exp() * edge_fade
            };
            let a = (atten * af).round() as u8;
            if a > 0 {
                blend_pixel_premul(buf, w, h, px, py, r, g, b, a);
            }
        }
    }
}

/// Fill an anti-aliased rounded rectangle.
#[allow(clippy::too_many_arguments)]
pub fn fill_rounded_rect(
    buf: &mut [u8],
    w: i32,
    h: i32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    colorref: u32,
    alpha: u8,
) {
    if alpha == 0 || x1 <= x0 || y1 <= y0 {
        return;
    }
    let (r, g, b) = split_colorref(colorref);
    let px0 = ((x0 - 1.0).floor() as i32).max(0);
    let py0 = ((y0 - 1.0).floor() as i32).max(0);
    let px1 = ((x1 + 1.0).ceil() as i32).min(w);
    let py1 = ((y1 + 1.0).ceil() as i32).min(h);
    let af = f32::from(alpha);

    for py in py0..py1 {
        let pyf = py as f32 + 0.5;
        for px in px0..px1 {
            let pxf = px as f32 + 0.5;
            let d = rounded_rect_sdf(pxf, pyf, x0, y0, x1, y1, radius);
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = (cov * af).round() as u8;
                blend_pixel_premul(buf, w, h, px, py, r, g, b, a);
            }
        }
    }
}

/// Stroke an anti-aliased rounded rectangle border inset by `thickness * 0.5`.
#[allow(clippy::too_many_arguments)]
pub fn stroke_rounded_rect(
    buf: &mut [u8],
    w: i32,
    h: i32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    thickness: f32,
    colorref: u32,
    alpha: u8,
) {
    if alpha == 0 || thickness <= 0.0 || x1 <= x0 || y1 <= y0 {
        return;
    }
    let (r, g, b) = split_colorref(colorref);
    let half_t = thickness.max(0.8) * 0.5;
    let ix0 = x0 + half_t;
    let iy0 = y0 + half_t;
    let ix1 = x1 - half_t;
    let iy1 = y1 - half_t;
    let ir = (radius - half_t).max(0.0);

    let px0 = ((x0 - 1.5).floor() as i32).max(0);
    let py0 = ((y0 - 1.5).floor() as i32).max(0);
    let px1 = ((x1 + 1.5).ceil() as i32).min(w);
    let py1 = ((y1 + 1.5).ceil() as i32).min(h);
    let af = f32::from(alpha);

    for py in py0..py1 {
        let pyf = py as f32 + 0.5;
        for px in px0..px1 {
            let pxf = px as f32 + 0.5;
            let d = rounded_rect_sdf(pxf, pyf, ix0, iy0, ix1, iy1, ir).abs();
            let cov = (half_t + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = (cov * af).round() as u8;
                blend_pixel_premul(buf, w, h, px, py, r, g, b, a);
            }
        }
    }
}

/// Draw a crisp horizontal divider line.
#[allow(clippy::too_many_arguments)]
pub fn draw_hline(
    buf: &mut [u8],
    w: i32,
    h: i32,
    x0: i32,
    x1: i32,
    y: i32,
    thickness: i32,
    colorref: u32,
    alpha: u8,
) {
    if alpha == 0 || thickness <= 0 || x1 <= x0 {
        return;
    }
    let (r, g, b) = split_colorref(colorref);
    let cx0 = x0.max(0);
    let cx1 = x1.min(w);
    let cy0 = y.max(0);
    let cy1 = (y + thickness).min(h);
    for py in cy0..cy1 {
        for px in cx0..cx1 {
            blend_pixel_premul(buf, w, h, px, py, r, g, b, alpha);
        }
    }
}

/// Fill an anti-aliased circle.
#[allow(clippy::too_many_arguments)]
pub fn fill_circle(
    buf: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    radius: f32,
    colorref: u32,
    alpha: u8,
) {
    if alpha == 0 || radius <= 0.0 {
        return;
    }
    let (r, g, b) = split_colorref(colorref);
    let px0 = ((cx - radius - 1.5).floor() as i32).max(0);
    let py0 = ((cy - radius - 1.5).floor() as i32).max(0);
    let px1 = ((cx + radius + 1.5).ceil() as i32).min(w);
    let py1 = ((cy + radius + 1.5).ceil() as i32).min(h);
    let af = f32::from(alpha);

    for py in py0..py1 {
        let dy = py as f32 + 0.5 - cy;
        for px in px0..px1 {
            let dx = px as f32 + 0.5 - cx;
            let cov = (0.5 - ((dx * dx + dy * dy).sqrt() - radius)).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel_premul(buf, w, h, px, py, r, g, b, (cov * af).round() as u8);
            }
        }
    }
}

/// Stroke an anti-aliased circle ring.
#[allow(clippy::too_many_arguments)]
pub fn stroke_circle(
    buf: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    colorref: u32,
    alpha: u8,
) {
    if alpha == 0 || radius <= 0.0 || thickness <= 0.0 {
        return;
    }
    let (r, g, b) = split_colorref(colorref);
    let half_t = thickness.max(0.8) * 0.5;
    let outer = radius + half_t + 1.5;
    let px0 = ((cx - outer).floor() as i32).max(0);
    let py0 = ((cy - outer).floor() as i32).max(0);
    let px1 = ((cx + outer).ceil() as i32).min(w);
    let py1 = ((cy + outer).ceil() as i32).min(h);
    let af = f32::from(alpha);

    for py in py0..py1 {
        let dy = py as f32 + 0.5 - cy;
        for px in px0..px1 {
            let dx = px as f32 + 0.5 - cx;
            let d = ((dx * dx + dy * dy).sqrt() - radius).abs();
            let cov = (half_t + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel_premul(buf, w, h, px, py, r, g, b, (cov * af).round() as u8);
            }
        }
    }
}

/// Draw an anti-aliased line segment with rounded caps.
#[allow(clippy::too_many_arguments)]
pub fn draw_aa_line(
    buf: &mut [u8],
    w: i32,
    h: i32,
    from: (f32, f32),
    to: (f32, f32),
    thickness: f32,
    colorref: u32,
    alpha: u8,
) {
    if alpha == 0 || thickness <= 0.0 {
        return;
    }
    let (r, g, b) = split_colorref(colorref);
    let half_t = thickness.max(0.8) * 0.5;
    let pad = half_t + 1.5;
    let x0 = ((from.0.min(to.0) - pad).floor() as i32).max(0);
    let y0 = ((from.1.min(to.1) - pad).floor() as i32).max(0);
    let x1 = ((from.0.max(to.0) + pad).ceil() as i32).min(w);
    let y1 = ((from.1.max(to.1) + pad).ceil() as i32).min(h);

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
                blend_pixel_premul(buf, w, h, px, py, r, g, b, (cov * af).round() as u8);
            }
        }
    }
}

/// Draw a crisp anti-aliased checkmark centered at `(cx, cy)` with approximate `size`.
#[allow(clippy::too_many_arguments)]
pub fn draw_checkmark(
    buf: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    size: f32,
    thickness: f32,
    colorref: u32,
) {
    let p0 = (cx - size * 0.42, cy + size * 0.02);
    let p1 = (cx - size * 0.10, cy + size * 0.36);
    let p2 = (cx + size * 0.44, cy - size * 0.34);
    draw_aa_line(buf, w, h, p0, p1, thickness, colorref, 255);
    draw_aa_line(buf, w, h, p1, p2, thickness, colorref, 255);
}

/// Draw a crisp anti-aliased right-pointing submenu chevron (`›`) centered at `(cx, cy)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_chevron_right(
    buf: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    size: f32,
    thickness: f32,
    colorref: u32,
) {
    let top = (cx - size * 0.22, cy - size * 0.42);
    let mid = (cx + size * 0.24, cy);
    let bot = (cx - size * 0.22, cy + size * 0.42);
    draw_aa_line(buf, w, h, top, mid, thickness, colorref, 255);
    draw_aa_line(buf, w, h, mid, bot, thickness, colorref, 255);
}

/// Draw a crisp anti-aliased top-right external-link arrow (`↗`) centered at `(cx, cy)`.
#[allow(clippy::too_many_arguments)]
pub fn draw_external_arrow(
    buf: &mut [u8],
    w: i32,
    h: i32,
    cx: f32,
    cy: f32,
    size: f32,
    thickness: f32,
    colorref: u32,
) {
    let half = size * 0.38;
    let bl = (cx - half, cy + half);
    let tr = (cx + half, cy - half);
    let head_l = (tr.0 - size * 0.46, tr.1);
    let head_b = (tr.0, tr.1 + size * 0.46);
    draw_aa_line(buf, w, h, bl, tr, thickness, colorref, 255);
    draw_aa_line(buf, w, h, tr, head_l, thickness, colorref, 255);
    draw_aa_line(buf, w, h, tr, head_b, thickness, colorref, 255);
}

/// Draw a modern pill toggle switch inside `[x0, x1] x [y0, y1]`.
#[allow(clippy::too_many_arguments)]
pub fn draw_toggle_switch(
    buf: &mut [u8],
    w: i32,
    h: i32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    on: bool,
    hovered: bool,
    accent: u32,
    accent_hover: u32,
    track_off: u32,
    knob_col: u32,
) {
    let height = (y1 - y0).max(8.0);
    let r = height * 0.5;
    let track_col = if on {
        if hovered { accent_hover } else { accent }
    } else {
        track_off
    };
    fill_rounded_rect(buf, w, h, x0, y0, x1, y1, r, track_col, 255);

    let pad = (height * 0.14).max(2.0);
    let kr = (height * 0.5 - pad).max(3.0);
    let cy = (y0 + y1) * 0.5;
    let cx = if on { x1 - pad - kr } else { x0 + pad + kr };
    fill_circle(buf, w, h, cx, cy + 0.6, kr + 0.5, 0x0014_1C24, 28);
    fill_circle(buf, w, h, cx, cy, kr, knob_col, 255);
}

/// Draw a clean floating-window vector icon for the sidebar navigation.
#[allow(clippy::too_many_arguments)]
pub fn draw_icon_window(buf: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, size: f32, col: u32) {
    let half = size * 0.46;
    let t = (size * 0.11).max(1.25);
    stroke_rounded_rect(
        buf,
        w,
        h,
        cx - half,
        cy - half * 0.85,
        cx + half,
        cy + half * 0.85,
        size * 0.18,
        t,
        col,
        255,
    );
    draw_aa_line(
        buf,
        w,
        h,
        (cx - half + t, cy - half * 0.28),
        (cx + half - t, cy - half * 0.28),
        (t * 0.85).max(1.0),
        col,
        220,
    );
}

/// Draw a clean taskbar-dock vector icon for the sidebar navigation.
#[allow(clippy::too_many_arguments)]
pub fn draw_icon_taskbar(buf: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, size: f32, col: u32) {
    let half = size * 0.46;
    let t = (size * 0.11).max(1.25);
    stroke_rounded_rect(
        buf,
        w,
        h,
        cx - half,
        cy - half * 0.85,
        cx + half,
        cy + half * 0.85,
        size * 0.18,
        t,
        col,
        255,
    );
    fill_rounded_rect(
        buf,
        w,
        h,
        cx - half + t * 1.4,
        cy + half * 0.22,
        cx + half - t * 1.4,
        cy + half * 0.56,
        size * 0.08,
        col,
        230,
    );
}

/// Draw a clean sliders/settings vector icon for the sidebar navigation.
#[allow(clippy::too_many_arguments)]
pub fn draw_icon_sliders(buf: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, size: f32, col: u32) {
    let half = size * 0.44;
    let t = (size * 0.11).max(1.2);
    let y_top = cy - size * 0.22;
    let y_bot = cy + size * 0.22;
    draw_aa_line(
        buf,
        w,
        h,
        (cx - half, y_top),
        (cx + half, y_top),
        t,
        col,
        230,
    );
    draw_aa_line(
        buf,
        w,
        h,
        (cx - half, y_bot),
        (cx + half, y_bot),
        t,
        col,
        230,
    );
    let kr = (size * 0.14).max(2.0);
    fill_circle(buf, w, h, cx - size * 0.14, y_top, kr, col, 255);
    fill_circle(buf, w, h, cx + size * 0.18, y_bot, kr, col, 255);
}

/// Draw a clean 4-blade geometric fan vector icon for the sidebar navigation.
#[allow(clippy::too_many_arguments)]
pub fn draw_icon_fan(buf: &mut [u8], w: i32, h: i32, cx: f32, cy: f32, size: f32, col: u32) {
    let r = size * 0.44;
    let t = (size * 0.11).max(1.2);
    stroke_circle(buf, w, h, cx, cy, r, t, col, 235);
    let arm = r * 0.68;
    let bt = (size * 0.13).max(1.4);
    draw_aa_line(
        buf,
        w,
        h,
        (cx, cy),
        (cx + arm * 0.35, cy - arm),
        bt,
        col,
        255,
    );
    draw_aa_line(
        buf,
        w,
        h,
        (cx, cy),
        (cx + arm, cy + arm * 0.35),
        bt,
        col,
        255,
    );
    draw_aa_line(
        buf,
        w,
        h,
        (cx, cy),
        (cx - arm * 0.35, cy + arm),
        bt,
        col,
        255,
    );
    draw_aa_line(
        buf,
        w,
        h,
        (cx, cy),
        (cx - arm, cy - arm * 0.35),
        bt,
        col,
        255,
    );
    fill_circle(buf, w, h, cx, cy, (size * 0.11).max(1.6), col, 255);
}

#[cfg(test)]
mod tests {
    use super::rounded_rect_sdf;

    #[test]
    fn rounded_rect_sdf_is_negative_inside_and_positive_outside() {
        let inside = rounded_rect_sdf(50.0, 25.0, 10.0, 10.0, 90.0, 40.0, 8.0);
        let outside = rounded_rect_sdf(95.0, 25.0, 10.0, 10.0, 90.0, 40.0, 8.0);
        let corner_out = rounded_rect_sdf(10.5, 10.5, 10.0, 10.0, 90.0, 40.0, 8.0);
        assert!(inside < 0.0);
        assert!(outside > 0.0);
        assert!(corner_out > 0.0);
    }
}
