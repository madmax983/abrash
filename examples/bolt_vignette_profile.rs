//! Deterministic profiling harness for `apply_vignette` (scalar path) on the
//! 800x600 frame used by `examples/vignette_demo.rs`, N frames (default 60).
//! Run under `valgrind --tool=callgrind`; wall-clock is not used.
use abrash::framebuffer::Framebuffer;
use abrash_render::post_process::filters::{VignetteConfig, apply_vignette};
use std::hint::black_box;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let mut original = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let c = 0xFF00_0000
                | ((x * 255 / WIDTH) << 16)
                | ((y * 255 / HEIGHT) << 8)
                | ((x ^ y) & 0xFF);
            original.set_pixel(x as i32, y as i32, c);
        }
    }
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for f in 0..frames {
        fb.as_mut_slice().copy_from_slice(original.as_slice());
        let config = VignetteConfig {
            intensity: 0.5 + (f % 8) as f32 * 0.07,
            roundness: 0.5,
        };
        apply_vignette(&mut fb, &config);
        checksum = fb.as_slice().iter().fold(checksum, |a, &p| {
            a.wrapping_mul(31).wrapping_add(u64::from(p))
        });
    }
    black_box(checksum);
    println!("checksum {checksum}");
}
