//! Anaglyph 3D Stereoscopic Effect.
//!
//! Creates a retro red-cyan 3D stereoscopic image by offsetting the red color
//! channel based on the depth from the `ZBuffer`.

use crate::framebuffer::Framebuffer;
use crate::zbuffer::ZBuffer;

/// Configuration for the Anaglyph 3D effect.
#[derive(Debug, Clone, Copy)]
pub struct AnaglyphConfig {
    /// The maximum horizontal pixel offset for objects closest to the camera.
    pub max_offset: u32,
    /// The depth value representing the focal plane (where offset is 0).
    pub focal_depth: f32,
}

impl Default for AnaglyphConfig {
    fn default() -> Self {
        Self {
            max_offset: 10,
            focal_depth: 2.0,
        }
    }
}

/// Applies the Anaglyph 3D effect.
///
/// Modifies the framebuffer in place by shifting the red channel horizontally
/// based on the corresponding pixel depth in the `ZBuffer`.
///
/// Replaced `.chunks_mut(width)` with `.chunks_exact_mut(width)` to eliminate
pub fn apply_anaglyph(fb: &mut Framebuffer, zb: &ZBuffer, config: AnaglyphConfig) {
    if config.max_offset == 0 {
        return;
    }

    let width = fb.width() as usize;
    let height = fb.height() as usize;

    // We need a temporary copy of the original framebuffer to sample from
    // while writing to the destination framebuffer, because the shift depends
    // on depth and we don't want to overwrite pixels we haven't processed yet.
    // Or we can process row by row and only buffer a row. Let's buffer rows for better memory efficiency.

    let mut temp_row_red = vec![0u32; width];
    let mut temp_row_depth = vec![0.0f32; width];
    #[cfg(not(feature = "parallel"))]
    let mut scratch = RowScratch::default();

    let pixels = fb.as_mut_slice();
    let depths = zb.as_slice();

    #[cfg(feature = "parallel")]
    {
        // To prevent clippy linting unused imports without `parallel` feature
        #[allow(unused_imports)]
        use rayon::prelude::*;

        // Thread-local buffers for parallel execution
        std::thread_local! {
            static ROW_BUFFERS: std::cell::RefCell<(Vec<u32>, Vec<f32>, RowScratch)> = std::cell::RefCell::new((Vec::new(), Vec::new(), RowScratch::default()));
        }

        pixels
            .par_chunks_exact_mut(width)
            .enumerate()
            .for_each(|(y, row_pixels)| {
                ROW_BUFFERS.with(|buffers| {
                    let mut b = buffers.borrow_mut();
                    if b.0.len() < width {
                        b.0.resize(width, 0);
                        b.1.resize(width, 0.0);
                    }

                    let (ref mut b_0, ref mut b_1, ref mut scr) = *b;
                    let t_red = &mut b_0[..width];
                    let t_depth = &mut b_1[..width];

                    // Copy row data
                    t_red.copy_from_slice(row_pixels);
                    let row_start = y * width;
                    t_depth.copy_from_slice(&depths[row_start..row_start + width]);

                    process_row(row_pixels, t_red, t_depth, width, config, scr);
                });
            });
    }

    #[cfg(not(feature = "parallel"))]
    {
        pixels
            .chunks_exact_mut(width)
            .enumerate()
            .for_each(|(y, row_pixels)| {
                // Copy row data
                temp_row_red.copy_from_slice(row_pixels);
                let row_start = y * width;
                temp_row_depth.copy_from_slice(&depths[row_start..row_start + width]);

                process_row(
                    row_pixels,
                    &temp_row_red,
                    &temp_row_depth,
                    width,
                    config,
                    &mut scratch,
                );
            });
    }
}

/// Per-row scratch buffers reused across rows so `process_row` never allocates.
#[derive(Default)]
struct RowScratch {
    shift: Vec<i32>,
    best_depth: Vec<f32>,
    best_red: Vec<u32>,
}

fn process_row(
    row_pixels: &mut [u32],
    orig_red: &[u32],
    depths: &[f32],
    width: usize,
    config: AnaglyphConfig,
    scratch: &mut RowScratch,
) {
    let max_off = config.max_offset as i32;
    scratch.shift.resize(width, 0);
    scratch.best_depth.resize(width, f32::INFINITY);
    scratch.best_red.resize(width, 0);
    let shifts = &mut scratch.shift[..width];
    let best_depth = &mut scratch.best_depth[..width];
    let best_red = &mut scratch.best_red[..width];

    // ⚡ Bolt: The previous implementation gathered, for every output x, over a
    // (2*max_offset+1)-wide window and recomputed each source's shift (a divide,
    // clamp and float round) every time. Each source's shift depends only on its
    // own depth, so compute it once per source and scatter its red to the target.
    // Sources are visited in ascending order with a strict `<`, which keeps the
    // original tie-break (lowest src_x wins among equal depths).
    for (shift, &d) in shifts.iter_mut().zip(depths) {
        *shift = if d.is_infinite() {
            -max_off
        } else {
            let mut normalized_shift = 1.0 - (d / config.focal_depth);
            normalized_shift = normalized_shift.clamp(-1.0, 1.0);
            // ⚡ Bolt: Replace f32::round() with fast integer casting
            (((normalized_shift * config.max_offset as f32) + 16384.5) as i32 as f32 - 16384.0)
                as i32
        };
    }
    best_depth.fill(f32::INFINITY);

    let width_i32 = width as i32;
    for src_x in 0..width {
        let d = depths[src_x];
        if d.is_infinite() {
            continue;
        }
        let target = src_x as i32 + shifts[src_x];
        if target >= 0 && target < width_i32 {
            let t = target as usize;
            if d < best_depth[t] {
                best_depth[t] = d;
                best_red[t] = (orig_red[src_x] >> 16) & 0xFF;
            }
        }
    }

    for x in 0..width {
        let current_pixel = orig_red[x];
        let g = (current_pixel >> 8) & 0xFF;
        let b = current_pixel & 0xFF;
        let a = (current_pixel >> 24) & 0xFF;

        let mut best_r;
        if best_depth[x] == f32::INFINITY {
            // Nobody finite shifted here; an infinite-depth background pixel shifts
            // by -max_offset, so the only candidate source is x + max_offset.
            best_r = (current_pixel >> 16) & 0xFF;
            let src_x = x as i64 + i64::from(max_off);
            if src_x < width as i64 && depths[src_x as usize].is_infinite() {
                best_r = (orig_red[src_x as usize] >> 16) & 0xFF;
            }
            // Our own red moved away and nobody replaced it.
            if shifts[x] != 0 {
                best_r = 0;
            }
        } else {
            best_r = best_red[x];
        }

        row_pixels[x] = (a << 24) | (best_r << 16) | (g << 8) | b;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_apply_anaglyph() {
        let mut fb = Framebuffer::new(10, 1).unwrap();
        let mut zb = ZBuffer::new(10, 1).unwrap();

        // Fill with white
        fb.clear(0xFF_FFFFFF);
        // Set middle pixel depth to be closer than focal depth
        zb.test_and_set(5, 0, 1.0); // Focus plane is at 2.0, this is closer.

        let config = AnaglyphConfig {
            max_offset: 2,
            focal_depth: 2.0,
        };

        apply_anaglyph(&mut fb, &zb, config);

        // The red channel of pixel 5 should have shifted right (or left, depending on convention)
        // leaving pixel 5 looking cyan, and the destination pixel looking red (if background was dark)
        // Since background is white, moving red away from 5 means 5 loses red -> cyan (0xFF_00FFFF).
        let p5 = fb.get_pixel(5, 0).unwrap();

        // Assert it's no longer white, but cyan
        assert_eq!(
            p5, 0xFF_00FFFF,
            "Pixel at depth < focal should lose its red channel and become cyan"
        );
    }
}
