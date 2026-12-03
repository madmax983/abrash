//! Deterministic profiling harness for `examples/black_hole_demo.rs`'s
//! per-frame work: restore the demo's grid + starfield + bright star
//! background, then `apply_black_hole` at the demo's animated position with
//! mass 40, for N frames (default 60).
//!
//! Not a criterion benchmark: wall-clock is unreliable on this machine. Run
//! under `valgrind --tool=callgrind`. The windowing/present step is skipped.
use abrash::framebuffer::Framebuffer;
use abrash_render::experimental::black_hole::apply_black_hole;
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
            let is_grid = (x % 40 == 0) || (y % 40 == 0);
            let hash = x
                .wrapping_mul(374_761_393)
                .wrapping_add(y.wrapping_mul(668_265_263));
            let is_star = hash % 1000 < 5;
            let color = if is_grid {
                0xFF_22_22_44
            } else if is_star {
                0xFF_FF_FF_FF
            } else {
                0xFF_0A_0A_1A
            };
            original.set_pixel(x as i32, y as i32, color);
        }
    }
    let (cx, cy) = (WIDTH as f32 * 0.5, HEIGHT as f32 * 0.5);
    for y in 0..HEIGHT {
        let dy = y as f32 - cy;
        for x in 0..WIDTH {
            let dx = x as f32 - cx;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 80.0 {
                let i = 1.0 - dist / 80.0;
                let color = 0xFF00_0000
                    | (((255.0 * i) as u32) << 16)
                    | (((200.0 * i) as u32) << 8)
                    | (100.0 * i) as u32;
                original.set_pixel(x as i32, y as i32, color);
            }
        }
    }

    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for f in 0..frames {
        let time = f as f32 / 60.0;
        fb.as_mut_slice().copy_from_slice(original.as_slice());
        let bh_x = (WIDTH as f32 / 2.0) + (time * 1.5).sin() * 250.0;
        let bh_y = (HEIGHT as f32 / 2.0) + (time * 1.5 * 0.7).cos() * 150.0;
        apply_black_hole(&mut fb, bh_x, bh_y, 40.0);
        checksum = fb.as_slice().iter().fold(checksum, |acc, &p| {
            acc.wrapping_mul(31).wrapping_add(u64::from(p))
        });
    }
    black_box(checksum);
    println!("checksum {checksum}");
}
