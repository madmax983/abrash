//! Deterministic profiling harness for `apply_cel_shade`.
//!
//! Not a criterion benchmark: wall-clock is unreliable on shared vCPUs. Run under
//! `valgrind --tool=callgrind` for deterministic counters.
//!
//! Workload: an 800x600 framebuffer with real colour variance and a depth buffer
//! holding a sloped floor plus three raised discs and a far-plane (infinite) sky,
//! cel-shaded once per frame with 3..=8 levels.
//! The printed checksum must be identical before and after any optimisation.
//! `fill` mode runs only the fill + checksum, giving the harness overhead to subtract.
//!
//! Usage: `bolt_cel_shade_profile [frames] [fill]`
use abrash::experimental::cel_shade::{CelShadeConfig, apply_cel_shade};
use abrash::framebuffer::Framebuffer;
use abrash::zbuffer::ZBuffer;
use std::hint::black_box;

const WIDTH: i32 = 800;
const HEIGHT: i32 = 600;

fn fill_pattern(fb: &mut Framebuffer, zb: &mut ZBuffer, phase: u32) {
    zb.clear();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let r = (x as u32 * 3 + phase * 7) % 256;
            let g = (y as u32 * 5 + x as u32 / 2) % 256;
            let b = ((x ^ y) as u32).wrapping_add(phase) % 256;
            let a = 0x80 + ((x + y) as u32 % 128);
            fb.set_pixel(x, y, (a << 24) | (r << 16) | (g << 8) | b);
            if y > HEIGHT / 3 {
                // Sloped floor; the top third stays at infinity (sky).
                let z = -0.8 + 1.6 * (y as f32 / HEIGHT as f32);
                zb.test_and_set(x, y, z);
            }
        }
    }
    for (cx, cy, rad, z) in [
        (200i32, 350i32, 90i32, -0.6f32),
        (520, 400, 70, -0.3),
        (650, 250, 60, -0.5),
    ] {
        for y in (cy - rad)..(cy + rad) {
            for x in (cx - rad)..(cx + rad) {
                let (dx, dy) = (x - cx, y - cy);
                if dx * dx + dy * dy < rad * rad && x >= 0 && y >= 0 && x < WIDTH && y < HEIGHT {
                    zb.test_and_set(x, y, z);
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
    let mut fb = Framebuffer::new(WIDTH as u32, HEIGHT as u32).unwrap();
    let mut zb = ZBuffer::new(WIDTH as u32, HEIGHT as u32).unwrap();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill_pattern(&mut fb, &mut zb, frame as u32);
        if !fill_only {
            let config = CelShadeConfig {
                levels: 3 + (frame % 6) as u32,
                edge_threshold: 0.2,
                edge_color: 0xFF00_0000,
            };
            apply_cel_shade(black_box(&mut fb), black_box(&zb), black_box(&config));
        }
        checksum = checksum
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={checksum}");
}
