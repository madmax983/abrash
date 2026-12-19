use abrash::experimental::color_blindness::{ColorBlindnessType, apply_color_blindness};
use abrash::framebuffer::Framebuffer;
use std::hint::black_box;
fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let fill_only = std::env::args().nth(2).as_deref() == Some("fill");
    let mut fb = Framebuffer::new(800, 600).unwrap();
    let kinds = [
        ColorBlindnessType::Protanopia,
        ColorBlindnessType::Deuteranopia,
        ColorBlindnessType::Tritanopia,
        ColorBlindnessType::Achromatopsia,
    ];
    let mut cs: u64 = 0;
    for f in 0..frames {
        for y in 0..600u32 {
            for x in 0..800u32 {
                let p = 0xFF00_0000
                    | (((x * 3 + f as u32 * 7) % 256) << 16)
                    | (((y * 5 + x / 2) % 256) << 8)
                    | ((x ^ y) % 256);
                fb.set_pixel(x as i32, y as i32, p);
            }
        }
        if !fill_only {
            apply_color_blindness(black_box(&mut fb), kinds[f % 4]);
        }
        cs = cs
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={cs}");
}
