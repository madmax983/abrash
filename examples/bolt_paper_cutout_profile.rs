//! Deterministic profiling harness for `apply_paper_cutout`: the
//! `paper_cutout_demo` scene (800x600, five layered triangles, 5 layers,
//! shadow offset (10, 15), opacity 0.6), repeated for N frames (default 10).
//!
//! Not a criterion benchmark: wall-clock is unreliable on this machine. Run
//! under `valgrind --tool=callgrind`.
use abrash::experimental::paper_cutout::{PaperCutoutConfig, apply_paper_cutout};
use abrash::framebuffer::Framebuffer;
use abrash::math::{Mat4, Vec3};
use abrash::rasterizer::fill_triangle_3d;
use abrash::zbuffer::ZBuffer;
use std::hint::black_box;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn scene() -> (Framebuffer, ZBuffer) {
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let mut zb = ZBuffer::new(WIDTH, HEIGHT).unwrap();
    fb.clear(0xFFF0_F0F0);
    zb.clear();
    let view = Mat4::look_at(
        Vec3::new(0.0, 0.0, -10.0),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
    );
    let proj = Mat4::perspective(1.0, WIDTH as f32 / HEIGHT as f32, 0.1, 100.0);
    let view_proj = view * proj;
    let mut tri = |z: f32, color: u32, size: f32, x: f32, y: f32| {
        let v0 = view_proj.transform_point(Vec3::new(x, size + y, z));
        let v1 = view_proj.transform_point(Vec3::new(-size + x, -size + y, z));
        let v2 = view_proj.transform_point(Vec3::new(size + x, -size + y, z));
        fill_triangle_3d(&mut fb, &mut zb, v0, v2, v1, color);
    };
    tri(8.0, 0xFF44_88FF, 5.0, -2.0, 2.0);
    tri(7.5, 0xFF55_99FF, 4.0, 3.0, 1.0);
    tri(5.0, 0xFF22_AA22, 3.0, -3.0, -1.0);
    tri(4.5, 0xFF33_BB33, 2.5, 1.0, -2.0);
    tri(2.0, 0xFFDD_4444, 1.5, 0.0, -3.0);
    let covered = zb.as_slice().iter().filter(|z| z.is_finite()).count();
    assert!(covered > 10_000, "scene must have geometry, got {covered}");
    (fb, zb)
}

fn main() {
    let frames: usize = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);
    let (original, zb) = scene();
    let mut fb = Framebuffer::new(WIDTH, HEIGHT).unwrap();
    let config = PaperCutoutConfig {
        layers: 5,
        shadow_offset_x: 10,
        shadow_offset_y: 15,
        shadow_opacity: 0.6,
        outline_color: 0,
    };
    let mut checksum: u64 = 0;
    for _ in 0..frames {
        fb.as_mut_slice().copy_from_slice(original.as_slice());
        apply_paper_cutout(&mut fb, &zb, &config);
        checksum = fb.as_slice().iter().fold(checksum, |acc, &p| {
            acc.wrapping_mul(31).wrapping_add(u64::from(p))
        });
    }
    black_box(checksum);
    println!("checksum {checksum}");
}
