//! Deterministic profiling harness for `apply_crt`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` for deterministic counters.
//!
//! Workload: a 1280x720 framebuffer filled with a colourful pattern, passed through
//! the CRT barrel distortion once per frame with distortion strengths 0.1..=0.3.
//! The printed checksum must be identical before and after any optimisation.
//! `fill` mode runs only the fill + checksum, giving the harness overhead to subtract.
//!
//! Usage: `bolt_crt_profile [frames] [fill]`
use abrash::experimental::crt::apply_crt;
use abrash::framebuffer::Framebuffer;
use std::hint::black_box;

const WIDTH: i32 = 1280;
const HEIGHT: i32 = 720;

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
    let mut fb = Framebuffer::new(WIDTH as u32, HEIGHT as u32).unwrap();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill_pattern(&mut fb, frame as u32);
        if !fill_only {
            let distortion = 0.1 + 0.05 * (frame % 5) as f32;
            apply_crt(black_box(&mut fb), black_box(distortion));
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
