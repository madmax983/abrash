//! Deterministic profiling harness for `apply_crt`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` for deterministic counters.
//!
//! Workload: an 800x600 framebuffer with real colour variance, barrel-distorted
//! once per frame with a per-frame distortion strength.
//! The printed checksum must be identical before and after any optimisation.
//! `fill` mode runs only the framebuffer fill + checksum, giving the harness
//! overhead to subtract.
//!
//! Usage: `bolt_crt_profile [frames] [fill]`
use abrash::experimental::crt::apply_crt;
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
            fb.set_pixel(x as i32, y as i32, (a << 24) | (r << 16) | (g << 8) | b);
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
            let k = 0.1 + 0.05 * (frame % 5) as f32;
            apply_crt(black_box(&mut fb), black_box(k));
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
