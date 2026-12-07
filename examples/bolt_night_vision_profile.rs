//! Deterministic profiling harness for `apply_night_vision`: 800x600 framebuffer
//! (the size of the other effect demos) filled with a noisy gradient that
//! covers the whole luminance range, default config with every third frame
//! blended at 0.7 tint, refilled every frame. Not a criterion benchmark: run under
//! `valgrind --tool=callgrind`.
use abrash::framebuffer::Framebuffer;
use abrash_render::experimental::night_vision::{NightVisionConfig, apply_night_vision};
use std::hint::black_box;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn fill(fb: &mut Framebuffer, frame: u32) {
    let mut state = 0x1234_5678u32 ^ frame;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (state >> 24) & 0x3F;
            let base = (x * 192 / WIDTH + y * 63 / HEIGHT).min(255);
            let r = (base + noise).min(255);
            let g = (base + (noise >> 1)).min(255);
            let b = (255 - base + (noise >> 2)).min(255);
            fb.set_pixel(x as i32, y as i32, 0xFF00_0000 | (r << 16) | (g << 8) | b);
        }
    }
}

fn main() {
    let frames: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);

    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut checksum: u64 = 0;
    for frame in 0..frames {
        fill(&mut fb, frame);
        let config = NightVisionConfig {
            amplification: 1.5,
            green_tint: if frame % 3 == 2 { 0.7 } else { 1.0 },
            noise_intensity: 0.2,
            time: frame as f32 * 0.04,
        };
        apply_night_vision(&mut fb, &config);
        checksum = fb.as_slice().iter().fold(checksum, |acc, &p| {
            acc.wrapping_mul(31).wrapping_add(u64::from(p))
        });
    }
    black_box(checksum);
    println!("checksum {checksum}");
}
