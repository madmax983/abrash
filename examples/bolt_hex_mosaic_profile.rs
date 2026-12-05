//! Deterministic profiling harness for `apply_hex_mosaic`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` / `--tool=dhat` for deterministic counters.
//!
//! Workload mirrors `examples/mosaic_demo.rs`: an 800x600 framebuffer with real
//! colour variance, filtered with the demo's animated cell size (10..20) and
//! 2px black border, one call per frame. The printed checksum must be identical
//! before and after any optimisation (behaviour preserved bit-for-bit).
//!
//! Usage: `bolt_hex_mosaic_profile [frames]`
use abrash::experimental::mosaic::apply_hex_mosaic;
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
            unsafe {
                fb.set_pixel_unchecked(
                    x as usize,
                    y as usize,
                    0xFF00_0000 | (r << 16) | (g << 8) | b,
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
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill_pattern(&mut fb, frame as u32);
        let cell_size = 15.0 + (frame as f32 * 0.7).sin() * 5.0;
        apply_hex_mosaic(black_box(&mut fb), black_box(cell_size), 2.0, 0xFF00_0000);
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
