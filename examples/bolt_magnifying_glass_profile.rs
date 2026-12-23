//! Deterministic profiling harness for `apply_magnifying_glass`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` for deterministic counters.
//!
//! Workload: an 800x600 framebuffer with real colour variance and a lens
//! (radius 150, 2x zoom, 4px rim) that moves each frame, including positions
//! that overlap the framebuffer edges. The printed checksum must be identical
//! before and after any optimisation. `fill` mode runs only the framebuffer
//! fill + checksum, giving the harness overhead to subtract.
//!
//! Usage: `bolt_magnifying_glass_profile [frames] [fill]`
use abrash::experimental::magnifying_glass::{MagnifyingGlassConfig, apply_magnifying_glass};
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
        .unwrap_or(10);
    let fill_only = std::env::args().nth(2).as_deref() == Some("fill");
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill_pattern(&mut fb, frame as u32);
        if !fill_only {
            let f = frame as i32;
            let config = MagnifyingGlassConfig {
                // Sweeps from fully on-screen to overlapping the edges.
                center_x: 100 + (f * 97) % 620,
                center_y: 60 + (f * 61) % 480,
                radius: 150,
                magnification: 2.0,
                border_thickness: 4,
                border_color: 0xFF22_2222,
            };
            apply_magnifying_glass(black_box(&mut fb), black_box(&config));
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
