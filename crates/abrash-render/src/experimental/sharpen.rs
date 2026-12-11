//! Sharpen Post-Processing Filter
//!
//! A filter that enhances the edges of an image using a convolution kernel.

use crate::framebuffer::Framebuffer;

const RB: u32 = 0x00FF_00FF;
const G: u32 = 0x0000_FF00;

/// Applies a sharpen effect to the framebuffer.
///
/// Uses a 3x3 convolution kernel to enhance edges.
/// The 1-pixel border of the image is left unmodified to avoid boundary issues.
///
/// # Arguments
///
/// * `fb` - The framebuffer to modify in-place.
/// * `amount` - The intensity of the sharpen effect (0.0 to 1.0).
/// Replaced `.chunks_mut(width)` with `.chunks_exact_mut(width)` to eliminate
/// Replaced `.chunks_mut(width)` with `.chunks_exact_mut(width)` to eliminate
pub fn apply_sharpen(fb: &mut Framebuffer, amount: f32) {
    if amount <= 0.0 {
        return;
    }

    let width = fb.width() as usize;
    let height = fb.height() as usize;

    if width < 3 || height < 3 {
        return;
    }

    let amount = amount.clamp(0.0, 1.0);

    // Original weight is scaled by amount
    // Center pixel gets (1 + 4 * amount), surrounding gets (-amount)
    let center_weight_fixed = ((1.0 + 4.0 * amount) * 256.0) as i32;
    let side_weight_fixed = (-amount * 256.0) as i32;

    thread_local! {
        static SOURCE_PIXELS: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    SOURCE_PIXELS.with(|buf| {
        let mut src_pixels = buf.borrow_mut();
        src_pixels.clear();
        src_pixels.extend_from_slice(fb.as_slice());

        let src = src_pixels.as_slice(); // use the thread_local buffer
        let dst = fb.as_mut_slice();

        let process_row = |(y_idx, row): (usize, &mut [u32])| {
            let y = y_idx + 1; // actual y in the full image
            let prev = &src[(y - 1) * width..y * width];
            let curr = &src[y * width..(y + 1) * width];
            let next = &src[(y + 1) * width..(y + 2) * width];

            // Equal-length shifted views let the optimizer drop the per-pixel bounds
            // checks and vectorize the loop.
            let n = width - 2;
            let out_row = &mut row[1..=n];
            let top = &prev[1..=n];
            let bottom = &next[1..=n];
            let left = &curr[..n];
            let mid = &curr[1..=n];
            let right = &curr[2..n + 2];

            for i in 0..n {
                let top_c = top[i];
                let bottom_c = bottom[i];
                let left_c = left[i];
                let center_c = mid[i];
                let right_c = right[i];

                // Sum the four neighbours per channel with SWAR: R and B share one
                // register (16-bit lanes, max 4*255 fits), G gets its own. The integer
                // sums are identical to adding each neighbour separately.
                let side_rb = (top_c & RB) + (bottom_c & RB) + (left_c & RB) + (right_c & RB);
                let side_g = (top_c & G) + (bottom_c & G) + (left_c & G) + (right_c & G);

                let r_sum = (((center_c >> 16) & 0xFF) as i32) * center_weight_fixed
                    + ((side_rb >> 16) as i32) * side_weight_fixed;
                let g_sum = (((center_c >> 8) & 0xFF) as i32) * center_weight_fixed
                    + ((side_g >> 8) as i32) * side_weight_fixed;
                let b_sum = ((center_c & 0xFF) as i32) * center_weight_fixed
                    + ((side_rb & 0xFFFF) as i32) * side_weight_fixed;

                let r = (r_sum >> 8).clamp(0, 255) as u32;
                let g = (g_sum >> 8).clamp(0, 255) as u32;
                let b = (b_sum >> 8).clamp(0, 255) as u32;

                // preserve alpha
                let a = center_c & 0xFF00_0000;

                out_row[i] = a | (r << 16) | (g << 8) | b;
            }
        };

        #[cfg(feature = "parallel")]
        {
            use rayon::prelude::*;

            // We process from y=1 to y=height-2. We can split `dst` into chunks of rows,
            // but it's simpler to just iterate over rows using par_chunks_mut, keeping
            // the y offset in mind.
            // The first row of `dst` is at y=0, which we don't modify.
            // We'll skip the first row, then process `height - 2` rows.

            // We slice dst from the second row up to the second-to-last row.
            let dst_body = &mut dst[width..width * (height - 1)];

            dst_body
                .par_chunks_exact_mut(width)
                .enumerate()
                .for_each(process_row);
        }

        #[cfg(not(feature = "parallel"))]
        {
            let dst_body = &mut dst[width..width * (height - 1)];
            dst_body
                .chunks_exact_mut(width)
                .enumerate()
                .for_each(process_row);
        }
    });
}
