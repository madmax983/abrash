//! Black Hole post-processing effect.
//!
//! Simulates gravitational lensing by distorting light around a massive central point.

use crate::framebuffer::Framebuffer;

#[cfg(feature = "parallel")]
use rayon::prelude::*;

/// Applies a Black Hole gravitational lensing effect to the framebuffer.
///
/// Light is bent around the central point (`center_x`, `center_y`) based on its `mass`.
/// Pixels closer to the center than `mass` are inside the event horizon and become black.
///
/// * `fb`: The Framebuffer to modify.
/// * `center_x`: The x-coordinate of the black hole center.
/// * `center_y`: The y-coordinate of the black hole center.
/// * `mass`: The gravitational mass/radius of the event horizon.
pub fn apply_black_hole(fb: &mut Framebuffer, center_x: f32, center_y: f32, mass: f32) {
    if mass <= 0.0 {
        return;
    }

    let width = fb.width() as usize;
    let height = fb.height() as usize;
    let mass_sq = mass * mass;

    // Bolt Performance Optimization:
    // We must clone the source framebuffer because this is a spatial effect where a
    // destination pixel might need to sample from an arbitrary source location.
    // By hoisting this buffer into a `thread_local!` we eliminate a `Vec` heap allocation
    // (via `.to_vec()`) per frame, reducing memory fragmentation and allocation overhead.
    thread_local! {
        static SOURCE_PIXELS: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    SOURCE_PIXELS.with(|buf| {
        let mut src_pixels = buf.borrow_mut();
        src_pixels.clear();
        src_pixels.extend_from_slice(fb.as_slice());

        // Extract a primitive slice to prevent capturing the `!Send` `RefMut` in the Rayon closure
        let src_pixels_slice = src_pixels.as_slice();
        let dst_pixels = fb.as_mut_slice();

        #[cfg(feature = "parallel")]
        let row_iter = dst_pixels.par_chunks_exact_mut(width).enumerate();
        #[cfg(not(feature = "parallel"))]
        let row_iter = dst_pixels.chunks_exact_mut(width).enumerate();

        // Copy captured scalars into locals so the per-pixel loop does not
        // reload them through references after every pixel store.
        let wf = width as f32;
        let hf = height as f32;
        // Widths/heights above 2^24 are not exactly representable as f32, so
        // the float bounds test below is only used when it is exact.
        let float_bounds_exact = width <= (1 << 24) && height <= (1 << 24);

        row_iter.for_each(|(y, row)| {
            let dy = (y as f32) - center_y;
            let dy_sq = dy * dy;

            for (x, pixel) in row.iter_mut().enumerate() {
                let dx = (x as f32) - center_x;
                let dist_sq = dx * dx + dy_sq;

                // Inside the Event Horizon
                if dist_sq <= mass_sq {
                    *pixel = 0xFF00_0000; // Pitch Black
                    continue;
                }

                // Gravitational Lensing Distortion
                // Instead of a strict Newtonian simulation, we use a simple functional approximation:
                // The perceived light ray is bent, so we look "outward" for the source pixel.
                // A simple mapping: distance' = distance / (1 - mass/distance)
                let dist = dist_sq.sqrt();

                // The closer to mass, the closer to 1.0 (1 - 0.99) -> 0.01
                // So distortion becomes very small, making 1.0/distortion very large.
                let distortion = 1.0 - (mass / dist);

                // To prevent sampling infinitely far away right at the boundary, clamp it slightly
                let clamped_distortion = distortion.max(0.01);

                let fx = center_x + dx / clamped_distortion;
                let fy = center_y + dy / clamped_distortion;

                // `fx as i32 >= 0 && < width` is equivalent to `-1 < fx < width`
                // (truncation toward zero; NaN casts to 0 so it passes both
                // forms). One float compare pair replaces the saturating casts.
                let in_bounds = if float_bounds_exact {
                    !(fx <= -1.0) && !(fx >= wf) && !(fy <= -1.0) && !(fy >= hf)
                } else {
                    let (sx, sy) = (fx as i32, fy as i32);
                    sx >= 0 && sx < width as i32 && sy >= 0 && sy < height as i32
                };

                *pixel = if in_bounds {
                    src_pixels_slice[(fy as u32 as usize) * width + (fx as u32 as usize)]
                } else {
                    // Out of bounds space is black
                    0xFF00_0000
                };
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_apply_black_hole_event_horizon() {
        let mut fb = Framebuffer::new(10, 10).unwrap();
        fb.clear(0xFF_FFFFFF); // Fill with white

        // Put a black hole at (5, 5) with mass 2.0
        apply_black_hole(&mut fb, 5.0, 5.0, 2.0);

        // Center should be completely black
        assert_eq!(fb.get_pixel(5, 5).unwrap(), 0xFF00_0000);

        // Point just outside might be distorted but not black hole black (it samples white)
        // Wait, the edges of the buffer might be black if it samples out of bounds.
        // Let's just check the center is black.
    }

    #[test]
    fn test_apply_black_hole_zero_mass() {
        let mut fb = Framebuffer::new(10, 10).unwrap();
        fb.clear(0xFF_FF0000); // Red

        apply_black_hole(&mut fb, 5.0, 5.0, 0.0);

        // Should do absolutely nothing
        for &pixel in fb.as_slice() {
            assert_eq!(pixel, 0xFF_FF0000);
        }
    }

    #[test]
    fn matches_cast_based_reference() {
        let (w, h) = (37usize, 23usize);
        for &(cx, cy, mass) in &[
            (18.0f32, 11.0f32, 5.0f32),
            (-10.0, 30.0, 8.0),
            (3.5, 2.5, 20.0),
            (100.0, -50.0, 3.0),
        ] {
            let mut fb = Framebuffer::new(w as u32, h as u32).unwrap();
            for (i, p) in fb.as_mut_slice().iter_mut().enumerate() {
                *p = 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8;
            }
            let src = fb.as_slice().to_vec();
            apply_black_hole(&mut fb, cx, cy, mass);
            for y in 0..h {
                for x in 0..w {
                    let dx = x as f32 - cx;
                    let dy = y as f32 - cy;
                    let d2 = dx * dx + dy * dy;
                    let expected = if d2 <= mass * mass {
                        0xFF00_0000
                    } else {
                        let k = (1.0 - mass / d2.sqrt()).max(0.01);
                        let sx = (cx + dx / k) as i32;
                        let sy = (cy + dy / k) as i32;
                        if sx >= 0 && sx < w as i32 && sy >= 0 && sy < h as i32 {
                            src[sy as usize * w + sx as usize]
                        } else {
                            0xFF00_0000
                        }
                    };
                    assert_eq!(fb.as_slice()[y * w + x], expected, "({x},{y})");
                }
            }
        }
    }
}
