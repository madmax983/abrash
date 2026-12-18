//! Color Blindness Simulator Filter
//!
//! A post-processing effect that simulates various types of color vision deficiencies (CVD).

use crate::framebuffer::Framebuffer;

#[cfg(feature = "parallel")]
use rayon::prelude::*;

/// The types of color blindness that can be simulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorBlindnessType {
    /// Red-blindness.
    Protanopia,
    /// Green-blindness.
    Deuteranopia,
    /// Blue-blindness.
    Tritanopia,
    /// Complete color blindness (monochromacy).
    Achromatopsia,
}

/// Applies a color blindness simulation filter to the framebuffer.
///
/// # Arguments
///
/// * `fb` - The framebuffer to modify in-place.
/// * `cvd_type` - The type of color blindness to simulate.
pub fn apply_color_blindness(fb: &mut Framebuffer, cvd_type: ColorBlindnessType) {
    let pixels = fb.as_mut_slice();

    // The transformation matrices are based on standard CVD models (e.g. Machado et al. 2009).
    // The values are pre-calculated for severe forms of each CVD type.
    //
    // ⚡ Bolt: each arm passes a compile-time matrix to an always-inlined kernel,
    // so coefficients become immediates and zero coefficients vanish.
    match cvd_type {
        ColorBlindnessType::Protanopia => run(
            pixels,
            fixed([
                0.56667, 0.43333, 0.0, 0.55833, 0.44167, 0.0, 0.0, 0.24167, 0.75833,
            ]),
        ),
        ColorBlindnessType::Deuteranopia => run(
            pixels,
            fixed([0.625, 0.375, 0.0, 0.7, 0.3, 0.0, 0.0, 0.3, 0.7]),
        ),
        ColorBlindnessType::Tritanopia => run(
            pixels,
            fixed([0.95, 0.05, 0.0, 0.0, 0.43333, 0.56667, 0.0, 0.475, 0.525]),
        ),
        ColorBlindnessType::Achromatopsia => run(
            pixels,
            fixed([
                0.299, 0.587, 0.114, 0.299, 0.587, 0.114, 0.299, 0.587, 0.114,
            ]),
        ),
    }
}

/// Pre-convert to fixed point integers (x65536).
const fn fixed(m: [f32; 9]) -> [i32; 9] {
    let mut out = [0i32; 9];
    let mut i = 0;
    while i < 9 {
        out[i] = (m[i] * 65536.0) as i32;
        i += 1;
    }
    out
}

#[inline(always)]
fn run(pixels: &mut [u32], m: [i32; 9]) {
    #[cfg(feature = "parallel")]
    let pixel_iter = pixels.par_iter_mut();
    #[cfg(not(feature = "parallel"))]
    let pixel_iter = pixels.iter_mut();

    pixel_iter.for_each(|pixel| {
        let p = *pixel;
        let a = p & 0xFF00_0000;
        let r = ((p >> 16) & 0xFF) as i32;
        let g = ((p >> 8) & 0xFF) as i32;
        let b = (p & 0xFF) as i32;

        let new_r = ((r * m[0] + g * m[1] + b * m[2]) >> 16).clamp(0, 255) as u32;
        let new_g = ((r * m[3] + g * m[4] + b * m[5]) >> 16).clamp(0, 255) as u32;
        let new_b = ((r * m[6] + g * m[7] + b * m[8]) >> 16).clamp(0, 255) as u32;

        *pixel = a | (new_r << 16) | (new_g << 8) | new_b;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_apply_color_blindness_achromatopsia() {
        let mut fb = Framebuffer::new(2, 1).unwrap();
        // Red pixel
        fb.set_pixel(0, 0, 0xFFFF_0000);
        // Blue pixel
        fb.set_pixel(1, 0, 0xFF00_00FF);

        apply_color_blindness(&mut fb, ColorBlindnessType::Achromatopsia);

        let p0 = fb.get_pixel(0, 0).unwrap();
        let p1 = fb.get_pixel(1, 0).unwrap();

        // R = G = B for achromatopsia
        assert_eq!((p0 >> 16) & 0xFF, (p0 >> 8) & 0xFF);
        assert_eq!((p0 >> 8) & 0xFF, p0 & 0xFF);

        assert_eq!((p1 >> 16) & 0xFF, (p1 >> 8) & 0xFF);
        assert_eq!((p1 >> 8) & 0xFF, p1 & 0xFF);
    }

    #[test]
    fn test_apply_color_blindness_protanopia() {
        let mut fb = Framebuffer::new(1, 1).unwrap();
        // Red pixel
        fb.set_pixel(0, 0, 0xFFFF_0000);

        apply_color_blindness(&mut fb, ColorBlindnessType::Protanopia);

        let p = fb.get_pixel(0, 0).unwrap();
        let r = (p >> 16) & 0xFF;
        let g = (p >> 8) & 0xFF;

        // For Protanopia, red and green should be severely shifted.
        // A pure red should map to a brownish/dark yellow hue.
        assert_ne!(p, 0xFFFF_0000, "Protanopia should alter pure red.");
        assert!(r > 0 && g > 0, "Red should map to some mix of R and G.");
    }
}
