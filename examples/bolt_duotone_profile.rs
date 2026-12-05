//! Deterministic profiling harness for `apply_duotone`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` for deterministic counters.
//!
//! Workload: an 800x600 framebuffer with real colour variance (all 256 luminance
//! levels, varying alpha), filtered once per frame with a per-frame palette.
//! The printed checksum must be identical before and after any optimisation.
//! `fill` mode runs only the framebuffer fill + checksum, giving the harness
//! overhead to subtract.
//!
//! Usage: `bolt_duotone_profile [frames] [fill]`
use abrash::experimental::duotone::apply_duotone;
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
        .unwrap_or(5);
    let fill_only = std::env::args().nth(2).as_deref() == Some("fill");
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill_pattern(&mut fb, frame as u32);
        if !fill_only {
            let t = frame as u32 * 13;
            let c1 = 0xFF00_0000 | ((0x10 + t) % 256) << 16 | 0x20 << 8 | 0x40;
            let c2 = 0xFF00_0000 | 0xF0 << 16 | ((0xE0 + t) % 256) << 8 | 0x80;
            apply_duotone(black_box(&mut fb), black_box(c1), black_box(c2));
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
