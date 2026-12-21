//! Deterministic profiling harness for `apply_anaglyph`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` for deterministic counters.
//!
//! Workload: an 800x600 frame with colour variance and a depth buffer mimicking a
//! rendered scene: infinite background, a sloped floor, and a few nearer objects whose
//! depths straddle the focal plane. Default `AnaglyphConfig` (offset 10). The printed
//! checksum must be identical before and after any optimisation. `fill` mode runs only
//! the fill + checksum, giving the harness overhead to subtract.
//!
//! Usage: `bolt_anaglyph_profile [frames] [fill]`
use abrash::framebuffer::Framebuffer;
use abrash::zbuffer::ZBuffer;
use abrash_render::experimental::anaglyph::{AnaglyphConfig, apply_anaglyph};
use std::hint::black_box;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn fill_scene(fb: &mut Framebuffer, zb: &mut ZBuffer, phase: u32) {
    zb.clear();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let r = (x * 3 + phase * 7) % 256;
            let g = (y * 5 + x / 2) % 256;
            let b = ((x ^ y).wrapping_add(phase) * 11) % 256;
            unsafe {
                fb.set_pixel_unchecked(
                    x as usize,
                    y as usize,
                    0xFF00_0000 | (r << 16) | (g << 8) | b,
                );
            }
            // Floor in the lower third, sloped from far to near.
            if y > HEIGHT * 2 / 3 {
                let d = 6.0 - 5.0 * (y - HEIGHT * 2 / 3) as f32 / (HEIGHT / 3) as f32;
                zb.test_and_set(x as i32, y as i32, d);
            }
            // Two discs at different depths.
            for (cx, cy, rad, d) in [(250i32, 250i32, 120i32, 1.2f32), (560, 300, 150, 2.6)] {
                let dx = x as i32 - cx - phase as i32 * 3;
                let dy = y as i32 - cy;
                if dx * dx + dy * dy < rad * rad {
                    zb.test_and_set(x as i32, y as i32, d + (dx as f32) * 0.002);
                }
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
    let mut zb = ZBuffer::new(WIDTH, HEIGHT).unwrap();
    let config = AnaglyphConfig::default();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill_scene(&mut fb, &mut zb, frame as u32);
        if !fill_only {
            apply_anaglyph(black_box(&mut fb), black_box(&zb), black_box(config));
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
