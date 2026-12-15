//! Deterministic profiling harness for `apply_dither`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` for deterministic counters.
//!
//! Workload: an 800x600 framebuffer with real colour variance, dithered once per frame,
//! cycling through all four modes (Bayer 2x2/4x4/8x8 and Floyd-Steinberg) and
//! colour depths 1..=4.
//! The printed checksum must be identical before and after any optimisation.
//! `fill` mode runs only the fill + checksum, giving the harness overhead to subtract.
//! Optional third argument selects one mode (0..=3) instead of cycling.
//!
//! Usage: `bolt_dither_profile [frames] [fill] [mode]`
use abrash::experimental::dither::{DitherConfig, DitherMode, apply_dither};
use abrash::framebuffer::Framebuffer;
use std::hint::black_box;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn fill_pattern(fb: &mut Framebuffer, phase: u32) {
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let r = (x * 3 + phase * 7) % 256;
            let g = (y * 5 + x / 2) % 256;
            let b = (x ^ y).wrapping_add(phase) % 256;
            let a = 0x80 + ((x + y) % 128);
            unsafe {
                fb.set_pixel_unchecked(
                    x as usize,
                    y as usize,
                    (a << 24) | (r << 16) | (g << 8) | b,
                );
            }
        }
    }
}

fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);
    let fill_only = std::env::args().nth(2).as_deref() == Some("fill");
    let only_mode: Option<usize> = std::env::args().nth(3).and_then(|s| s.parse().ok());
    let modes = [
        DitherMode::Ordered2x2,
        DitherMode::Ordered4x4,
        DitherMode::Ordered8x8,
        DitherMode::FloydSteinberg,
    ];
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill_pattern(&mut fb, frame as u32);
        if !fill_only {
            let config = DitherConfig {
                mode: modes[only_mode.unwrap_or(frame % 4)],
                color_depth: 1 + ((frame / 4) % 4) as u8,
            };
            apply_dither(black_box(&mut fb), black_box(config));
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
