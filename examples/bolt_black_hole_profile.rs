use abrash::experimental::black_hole::apply_black_hole;
use abrash::framebuffer::Framebuffer;
use std::hint::black_box;
fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let fill_only = std::env::args().nth(2).as_deref() == Some("fill");
    let mut fb = Framebuffer::new(800, 600).unwrap();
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
            // Orbiting hole, as in black_hole_demo.
            let t = f as f32 * 0.3;
            apply_black_hole(
                black_box(&mut fb),
                400.0 + 80.0 * t.cos(),
                300.0 + 60.0 * t.sin(),
                60.0,
            );
        }
        cs = cs
            .wrapping_mul(31)
            .wrapping_add(fb.as_slice().iter().map(|&p| u64::from(p)).sum::<u64>());
    }
    println!("frames={frames} checksum={cs}");
}
