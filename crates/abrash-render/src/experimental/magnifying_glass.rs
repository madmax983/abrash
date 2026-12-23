//! Magnifying Glass Filter
//!
//! A post-processing effect that simulates a magnifying glass moving over the screen.

use crate::framebuffer::Framebuffer;
#[cfg(feature = "parallel")]
use rayon::prelude::*;
use std::cell::RefCell;

thread_local! {
    static SOURCE_BUFFER: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static XCOLS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Exact `floor(sqrt(n))` for `n >= 0`.
fn isqrt(n: i32) -> i32 {
    let mut r = f64::from(n).sqrt() as i32;
    while r * r > n {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

/// Configuration for the magnifying glass effect.
#[derive(Debug, Clone, Copy)]
pub struct MagnifyingGlassConfig {
    /// The X coordinate of the center of the lens.
    pub center_x: i32,
    /// The Y coordinate of the center of the lens.
    pub center_y: i32,
    /// The radius of the lens in pixels.
    pub radius: i32,
    /// The magnification factor (e.g., 2.0 for 2x zoom).
    pub magnification: f32,
    /// The thickness of the lens border/rim in pixels.
    pub border_thickness: i32,
    /// The color of the lens border (0xAARRGGBB).
    pub border_color: u32,
}

impl Default for MagnifyingGlassConfig {
    fn default() -> Self {
        Self {
            center_x: 0,
            center_y: 0,
            radius: 100,
            magnification: 2.0,
            border_thickness: 3,
            border_color: 0xFF22_2222, // Dark gray
        }
    }
}

/// Applies a magnifying glass effect to the framebuffer.
///
/// Pixels within the lens radius are magnified by pulling from the source
/// closer to the lens center.
pub fn apply_magnifying_glass(fb: &mut Framebuffer, config: &MagnifyingGlassConfig) {
    let width = fb.width() as usize;
    let height = fb.height() as usize;

    if width == 0 || height == 0 || config.radius <= 0 {
        return;
    }

    // We must read from the original pixels while writing to the buffer.
    SOURCE_BUFFER.with(|buf| {
        let mut src_fb_vec = buf.borrow_mut();
        let size = width * height;
        if src_fb_vec.len() < size {
            src_fb_vec.resize(size, 0);
        }

        let src_pixels = &mut src_fb_vec[..size];
        src_pixels.copy_from_slice(fb.as_slice());

        let dest_pixels = fb.as_mut_slice();

        let cx = config.center_x;
        let cy = config.center_y;
        let r2 = config.radius * config.radius;
        let border_inner_r2 = (config.radius - config.border_thickness).max(0).pow(2);

        let inv_mag = if config.magnification > 0.0 {
            1.0 / config.magnification
        } else {
            1.0
        };

        let (w_i, h_i) = (width as i32, height as i32);
        let radius = config.radius;

        // Source column for each dx in [-radius, radius]; the per-pixel
        // float conversion and clamp then collapse to one table read.
        XCOLS.with(|cols| {
            let mut cols = cols.borrow_mut();
            cols.clear();
            cols.extend((-radius..=radius).map(|dx| {
                let src_x = cx + (dx as f32 * inv_mag) as i32;
                src_x.clamp(0, w_i - 1) as usize
            }));
            let xcols = cols.as_slice();

            // Pixels outside the lens are unmodified, so only rows of the
            // lens bounding box are visited, and in each row only the x-span
            // that lies inside the circle (found exactly with an integer
            // square root instead of a per-pixel distance test).
            let start_y = (cy - radius).max(0);
            let end_y = (cy + radius).clamp(0, h_i - 1);

            for y in start_y..=end_y {
                let dy = y - cy;
                let dy2 = dy * dy;
                if dy2 > r2 {
                    continue;
                }
                let half_out = isqrt(r2 - dy2);
                let lo = (cx - half_out).max(0);
                let hi = (cx + half_out).min(w_i - 1);
                if lo > hi {
                    continue;
                }
                let row = &mut dest_pixels[y as usize * width..(y as usize + 1) * width];

                // Interior is dist2 < border_inner_r2, i.e. |dx| <= half_in.
                let inner_left = border_inner_r2 - dy2;
                if inner_left < 1 {
                    row[lo as usize..=hi as usize].fill(config.border_color);
                    continue;
                }
                let half_in = isqrt(inner_left - 1).min(half_out);
                // Half-open column ranges [lo, left_end), [left_end, right_start),
                // [right_start, hi + 1) = border, lens interior, border.
                let left_end = (cx - half_in).clamp(lo, hi + 1);
                let right_start = (cx + half_in + 1).clamp(left_end, hi + 1);

                let src_y = cy + (dy as f32 * inv_mag) as i32;
                let src_row_off = src_y.clamp(0, h_i - 1) as usize * width;
                let src_row = &src_pixels[src_row_off..src_row_off + width];

                row[lo as usize..left_end as usize].fill(config.border_color);
                let xs =
                    &xcols[(left_end - cx + radius) as usize..(right_start - cx + radius) as usize];
                for (d, &sx) in row[left_end as usize..right_start as usize]
                    .iter_mut()
                    .zip(xs)
                {
                    *d = src_row[sx];
                }
                row[right_start as usize..=hi as usize].fill(config.border_color);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_magnifying_glass_basic() {
        let mut fb = Framebuffer::new(10, 10).unwrap();
        // Fill with black
        fb.clear(0xFF00_0000);

        // Draw a red pixel at the center (5, 5)
        fb.set_pixel(5, 5, 0xFFFF_0000);

        // Apply a magnifying glass over the center with 2x zoom
        let config = MagnifyingGlassConfig {
            center_x: 5,
            center_y: 5,
            radius: 3,
            magnification: 2.0,
            border_thickness: 0,
            border_color: 0,
        };

        apply_magnifying_glass(&mut fb, &config);

        // Because of the 2x magnification, the pixel at (5, 5) remains red
        assert_eq!(fb.get_pixel(5, 5), Some(0xFFFF_0000));

        // The pixel at (6, 5) would sample from dx=1, src_dx=0.5 -> 0, so src_x = 5.
        // This means the red pixel is magnified!
        assert_eq!(fb.get_pixel(6, 5), Some(0xFFFF_0000));
        assert_eq!(fb.get_pixel(4, 5), Some(0xFFFF_0000));
        assert_eq!(fb.get_pixel(5, 6), Some(0xFFFF_0000));
        assert_eq!(fb.get_pixel(5, 4), Some(0xFFFF_0000));
    }

    /// Original per-pixel implementation, kept as the behavioural reference.
    fn reference(fb: &mut Framebuffer, c: &MagnifyingGlassConfig) {
        let (w, h) = (fb.width() as i32, fb.height() as i32);
        let src = fb.as_slice().to_vec();
        let r2 = c.radius * c.radius;
        let inner = (c.radius - c.border_thickness).max(0).pow(2);
        let inv = if c.magnification > 0.0 {
            1.0 / c.magnification
        } else {
            1.0
        };
        for y in (c.center_y - c.radius).max(0)..=(c.center_y + c.radius).clamp(0, h - 1) {
            for x in (c.center_x - c.radius).max(0)..=(c.center_x + c.radius).clamp(0, w - 1) {
                let (dx, dy) = (x - c.center_x, y - c.center_y);
                let d2 = dx * dx + dy * dy;
                if d2 > r2 {
                    continue;
                }
                let v = if d2 >= inner {
                    c.border_color
                } else {
                    let sx = (c.center_x + (dx as f32 * inv) as i32).clamp(0, w - 1);
                    let sy = (c.center_y + (dy as f32 * inv) as i32).clamp(0, h - 1);
                    src[(sy * w + sx) as usize]
                };
                fb.as_mut_slice()[(y * w + x) as usize] = v;
            }
        }
    }

    #[test]
    fn test_magnifying_glass_matches_per_pixel_reference() {
        for &(w, h) in &[(64u32, 48u32), (5, 40), (40, 5), (1, 1)] {
            for &(cx, cy) in &[(32, 24), (0, 0), (-10, 20), (70, 50), (3, -8), (63, 47)] {
                for &radius in &[1, 2, 7, 20, 100] {
                    for &(mag, border) in &[(2.0, 3), (0.5, 0), (1.0, 50), (3.3, -4), (0.0, 1)] {
                        let cfg = MagnifyingGlassConfig {
                            center_x: cx,
                            center_y: cy,
                            radius,
                            magnification: mag,
                            border_thickness: border,
                            border_color: 0xFF12_3456,
                        };
                        let mut a = Framebuffer::new(w, h).unwrap();
                        for (i, p) in a.as_mut_slice().iter_mut().enumerate() {
                            *p = 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761);
                        }
                        let mut b = Framebuffer::new(w, h).unwrap();
                        b.as_mut_slice().copy_from_slice(a.as_slice());
                        apply_magnifying_glass(&mut a, &cfg);
                        reference(&mut b, &cfg);
                        assert_eq!(a.as_slice(), b.as_slice(), "{w}x{h} {cfg:?}");
                    }
                }
            }
        }
    }
}
