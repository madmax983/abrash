//! Dithering algorithms for retro aesthetics.
//!
//! Provides Ordered Dithering (Bayer) and Floyd-Steinberg error diffusion
//! to reduce color depth while preserving visual detail.

use crate::framebuffer::Framebuffer;

/// Dithering algorithm to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DitherMode {
    /// Ordered Dithering with 2x2 Bayer matrix.
    Ordered2x2,
    /// Ordered Dithering with 4x4 Bayer matrix.
    Ordered4x4,
    /// Ordered Dithering with 8x8 Bayer matrix.
    Ordered8x8,
    /// Floyd-Steinberg Error Diffusion.
    FloydSteinberg,
}

/// Configuration for the dithering effect.
#[derive(Debug, Clone, Copy)]
pub struct DitherConfig {
    /// The algorithm to use.
    pub mode: DitherMode,
    /// Target bits per channel (1-8).
    /// e.g., 1 bit = 2 levels (0, 255).
    ///       2 bits = 4 levels (0, 85, 170, 255).
    pub color_depth: u8,
}

impl Default for DitherConfig {
    fn default() -> Self {
        Self {
            mode: DitherMode::Ordered4x4,
            color_depth: 1, // 1-bit per channel (8 colors total)
        }
    }
}

/// Applies dithering to the framebuffer in-place.
///
/// # Arguments
///
/// * `fb` - The framebuffer to modify.
/// * `config` - Dithering configuration.
/// Replaced `.chunks_mut(width)` with `.chunks_exact_mut(width)` to eliminate
pub fn apply_dither(fb: &mut Framebuffer, config: DitherConfig) {
    match config.mode {
        DitherMode::Ordered2x2 => apply_ordered_dither::<2, 4>(fb, config.color_depth, &BAYER_2X2),
        DitherMode::Ordered4x4 => apply_ordered_dither::<4, 16>(fb, config.color_depth, &BAYER_4X4),
        DitherMode::Ordered8x8 => apply_ordered_dither::<8, 64>(fb, config.color_depth, &BAYER_8X8),
        DitherMode::FloydSteinberg => apply_floyd_steinberg(fb, config.color_depth),
    }
}

// Bayer Matrices (Normalized 0..Size*Size-1)

#[rustfmt::skip]
const BAYER_2X2: [u8; 4] = [
    0, 2,
    3, 1
];

#[rustfmt::skip]
const BAYER_4X4: [u8; 16] = [
    0, 8, 2, 10,
    12, 4, 14, 6,
    3, 11, 1, 9,
    15, 7, 13, 5
];

#[rustfmt::skip]
const BAYER_8X8: [u8; 64] = [
    0, 32, 8, 40, 2, 34, 10, 42,
    48, 16, 56, 24, 50, 18, 58, 26,
    12, 44, 4, 36, 14, 46, 6, 38,
    60, 28, 52, 20, 62, 30, 54, 22,
    3, 35, 11, 43, 1, 33, 9, 41,
    51, 19, 59, 27, 49, 17, 57, 25,
    15, 47, 7, 39, 13, 45, 5, 37,
    63, 31, 55, 23, 61, 29, 53, 21
];

fn apply_ordered_dither<const N: usize, const NN: usize>(
    fb: &mut Framebuffer,
    depth: u8,
    matrix: &[u8; NN],
) {
    let mut quantize_lut = [0u8; 512];
    for i in 0..512 {
        quantize_lut[i] = quantize((i as f32) - 128.0, depth);
    }

    let width = fb.width() as usize;
    let height = fb.height() as usize;
    let pixels = fb.as_mut_slice();

    let levels = (1 << depth) - 1;
    let step = 255.0 / levels as f32;
    // Scale factor for the Bayer matrix to match the step size
    // matrix value M in [0, N^2-1].
    // Normalized: M / N^2 - 0.5 (range -0.5 to 0.5 approx)
    // Offset = Normalized * step
    let matrix_scale = step / NN as f32;

    // Precompute offset table mapped to integer space (the +128 LUT bias is folded in).
    let mut offset_table = [[0i32; N]; N];
    for (i, &m) in matrix.iter().enumerate() {
        let bayer_val = f32::from(m);
        let offset = (bayer_val - NN as f32 * 0.5) * matrix_scale;
        // ⚡ Bolt: Replace f32::round() with fast integer casting
        // The coordinates are shifted by 16384.0 to ensure they are always positive
        offset_table[i / N][i % N] = ((offset + 16384.5) as i32 as f32 - 16384.0) as i32 + 128;
    }

    let dither = |pixel: u32, bias: i32| -> u32 {
        let r = ((pixel >> 16) & 0xFF) as i32;
        let g = ((pixel >> 8) & 0xFF) as i32;
        let b = (pixel & 0xFF) as i32;
        let r_new = quantize_lut[(r + bias).clamp(0, 511) as usize];
        let g_new = quantize_lut[(g + bias).clamp(0, 511) as usize];
        let b_new = quantize_lut[(b + bias).clamp(0, 511) as usize];
        (pixel & 0xFF00_0000)
            | (u32::from(r_new) << 16)
            | (u32::from(g_new) << 8)
            | u32::from(b_new)
    };

    // ⚡ Bolt: `N` is a compile-time constant, so the per-pixel `x % N` / `y % N`
    // divisions become a fixed-length inner loop over the matrix row.
    for (y, row) in pixels.chunks_exact_mut(width).take(height).enumerate() {
        let offsets = &offset_table[y % N];
        let mut chunks = row.chunks_exact_mut(N);
        for chunk in &mut chunks {
            for (pixel_out, &bias) in chunk.iter_mut().zip(offsets.iter()) {
                *pixel_out = dither(*pixel_out, bias);
            }
        }
        for (pixel_out, &bias) in chunks.into_remainder().iter_mut().zip(offsets.iter()) {
            *pixel_out = dither(*pixel_out, bias);
        }
    }
}

fn apply_floyd_steinberg(fb: &mut Framebuffer, depth: u8) {
    let width = fb.width() as usize;
    let height = fb.height() as usize;
    let pixels = fb.as_mut_slice();

    if width == 0 || height == 0 {
        return;
    }

    let mut quantize_lut = [0u8; 512];
    for i in 0..512 {
        quantize_lut[i] = quantize((i as f32) - 128.0, depth);
    }

    // ⚡ Bolt: Rows carry one padding cell on each side (pixel x lives at x + 1), so the
    // diffusion writes need no `x > 0` / `x + 1 < width` / `y + 1 < height` branches.
    // Error pushed into padding (or past the last row) is never read back.
    let mut curr_row = vec![[0.0f32; 3]; width + 2];
    let mut next_row = vec![[0.0f32; 3]; width + 2];

    let load_row = |dst: &mut [[f32; 3]], src: &[u32]| {
        for (d, &p) in dst[1..=width].iter_mut().zip(src) {
            *d = [
                ((p >> 16) & 0xFF) as f32,
                ((p >> 8) & 0xFF) as f32,
                (p & 0xFF) as f32,
            ];
        }
    };

    load_row(&mut curr_row, &pixels[..width]);

    // Round-to-nearest via integer cast, biased by +128 for the LUT.
    let lut_index = |v: f32| -> usize {
        (((v + 16384.5) as i32 as f32 - 16384.0) as i32 + 128).clamp(0, 511) as usize
    };

    for y in 0..height {
        if y + 1 < height {
            load_row(&mut next_row, &pixels[(y + 1) * width..(y + 2) * width]);
        }

        let row = &mut pixels[y * width..(y + 1) * width];
        for (x, out) in row.iter_mut().enumerate() {
            let [r_old, g_old, b_old] = curr_row[x + 1];

            let r_new = quantize_lut[lut_index(r_old)];
            let g_new = quantize_lut[lut_index(g_old)];
            let b_new = quantize_lut[lut_index(b_old)];

            *out = (*out & 0xFF00_0000)
                | (u32::from(r_new) << 16)
                | (u32::from(g_new) << 8)
                | u32::from(b_new);

            let err = [
                r_old - f32::from(r_new),
                g_old - f32::from(g_new),
                b_old - f32::from(b_new),
            ];

            add_error(&mut curr_row[x + 2], err, 7.0 / 16.0);
            add_error(&mut next_row[x], err, 3.0 / 16.0);
            add_error(&mut next_row[x + 1], err, 5.0 / 16.0);
            add_error(&mut next_row[x + 2], err, 1.0 / 16.0);
        }
        std::mem::swap(&mut curr_row, &mut next_row);
    }
}

#[inline(always)]
fn add_error(cell: &mut [f32; 3], err: [f32; 3], factor: f32) {
    cell[0] += err[0] * factor;
    cell[1] += err[1] * factor;
    cell[2] += err[2] * factor;
}

/// Quantizes a value to the specified bit depth.
fn quantize(val: f32, depth: u8) -> u8 {
    let val = val.clamp(0.0, 255.0);
    let levels = (1 << depth) - 1;
    let step = 255.0 / levels as f32;

    // ⚡ Bolt: Replace f32::round() with fast integer casting
    let level = ((val / step) + 16384.5) as i32 as f32 - 16384.0;
    (((level * step) + 16384.5) as i32 as f32 - 16384.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quantize() {
        // 1-bit depth: 0 or 255
        assert_eq!(quantize(0.0, 1), 0);
        assert_eq!(quantize(255.0, 1), 255);
        assert_eq!(quantize(100.0, 1), 0); // Closer to 0? 100/255 = 0.39 -> 0
        assert_eq!(quantize(200.0, 1), 255); // Closer to 255? 200/255 = 0.78 -> 1

        // 2-bit depth: 0, 85, 170, 255
        // Step = 85.
        assert_eq!(quantize(40.0, 2), 0); // 40/85 = 0.47 -> 0
        assert_eq!(quantize(50.0, 2), 85); // 50/85 = 0.58 -> 1 -> 85
        // Wait, 1.49 rounds to 1. 1.5 rounds to 2.
        // 127 is closer to 170? |127-170|=43. |127-85|=42.
        // 42 < 43. So it should be 85.
        assert_eq!(quantize(127.0, 2), 85); // Let's check logic.
        // 127 / 85 = 1.494. Round -> 1. 1*85 = 85. Correct.
    }

    #[test]
    fn test_ordered_dither_changes_pixels() {
        let mut fb = Framebuffer::new(4, 4).unwrap();
        // Set to mid-gray
        fb.clear(0xFF80_8080);

        let config = DitherConfig {
            mode: DitherMode::Ordered2x2,
            color_depth: 1,
        };

        apply_dither(&mut fb, config);

        // Check that we have variation
        let mut has_white = false;
        let mut has_black = false;

        for y in 0..4 {
            for x in 0..4 {
                let p = fb.get_pixel(x, y).unwrap();
                let r = (p >> 16) & 0xFF;
                if r > 200 {
                    has_white = true;
                }
                if r < 50 {
                    has_black = true;
                }
            }
        }

        assert!(has_white, "Should have white pixels");
        assert!(has_black, "Should have black pixels");
    }

    #[test]
    fn test_floyd_steinberg_smooth() {
        let width = 10;
        let height = 2;
        let mut fb = Framebuffer::new(width, height).unwrap();
        // Gradient
        for x in 0..width {
            let val = (x as f32 / width as f32 * 255.0) as u32;
            let color = 0xFF00_0000 | (val << 16) | (val << 8) | val;
            fb.set_pixel(x as i32, 0, color);
            fb.set_pixel(x as i32, 1, color);
        }

        let config = DitherConfig {
            mode: DitherMode::FloydSteinberg,
            color_depth: 1,
        };

        apply_dither(&mut fb, config);

        // Gradient should be dithered
        let p0 = fb.get_pixel(0, 0).unwrap() & 0xFF;
        let p9 = fb.get_pixel(9, 0).unwrap() & 0xFF;

        assert_eq!(p0, 0, "Start should be black");
        assert_eq!(p9, 255, "End should be white");

        // Middle should be mixed
        let _p5 = fb.get_pixel(5, 0).unwrap() & 0xFF;
        // Could be either, but FS usually produces patterns.
        // Just checking it runs without panic.
    }

    #[test]
    fn test_apply_ordered_dither_exact() {
        let mut fb = Framebuffer::new(2, 2).unwrap();
        // Constant gray value slightly above halfway point
        fb.clear(0xFF_8C_8C_8C); // 140

        // Depth 1 means thresholds at 0 and 255.
        let config = DitherConfig {
            mode: DitherMode::Ordered2x2,
            color_depth: 1,
        };

        apply_dither(&mut fb, config);

        // BAYER_2X2 is:
        // [ 0, 2 ]
        // [ 3, 1 ]
        // With step = 255.0. Size = 2.
        // matrix_scale = 255.0 / 4.0 = 63.75
        //
        // Offsets:
        // (0 - 2.0) * 63.75 = -127.5
        // (2 - 2.0) * 63.75 = 0.0
        // (3 - 2.0) * 63.75 = 63.75
        // (1 - 2.0) * 63.75 = -63.75
        //
        // Input: 140
        //
        // Pixel (0,0): val=0 -> offset = -128. Input+offset = 12. Quantize(12) = 0
        // Pixel (1,0): val=2 -> offset = 0. Input+offset = 140. Quantize(140) = 255
        // Pixel (0,1): val=3 -> offset = 64. Input+offset = 204. Quantize(204) = 255
        // Pixel (1,1): val=1 -> offset = -64. Input+offset = 76. Quantize(76) = 0

        assert_eq!(fb.get_pixel(0, 0).unwrap() & 0xFF, 0);
        assert_eq!(fb.get_pixel(1, 0).unwrap() & 0xFF, 255);
        assert_eq!(fb.get_pixel(0, 1).unwrap() & 0xFF, 255);
        assert_eq!(fb.get_pixel(1, 1).unwrap() & 0xFF, 0);
    }

    #[test]
    fn test_apply_floyd_steinberg_exact() {
        let mut fb = Framebuffer::new(3, 2).unwrap();
        // Start with a mid-gray image
        fb.clear(0xFF_80_80_80); // 128

        let config = DitherConfig {
            mode: DitherMode::FloydSteinberg,
            color_depth: 1,
        };

        apply_dither(&mut fb, config);

        // Top Left (0, 0)
        // input 128 -> quantize -> 255
        // Error = 128 - 255 = -127
        // (1, 0) gets + 7/16 * (-127) = -55.56
        // -> input becomes 128 - 55.56 = 72.44
        // (0, 1) gets + 5/16 * (-127) = -39.68
        // (1, 1) gets + 1/16 * (-127) = -7.93

        // (0, 0) is white
        assert_eq!(fb.get_pixel(0, 0).unwrap() & 0xFF, 255);

        // Next pixel (1, 0) is 72.44 -> quantize -> 0
        // Error = 72.44 - 0 = 72.44
        assert_eq!(fb.get_pixel(1, 0).unwrap() & 0xFF, 0);

        // (0, 1) had base 128, got -39.68 from (0,0) and +3/16*(72.44) from (1,0)
        // 128 - 39.68 + 13.58 = 101.9 -> quantize -> 0
        assert_eq!(fb.get_pixel(0, 1).unwrap() & 0xFF, 0);
    }
}
