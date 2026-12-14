//! Deterministic profiling harness for `apply_pop_art`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` for deterministic counters.
//!
//! Workload: an 800x600 source framebuffer with real colour variance, pop-art'd into a
//! destination framebuffer once per frame with a threshold that varies per frame.
//! The printed checksum must be identical before and after any optimisation.
//! `fill` mode runs only the fill + checksum, giving the harness overhead to subtract.
//!
//! Usage: `bolt_pop_art_profile [frames] [fill]`
use abrash::experimental::pop_art::{PopArtConfig, apply_pop_art};
use abrash::framebuffer::Framebuffer;
use std::hint::black_box;

const WIDTH: i32 = 800;
const HEIGHT: i32 = 600;

fn fill_pattern(fb: &mut Framebuffer, phase: u32) {
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let r = (x as u32 * 3 + phase * 7) % 256;
            let g = (y as u32 * 5 + x as u32 / 2) % 256;
            let b = ((x ^ y) as u32).wrapping_add(phase) % 256;
            fb.set_pixel(x, y, 0xFF00_0000 | (r << 16) | (g << 8) | b);
        }
    }
}

fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let fill_only = std::env::args().nth(2).as_deref() == Some("fill");
    let mut src = Framebuffer::new(WIDTH as u32, HEIGHT as u32).unwrap();
    let mut dest = Framebuffer::new(WIDTH as u32, HEIGHT as u32).unwrap();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill_pattern(&mut src, frame as u32);
        if !fill_only {
            let config = PopArtConfig {
                threshold: 0.3 + 0.1 * (frame % 5) as f32,
                ..PopArtConfig::default()
            };
            apply_pop_art(black_box(&mut dest), black_box(&src), black_box(&config));
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(dest.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
