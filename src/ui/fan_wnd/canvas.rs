//! 32-bit BGRA anti-aliased software canvas paired with DirectWrite text rendering.
//!
//! Renders smooth SDF rounded cards, buttons, switches, circles, thick anti-aliased polylines,
//! translucent curve area fills, and uniform-stroke DirectWrite typography with zero GDI jaggedness.

#[cfg(windows)]
pub mod surface {
    use std::ffi::c_void;

    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SRCCOPY, SelectObject,
    };

    use crate::ui::d2d_text::{TextHAlign, draw_text_dwrite_px};
    use crate::ui::fan_wnd::layout::UiRect;

    const UI_FONT_FAMILY: &str = "Microsoft YaHei UI";

    /// Off-screen 32-bit top-down BGRA surface that blits cleanly onto `target_dc` on drop.
    pub struct AaCanvas {
        target_dc: HDC,
        mem_dc: HDC,
        bitmap: HBITMAP,
        old_obj: HGDIOBJ,
        pixels: *mut u8,
        width: i32,
        height: i32,
    }

    impl AaCanvas {
        pub fn new(target_dc: HDC, width: i32, height: i32) -> Option<Self> {
            if width <= 0 || height <= 0 {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            // SAFETY: Creating a top-down 32-bit BGRA DIB section matched to `target_dc`.
            unsafe {
                let mem_dc = CreateCompatibleDC(target_dc);
                if mem_dc.is_invalid() {
                    return None;
                }
                let Ok(bitmap) =
                    CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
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

        #[inline]
        fn slice_mut(&mut self) -> &mut [u8] {
            let len = (self.width as usize)
                .saturating_mul(self.height as usize)
                .saturating_mul(4);
            // SAFETY: `self.pixels` points to an allocated `width * height * 4` byte DIB buffer.
            unsafe { std::slice::from_raw_parts_mut(self.pixels, len) }
        }

        pub fn clear(&mut self, colorref: u32) {
            let (r, g, b) = split_rgb(colorref);
            let px = [b, g, r, 255u8];
            let buf = self.slice_mut();
            let (chunks, _) = buf.as_chunks_mut::<4>();
            for dst in chunks {
                *dst = px;
            }
        }

        #[inline]
        fn blend_pixel(&mut self, x: i32, y: i32, r: u8, g: u8, b: u8, alpha: u8) {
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

        pub fn fill_rounded_rect(&mut self, rect: UiRect, radius: f32, colorref: u32, alpha: u8) {
            if rect.width() <= 0 || rect.height() <= 0 || alpha == 0 {
                return;
            }
            let (r, g, b) = split_rgb(colorref);
            let x0 = rect.left.max(0);
            let y0 = rect.top.max(0);
            let x1 = rect.right.min(self.width);
            let y1 = rect.bottom.min(self.height);
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            let cx = (rect.left + rect.right) as f32 * 0.5;
            let cy = (rect.top + rect.bottom) as f32 * 0.5;
            let hx = rect.width() as f32 * 0.5;
            let hy = rect.height() as f32 * 0.5;
            let rad = radius.min(hx).min(hy).max(0.0);
            let bx = hx - rad;
            let by = hy - rad;
            let alpha_f = f32::from(alpha);

            for py in y0..y1 {
                let dy = (py as f32 + 0.5 - cy).abs() - by;
                for px in x0..x1 {
                    let dx = (px as f32 + 0.5 - cx).abs() - bx;
                    let dist = sdf_rounded_box(dx, dy, rad);
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let a = (cov * alpha_f).round() as u8;
                        self.blend_pixel(px, py, r, g, b, a);
                    }
                }
            }
        }

        pub fn stroke_rounded_rect(
            &mut self,
            rect: UiRect,
            radius: f32,
            colorref: u32,
            thickness: f32,
            alpha: u8,
        ) {
            if rect.width() <= 0 || rect.height() <= 0 || alpha == 0 {
                return;
            }
            let (r, g, b) = split_rgb(colorref);
            let x0 = (rect.left - 1).max(0);
            let y0 = (rect.top - 1).max(0);
            let x1 = (rect.right + 1).min(self.width);
            let y1 = (rect.bottom + 1).min(self.height);
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            let cx = (rect.left + rect.right) as f32 * 0.5;
            let cy = (rect.top + rect.bottom) as f32 * 0.5;
            let hx = rect.width() as f32 * 0.5;
            let hy = rect.height() as f32 * 0.5;
            let rad = radius.min(hx).min(hy).max(0.0);
            let bx = hx - rad;
            let by = hy - rad;
            let half_t = (thickness.max(1.0)) * 0.5;
            let alpha_f = f32::from(alpha);

            for py in y0..y1 {
                let dy = (py as f32 + 0.5 - cy).abs() - by;
                for px in x0..x1 {
                    let dx = (px as f32 + 0.5 - cx).abs() - bx;
                    let dist = sdf_rounded_box(dx, dy, rad) + half_t;
                    let cov = (half_t + 0.5 - dist.abs()).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let a = (cov * alpha_f).round() as u8;
                        self.blend_pixel(px, py, r, g, b, a);
                    }
                }
            }
        }

        pub fn draw_card(
            &mut self,
            rect: UiRect,
            radius: f32,
            fill: u32,
            border: u32,
            shadow_alpha: u8,
        ) {
            if shadow_alpha > 0 {
                let shadow = UiRect::new(rect.left, rect.top + 2, rect.right, rect.bottom + 2);
                self.fill_rounded_rect(shadow, radius + 1.0, 0x0000_0000, shadow_alpha);
            }
            self.fill_rounded_rect(rect, radius, fill, 255);
            self.stroke_rounded_rect(rect, radius, border, 1.0, 255);
        }

        pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, colorref: u32, alpha: u8) {
            if radius <= 0.0 || alpha == 0 {
                return;
            }
            let (r, g, b) = split_rgb(colorref);
            let x0 = ((cx - radius - 1.5).floor() as i32).max(0);
            let y0 = ((cy - radius - 1.5).floor() as i32).max(0);
            let x1 = ((cx + radius + 1.5).ceil() as i32).min(self.width);
            let y1 = ((cy + radius + 1.5).ceil() as i32).min(self.height);
            let alpha_f = f32::from(alpha);
            for py in y0..y1 {
                let dy = py as f32 + 0.5 - cy;
                for px in x0..x1 {
                    let dx = px as f32 + 0.5 - cx;
                    let dist = (dx * dx + dy * dy).sqrt() - radius;
                    let cov = (0.5 - dist).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_pixel(px, py, r, g, b, (cov * alpha_f).round() as u8);
                    }
                }
            }
        }

        pub fn stroke_circle(
            &mut self,
            cx: f32,
            cy: f32,
            radius: f32,
            thickness: f32,
            colorref: u32,
            alpha: u8,
        ) {
            if radius <= 0.0 || alpha == 0 {
                return;
            }
            let (r, g, b) = split_rgb(colorref);
            let half_t = thickness.max(1.0) * 0.5;
            let outer = radius + half_t + 1.5;
            let x0 = ((cx - outer).floor() as i32).max(0);
            let y0 = ((cy - outer).floor() as i32).max(0);
            let x1 = ((cx + outer).ceil() as i32).min(self.width);
            let y1 = ((cy + outer).ceil() as i32).min(self.height);
            let alpha_f = f32::from(alpha);
            for py in y0..y1 {
                let dy = py as f32 + 0.5 - cy;
                for px in x0..x1 {
                    let dx = px as f32 + 0.5 - cx;
                    let d = ((dx * dx + dy * dy).sqrt() - radius).abs();
                    let cov = (half_t + 0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_pixel(px, py, r, g, b, (cov * alpha_f).round() as u8);
                    }
                }
            }
        }

        pub fn draw_line(
            &mut self,
            from: (f32, f32),
            to: (f32, f32),
            thickness: f32,
            colorref: u32,
            alpha: u8,
        ) {
            if alpha == 0 {
                return;
            }
            let (r, g, b) = split_rgb(colorref);
            let half_t = thickness.max(0.8) * 0.5;
            let pad = half_t + 1.5;
            let x0 = (from.0.min(to.0) - pad).floor().max(0.0) as i32;
            let y0 = (from.1.min(to.1) - pad).floor().max(0.0) as i32;
            let x1 = ((from.0.max(to.0) + pad).ceil() as i32).min(self.width);
            let y1 = ((from.1.max(to.1) + pad).ceil() as i32).min(self.height);
            let vx = to.0 - from.0;
            let vy = to.1 - from.1;
            let len_sq = vx * vx + vy * vy;
            let alpha_f = f32::from(alpha);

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
                    let dist = (dx * dx + dy * dy).sqrt();
                    let cov = (half_t + 0.5 - dist).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend_pixel(px, py, r, g, b, (cov * alpha_f).round() as u8);
                    }
                }
            }
        }

        #[allow(clippy::too_many_arguments)]
        pub fn draw_dashed_line(
            &mut self,
            from: (f32, f32),
            to: (f32, f32),
            thickness: f32,
            colorref: u32,
            alpha: u8,
            dash_len: f32,
            gap_len: f32,
        ) {
            let dx = to.0 - from.0;
            let dy = to.1 - from.1;
            let total = (dx * dx + dy * dy).sqrt();
            if total < 0.5 {
                return;
            }
            let ux = dx / total;
            let uy = dy / total;
            let step = (dash_len + gap_len).max(2.0);
            let mut pos = 0.0;
            while pos < total {
                let end = (pos + dash_len).min(total);
                self.draw_line(
                    (from.0 + ux * pos, from.1 + uy * pos),
                    (from.0 + ux * end, from.1 + uy * end),
                    thickness,
                    colorref,
                    alpha,
                );
                pos += step;
            }
        }

        pub fn draw_polyline(
            &mut self,
            points: &[(f32, f32)],
            thickness: f32,
            colorref: u32,
            alpha: u8,
            dashed: bool,
        ) {
            if points.len() < 2 {
                return;
            }
            for seg in points.windows(2) {
                if dashed {
                    self.draw_dashed_line(seg[0], seg[1], thickness, colorref, alpha, 6.0, 4.0);
                } else {
                    self.draw_line(seg[0], seg[1], thickness, colorref, alpha);
                }
            }
        }

        pub fn fill_area_under_polyline(
            &mut self,
            points: &[(f32, f32)],
            baseline_y: i32,
            colorref: u32,
            top_alpha: u8,
            bottom_alpha: u8,
        ) {
            if points.len() < 2 {
                return;
            }
            let (r, g, b) = split_rgb(colorref);
            let min_y = points
                .iter()
                .map(|p| p.1)
                .fold(baseline_y as f32, f32::min);
            let span_y = ((baseline_y as f32) - min_y).max(1.0);
            let y_max = baseline_y.min(self.height);

            for seg in points.windows(2) {
                let (x0, y0) = seg[0];
                let (x1, y1) = seg[1];
                if (x1 - x0).abs() < 0.01 {
                    continue;
                }
                let col_start = (x0.ceil() as i32).max(0);
                let col_end = (x1.floor() as i32).min(self.width - 1);
                for px in col_start..=col_end {
                    let t = ((px as f32 - x0) / (x1 - x0)).clamp(0.0, 1.0);
                    let top_f = y0 + t * (y1 - y0);
                    let y_start = (top_f.floor() as i32).max(0);
                    for py in y_start..y_max {
                        let edge_cov = (py as f32 + 1.0 - top_f).clamp(0.0, 1.0);
                        let grad_t = (((py as f32) - min_y) / span_y).clamp(0.0, 1.0);
                        let a_base = f32::from(top_alpha) * (1.0 - grad_t)
                            + f32::from(bottom_alpha) * grad_t;
                        let a = (a_base * edge_cov).round() as u8;
                        self.blend_pixel(px, py, r, g, b, a);
                    }
                }
            }
        }

        pub fn draw_text(
            &mut self,
            text: &str,
            rect: UiRect,
            px_size: f32,
            weight: i32,
            colorref: u32,
            align: TextHAlign,
        ) {
            if text.is_empty() || rect.width() <= 0 || rect.height() <= 0 {
                return;
            }
            let w = self.width;
            let h = self.height;
            let win_rc: RECT = rect.to_win32();
            let buf = self.slice_mut();
            let _ = draw_text_dwrite_px(
                buf,
                w,
                h,
                UI_FONT_FAMILY,
                px_size,
                weight,
                text,
                win_rc,
                colorref,
                align,
            );
        }
    }

    impl Drop for AaCanvas {
        fn drop(&mut self) {
            // SAFETY: Blitting completed DIB onto target HDC and freeing owned GDI objects.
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

    #[inline]
    fn sdf_rounded_box(dx: f32, dy: f32, radius: f32) -> f32 {
        let qx = dx.max(0.0);
        let qy = dy.max(0.0);
        (qx * qx + qy * qy).sqrt() + dx.max(dy).min(0.0) - radius
    }
}
