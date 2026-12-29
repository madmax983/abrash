//! Deterministic profiling harness for `apply_depth_fog` on the 800x600 frame
//! used by `examples/depth_fog_demo.rs` (fog 5..35, background fog colour).
//! Depth: a receding floor gradient with a third of the frame left at
//! infinity (sky), as in the demo scene. Run under `valgrind --tool=callgrind`;
//! wall-clock is not used.
use abrash_core::framebuffer::Framebuffer;
use abrash_core::zbuffer::ZBuffer;
use abrash_render::experimental::depth_fog::{DepthFogConfig, apply_depth_fog};
use std::hint::black_box;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let mut original = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut zb = ZBuffer::new(WIDTH, HEIGHT).unwrap();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let c = 0xFF00_0000
                | ((x * 255 / WIDTH) << 16)
                | ((y * 255 / HEIGHT) << 8)
                | ((x ^ y) & 0xFF);
            original.set_pixel(x as i32, y as i32, c);
            if y >= HEIGHT / 3 {
                let d = 1.0 + (y - HEIGHT / 3) as f32 * 0.07 + (x % 64) as f32 * 0.05;
                zb.test_and_set(x as i32, y as i32, 40.0 - d.min(39.0));
            }
        }
    }
    let config = DepthFogConfig {
        fog_color: 0xFF_1A_1A_2E,
        fog_start: 5.0,
        fog_end: 35.0,
    };
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for _ in 0..frames {
        fb.as_mut_slice().copy_from_slice(original.as_slice());
        apply_depth_fog(&mut fb, &zb, &config);
        checksum = fb.as_slice().iter().fold(checksum, |a, &p| {
            a.wrapping_mul(31).wrapping_add(u64::from(p))
        });
    }
    black_box(checksum);
    println!("checksum {checksum}");
}
