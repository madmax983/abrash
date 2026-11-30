//! Kuwahara Filter Module
//!
//! A non-photorealistic post-processing filter that gives images a painterly,
//! oil-painting-like aesthetic while preserving hard edges.
//!
//! The filter works by calculating the mean and variance of colors in four
//! overlapping rectangular regions around each pixel. The pixel is then assigned
//! the mean color of the region with the lowest variance.
//!
//! Each region's sum/sum-of-squares is computed in O(1) via summed-area
//! tables (integral images) built once per call, instead of re-summing every
//! pixel in the (up to `radius+1`-per-side) region from scratch for every
//! output pixel. See `build_summed_area_tables`.

use crate::framebuffer::Framebuffer;
#[cfg(feature = "parallel")]
use rayon::prelude::*;
use std::cell::RefCell;

thread_local! {
    static KUWAHARA_BUFFER: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static KUWAHARA_SAT: RefCell<SatTables> = RefCell::new(SatTables::new());
}

/// Summed-area tables (integral images) for R, G, B and their squares.
///
/// Each table has shape `(height + 1) x (width + 1)` (row-major, `stride =
/// width + 1`), with a zeroed leading row/column so that an inclusive
/// rectangle sum `[x0..=x1] x [y0..=y1]` is a plain 4-point lookup:
/// `table[(y1+1)*stride + (x1+1)] - table[y0*stride + (x1+1)]
///     - table[(y1+1)*stride + x0] + table[y0*stride + x0]`.
struct SatTables {
    /// Interleaved `[sum_r, sum_g, sum_b, sum_r2, sum_g2, sum_b2]` per cell, so
    /// one rectangle query touches 4 cache lines / 4 bounds checks, not 24.
    data: Vec<[u64; 6]>,
}

impl SatTables {
    const fn new() -> Self {
        Self { data: Vec::new() }
    }

    /// Ensures the table is at least `(width+1)*(height+1)` long, and zeroes the
    /// guard row (index `0..stride`) and guard column (index `y * stride` for
    /// each row) so stale data from a previous, differently-shaped call can never
    /// leak into a rectangle-sum lookup.
    fn reset(&mut self, width: usize, height: usize) {
        let stride = width + 1;
        let len = stride * (height + 1);
        if self.data.len() < len {
            self.data.resize(len, [0; 6]);
        }
        self.data[..stride].fill([0; 6]);
        for y in 0..=height {
            self.data[y * stride] = [0; 6];
        }
    }
}

/// Builds all 6 summed-area tables from `src` (a `width x height` pixel
/// buffer in `0xAARRGGBB` order) in a single pass.
fn build_summed_area_tables(src: &[u32], width: usize, height: usize, sat: &mut SatTables) {
    sat.reset(width, height);
    let stride = width + 1;

    for y in 0..height {
        let mut running = [0u64; 6];
        let src_row = &src[y * width..(y + 1) * width];
        let (above, cur) = sat.data[y * stride..(y + 2) * stride].split_at_mut(stride);
        for (x, &pixel) in src_row.iter().enumerate() {
            let r = u64::from((pixel >> 16) & 0xFF);
            let g = u64::from((pixel >> 8) & 0xFF);
            let b = u64::from(pixel & 0xFF);
            running[0] += r;
            running[1] += g;
            running[2] += b;
            running[3] += r * r;
            running[4] += g * g;
            running[5] += b * b;
            let up = above[x + 1];
            let out = &mut cur[x + 1];
            for k in 0..6 {
                out[k] = up[k] + running[k];
            }
        }
    }
}

/// Inclusive rectangle sums `[x0..=x1] x [y0..=y1]` of all 6 tables.
#[inline]
fn rect_sums(
    table: &[[u64; 6]],
    stride: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
) -> [u64; 6] {
    // Grouped as (bottom-right + top-left) - (top-right + bottom-left): the
    // final subtraction can never underflow (true sums are >= 0).
    let br = table[(y1 + 1) * stride + (x1 + 1)];
    let tl = table[y0 * stride + x0];
    let tr = table[y0 * stride + (x1 + 1)];
    let bl = table[(y1 + 1) * stride + x0];
    let mut out = [0u64; 6];
    for k in 0..6 {
        out[k] = (br[k] + tl[k]) - (tr[k] + bl[k]);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn process_kuwahara_region(
    sat: &SatTables,
    stride: usize,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    dx_start: i32,
    dx_end: i32,
    dy_start: i32,
    dy_end: i32,
    best_num: &mut u64,
    best_den: &mut u64,
    best_color: &mut u32,
) {
    // Same clamping as a bounds-checked rectangle: for interior pixels (the
    // common case) this is a no-op, since the unclamped range is already
    // within `[0, width) x [0, height)`, exactly matching the original
    // interior fast-path's unclamped range.
    let px_start = (x + dx_start).clamp(0, width - 1) as usize;
    let px_end = (x + dx_end).clamp(0, width - 1) as usize;
    let py_start = (y + dy_start).clamp(0, height - 1) as usize;
    let py_end = (y + dy_end).clamp(0, height - 1) as usize;

    let count = ((px_end - px_start + 1) * (py_end - py_start + 1)) as u32;

    if count > 0 {
        let [sum_r, sum_g, sum_b, sum_r2, sum_g2, sum_b2] =
            rect_sums(&sat.data, stride, px_start, py_start, px_end, py_end).map(|v| v as u32);

        let count_u64 = u64::from(count);
        let sum_r_sq = u64::from(sum_r) * u64::from(sum_r);
        let sum_g_sq = u64::from(sum_g) * u64::from(sum_g);
        let sum_b_sq = u64::from(sum_b) * u64::from(sum_b);

        let scaled_var_r = count_u64 * u64::from(sum_r2) - sum_r_sq;
        let scaled_var_g = count_u64 * u64::from(sum_g2) - sum_g_sq;
        let scaled_var_b = count_u64 * u64::from(sum_b2) - sum_b_sq;

        let total_variance_num = scaled_var_r + scaled_var_g + scaled_var_b;
        let total_variance_den = count_u64 * count_u64;

        if u128::from(total_variance_num) * u128::from(*best_den)
            < u128::from(*best_num) * u128::from(total_variance_den)
        {
            *best_num = total_variance_num;
            *best_den = total_variance_den;

            let out_r = sum_r / count;
            let out_g = sum_g / count;
            let out_b = sum_b / count;

            *best_color = 0xFF00_0000 | (out_r << 16) | (out_g << 8) | out_b;
        }
    }
}

pub fn apply_kuwahara(fb: &mut Framebuffer, radius: i32) {
    if radius <= 0 {
        return;
    }

    let width = fb.width() as i32;
    let height = fb.height() as i32;

    // We must read from the original pixels and write to a new buffer
    // since the filter requires unmodified neighboring pixels.

    KUWAHARA_BUFFER.with(|buf| {
        let mut src_fb_vec = buf.borrow_mut();
        let size = (width * height) as usize;
        if src_fb_vec.len() < size {
            src_fb_vec.resize(size, 0);
        }

        let src_fb = &mut src_fb_vec[..size];
        src_fb.copy_from_slice(fb.as_slice());

        KUWAHARA_SAT.with(|sat_cell| {
            let mut sat = sat_cell.borrow_mut();
            build_summed_area_tables(src_fb, width as usize, height as usize, &mut sat);
            // Rebind as a plain shared reference (rather than `RefMut`) so it can
            // be safely captured by the `parallel` feature's `rayon` closure below.
            let sat: &SatTables = &sat;
            let stride = width as usize + 1;

            let dest_pixels = fb.as_mut_slice();

            #[cfg(feature = "parallel")]
            {
                dest_pixels
                    .par_chunks_exact_mut(width as usize)
                    .enumerate()
                    .for_each(|(y_usize, row)| {
                        let y = y_usize as i32;

                        for (x_usize, pixel_out) in row.iter_mut().enumerate() {
                            let x = x_usize as i32;

                            // The four regions around the center pixel (x, y):
                            // 0: Top-Left
                            // 1: Top-Right
                            // 2: Bottom-Left
                            // 3: Bottom-Right
                            let mut best_num = u64::MAX;
                            let mut best_den = 1u64;
                            let mut best_color = 0u32;

                            let regions = [
                                (-radius, 0, -radius, 0),
                                (0, radius, -radius, 0),
                                (-radius, 0, 0, radius),
                                (0, radius, 0, radius),
                            ];

                            for &(dx_start, dx_end, dy_start, dy_end) in &regions {
                                process_kuwahara_region(
                                    sat,
                                    stride,
                                    width,
                                    height,
                                    x,
                                    y,
                                    dx_start,
                                    dx_end,
                                    dy_start,
                                    dy_end,
                                    &mut best_num,
                                    &mut best_den,
                                    &mut best_color,
                                );
                            }

                            *pixel_out = best_color;
                        }
                    });
            }

            #[cfg(not(feature = "parallel"))]
            {
                dest_pixels
                    .chunks_exact_mut(width as usize)
                    .enumerate()
                    .for_each(|(y_usize, row)| {
                        let y = y_usize as i32;

                        for (x_usize, pixel_out) in row.iter_mut().enumerate() {
                            let x = x_usize as i32;

                            // The four regions around the center pixel (x, y):
                            // 0: Top-Left
                            // 1: Top-Right
                            // 2: Bottom-Left
                            // 3: Bottom-Right
                            let mut best_num = u64::MAX;
                            let mut best_den = 1u64;
                            let mut best_color = 0u32;

                            let regions = [
                                (-radius, 0, -radius, 0),
                                (0, radius, -radius, 0),
                                (-radius, 0, 0, radius),
                                (0, radius, 0, radius),
                            ];

                            for &(dx_start, dx_end, dy_start, dy_end) in &regions {
                                process_kuwahara_region(
                                    sat,
                                    stride,
                                    width,
                                    height,
                                    x,
                                    y,
                                    dx_start,
                                    dx_end,
                                    dy_start,
                                    dy_end,
                                    &mut best_num,
                                    &mut best_den,
                                    &mut best_color,
                                );
                            }

                            *pixel_out = best_color;
                        }
                    });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framebuffer::Framebuffer;

    #[test]
    fn test_kuwahara_bounds() {
        // Test with different framebuffer sizes to ensure no out-of-bounds panics
        let sizes = [(1, 1), (10, 10), (100, 1), (1, 100), (33, 47)];

        for (w, h) in sizes {
            let mut fb = Framebuffer::new(w, h).unwrap();
            fb.clear(0xFFFF_FFFF);

            // Should not panic with varying radii
            for radius in [1, 2, 5, 10] {
                apply_kuwahara(&mut fb, radius);
            }
        }
    }
}
