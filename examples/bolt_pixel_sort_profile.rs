//! Deterministic profiling harness for `apply_pixel_sort`: 800x600 photo-like
//! frame (smooth gradients + hash noise + bright/dark bands), default config
//! in both horizontal and vertical modes (threshold 0.5, ascending).
//!
//! Not a criterion benchmark: wall-clock is unreliable here. Run under
//! `valgrind --tool=callgrind target/release/examples/bolt_pixel_sort_profile 2`.
use abrash::framebuffer::Framebuffer;
use abrash_render::experimental::pixel_sort::{PixelSortConfig, apply_pixel_sort};
use std::hint::black_box;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(2);

    let mut original = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut seed: u32 = 0x1234_5678;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (seed >> 24) & 0x3F;
            let band = if (x / 80 + y / 60) % 3 == 0 { 90 } else { 0 };
            let r = ((x * 255 / WIDTH) + n + band).min(255);
            let g = ((y * 255 / HEIGHT) + n).min(255);
            let b = (((x + y) * 255 / (WIDTH + HEIGHT)) + n / 2 + band / 2).min(255);
            original.set_pixel(x as i32, y as i32, 0xFF00_0000 | (r << 16) | (g << 8) | b);
        }
    }
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for _ in 0..frames {
        for vertical in [false, true] {
            fb.as_mut_slice().copy_from_slice(original.as_slice());
            apply_pixel_sort(
                &mut fb,
                &PixelSortConfig {
                    threshold: 0.5,
                    vertical,
                    reverse: false,
                },
            );
            checksum = fb.as_slice().iter().fold(checksum, |a, &p| {
                a.wrapping_mul(31).wrapping_add(u64::from(p))
            });
        }
    }
    black_box(checksum);
    println!("checksum {checksum}");
}
