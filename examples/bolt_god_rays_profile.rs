//! Deterministic profiling harness for `apply_god_rays`: 800x600 scene with a
//! bright sun disc, dark occluder bars and a gradient sky, default-ish
//! parameters (density 1.0, weight 0.05, decay 0.98, exposure 1.2, 64 samples (the god_rays_demo values)).
//!
//! Not a criterion benchmark: wall-clock is unreliable here. Run under
//! `valgrind --tool=callgrind target/release/examples/bolt_god_rays_profile 3`.
use abrash::framebuffer::Framebuffer;
use abrash_render::experimental::crepuscular::{GodRaysConfig, apply_god_rays};
use std::hint::black_box;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(3);

    let (sx, sy) = (400.0f32, 150.0f32);
    let mut original = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let g = (y * 120 / HEIGHT) as u32;
            let mut c = 0xFF00_0000 | (g << 8) | (40 + g);
            let (dx, dy) = (x as f32 - sx, y as f32 - sy);
            if dx * dx + dy * dy < 40.0 * 40.0 {
                c = 0xFFFF_FFE0;
            }
            if y > 250 && (x / 60) % 2 == 0 {
                c = 0xFF05_0505;
            }
            original.set_pixel(x as i32, y as i32, c);
        }
    }
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for _ in 0..frames {
        fb.as_mut_slice().copy_from_slice(original.as_slice());
        apply_god_rays(
            &mut fb,
            &GodRaysConfig {
                light_x: sx,
                light_y: sy,
                density: 1.0,
                weight: 0.05,
                decay: 0.98,
                exposure: 1.2,
                num_samples: 64,
            },
        );
        checksum = fb.as_slice().iter().fold(checksum, |a, &p| {
            a.wrapping_mul(31).wrapping_add(u64::from(p))
        });
    }
    black_box(checksum);
    println!("checksum {checksum}");
}
