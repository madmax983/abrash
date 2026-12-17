//! CRT Monitor Post-Processing Filter
//!
//! Simulates the barrel distortion of a classic Cathode Ray Tube monitor.

use crate::framebuffer::Framebuffer;
use std::cell::RefCell;

/// Applies a CRT monitor barrel distortion effect to the framebuffer.
///
/// Pixels are mapped using a radial distortion function to curve the image
/// away from the center, mimicking the curvature of a physical CRT screen.
///
/// # Performance
///
/// Optimization: Uses a `thread_local!` buffer instead of allocating a new
/// `Vec` every frame. This eliminates a costly dynamic heap allocation
/// per frame, significantly improving performance on the hot path while
/// preventing in-place overwrite artifacts.
///
/// # Arguments
///
/// * `fb` - The framebuffer to modify in-place.
/// * `distortion` - The strength of the barrel distortion (e.g., 0.1 to 0.3).
pub fn apply_crt(fb: &mut Framebuffer, distortion: f32) {
    if distortion <= 0.0 {
        return;
    }

    let width = fb.width() as usize;
    let height = fb.height() as usize;

    if width == 0 || height == 0 {
        return;
    }

    let cx = width as f32 / 2.0;
    let cy = height as f32 / 2.0;

    thread_local! {
        static CRT_BUFFER: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
        static NX_CACHE: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
    }

    NX_CACHE.with(|nx_buf| {
        let mut nx_vec = nx_buf.borrow_mut();
        if nx_vec.len() != width {
            nx_vec.resize(width, 0.0);
            for x in 0..width {
                nx_vec[x] = (x as f32 - cx) / cx;
            }
        }
        let nx_cache = &nx_vec[..width];

        // To prevent in-place overwrite issues, we need to read from the original
        // and write to a copy, then copy back.
        CRT_BUFFER.with(|buf| {
            let mut new_pixels_vec = buf.borrow_mut();
            let size = width * height;
            if new_pixels_vec.len() < size {
                new_pixels_vec.resize(size, 0xFF00_0000);
            }
            let new_pixels = &mut new_pixels_vec[..size];
            let pixels = fb.as_slice();

            #[cfg(feature = "parallel")]
            {
                use rayon::prelude::*;
                new_pixels
                    .par_chunks_exact_mut(width)
                    .enumerate()
                    .for_each(|(y, row)| {
                        crt_row(row, pixels, nx_cache, y, cx, cy, height, distortion);
                    });
            }

            #[cfg(not(feature = "parallel"))]
            {
                for (y, row) in new_pixels.chunks_exact_mut(width).enumerate() {
                    crt_row(row, pixels, nx_cache, y, cx, cy, height, distortion);
                }
            }

            // Copy the distorted image back into the framebuffer
            fb.as_mut_slice().copy_from_slice(&new_pixels);
        });
    });
}

/// Source pixel index for destination column `x` of a row, or `None` if it falls
/// outside the framebuffer.
#[inline(always)]
fn crt_src_index(
    nx: f32,
    ny: f32,
    ny2: f32,
    distortion: f32,
    cx: f32,
    cy: f32,
    width: usize,
    height: usize,
) -> Option<usize> {
    // Radial distance squared, then barrel mapping r' = r * (1 + k * r^2).
    let r2 = nx * nx + ny2;
    let f = 1.0 + distortion * r2;
    let sx = nx * f;
    let sy = ny * f;
    let src_x = (sx * cx + cx) as i32;
    let src_y = (sy * cy + cy) as i32;
    if src_x >= 0 && src_x < width as i32 && src_y >= 0 && src_y < height as i32 {
        Some((src_y as usize) * width + (src_x as usize))
    } else {
        None
    }
}

/// Writes one distorted destination row.
///
/// For finite, moderate `distortion` the mapped source x is monotonic in the column
/// (every float op is monotonic in |nx| and the mapping is odd in nx) and the source y
/// depends only on |nx|, so the in-bounds columns form one contiguous span. The span
/// ends are found by scanning inward with the exact per-pixel expression; the interior
/// then needs no bounds tests, and the margins are written black directly.
#[allow(clippy::too_many_arguments)]
fn crt_row(
    row: &mut [u32],
    pixels: &[u32],
    nx_cache: &[f32],
    y: usize,
    cx: f32,
    cy: f32,
    height: usize,
    distortion: f32,
) {
    const BLACK: u32 = 0xFF00_0000;
    let width = row.len();
    let ny = (y as f32 - cy) / cy;
    let ny2 = ny * ny;
    let src_index =
        |x: usize| crt_src_index(nx_cache[x], ny, ny2, distortion, cx, cy, width, height);

    if !(distortion <= 1.0e6) {
        // NaN / absurd strengths break monotonicity; use the plain per-pixel path.
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = src_index(x).map_or(BLACK, |i| pixels[i]);
        }
        return;
    }

    let Some(lo) = (0..width).find(|&x| src_index(x).is_some()) else {
        row.fill(BLACK);
        return;
    };
    let hi = (lo..width)
        .rev()
        .find(|&x| src_index(x).is_some())
        .unwrap_or(lo)
        + 1;

    row[..lo].fill(BLACK);
    row[hi..].fill(BLACK);
    // Every column in `lo..hi` maps in bounds, so skip the range tests; the slice
    // index below still guards memory safety.
    for (nx, pixel) in nx_cache[lo..hi].iter().zip(row[lo..hi].iter_mut()) {
        let nx = *nx;
        let f = 1.0 + distortion * (nx * nx + ny2);
        let src_x = (nx * f * cx + cx) as i32;
        let src_y = (ny * f * cy + cy) as i32;
        *pixel = pixels[(src_y as usize) * width + (src_x as usize)];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original per-pixel implementation, kept as the behavioural reference.
    fn reference(fb: &Framebuffer, distortion: f32) -> Vec<u32> {
        let (w, h) = (fb.width() as usize, fb.height() as usize);
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        let mut out = vec![0xFF00_0000; w * h];
        for y in 0..h {
            let ny = (y as f32 - cy) / cy;
            for x in 0..w {
                let nx = (x as f32 - cx) / cx;
                let f = 1.0 + distortion * (nx * nx + ny * ny);
                let sx = ((nx * f) * cx + cx) as i32;
                let sy = ((ny * f) * cy + cy) as i32;
                if sx >= 0 && sx < w as i32 && sy >= 0 && sy < h as i32 {
                    out[y * w + x] = fb.as_slice()[sy as usize * w + sx as usize];
                }
            }
        }
        out
    }

    #[test]
    fn matches_reference_across_sizes_and_strengths() {
        for &(w, h) in &[(1u32, 1u32), (2, 3), (7, 5), (33, 17), (64, 48), (101, 60)] {
            for &d in &[1e-6f32, 0.05, 0.2, 0.9, 3.0, 50.0, 1.0e5] {
                let mut fb = Framebuffer::new(w, h).unwrap();
                for (i, p) in fb.as_mut_slice().iter_mut().enumerate() {
                    *p = 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8;
                }
                let expected = reference(&fb, d);
                apply_crt(&mut fb, d);
                assert_eq!(fb.as_slice(), &expected[..], "{w}x{h} d={d}");
            }
        }
    }
}
