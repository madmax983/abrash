//! Hexagonal Mosaic Post-Processing Filter
//!
//! A post-processing effect that converts the framebuffer into a hexagonal
//! mosaic (honeycomb) pattern.

use crate::framebuffer::Framebuffer;

/// Applies a hexagonal mosaic effect to the framebuffer.
///
/// Converts the image into a honeycomb grid. Each pixel takes the color of the
/// center of the nearest hexagon. An optional border can be drawn between hexagons.
///
/// # Panics
///
/// Panics if the internal framebuffer allocation fails due to memory exhaustion or extreme dimensions.
///
/// # Arguments
///
/// * `fb` - The framebuffer to modify in-place.
/// * `cell_size` - The radius of the hexagons.
/// * `border_size` - The thickness of the border between hexagons.
/// * `border_color` - The ARGB color of the border.
pub fn apply_hex_mosaic(fb: &mut Framebuffer, cell_size: f32, border_size: f32, border_color: u32) {
    if cell_size <= 1.0 {
        return;
    }

    let width = fb.width() as usize;
    let height = fb.height() as usize;
    if width == 0 || height == 0 {
        return;
    }

    // Clone the framebuffer manually, since `Framebuffer` might not impl Clone directly
    let mut src_fb = Framebuffer::new(width as u32, height as u32).unwrap();
    src_fb.as_mut_slice().copy_from_slice(fb.as_slice());
    let src_pixels = src_fb.as_slice();
    let pixels = fb.as_mut_slice();

    let r = cell_size;
    let sqrt3 = 1.732_050_8f32;
    let grid_w = 3.0 * r;
    let grid_h = sqrt3 * r;

    let inradius = r * sqrt3 * 0.5;
    let edge_limit = inradius - border_size;
    let hex_slope = sqrt3 * 0.5;

    // ⚡ Bolt: Everything that depends only on `x` (or only on `y`) for each of the
    // two interleaved hex grids is computed once per frame instead of once per
    // pixel: the divisions, the cell-centre lookup, the squared offsets and the
    // scaled |dx|. The per-pixel work becomes two adds, a compare and a select.
    // Each expression is the same float operation sequence as before, so the
    // output is bit-identical.
    let cols: Vec<[Axis; 2]> = (0..width)
        .map(|x| {
            let px = x as f32;
            let g1 = (px / grid_w + 0.5) as i32 as f32;
            let c1 = g1 * grid_w;
            let g2 = ((px - 1.5 * r) / grid_w + 0.5) as i32 as f32;
            let c2 = g2 * grid_w + 1.5 * r;
            [
                Axis::new(px - c1, c1, width, hex_slope),
                Axis::new(px - c2, c2, width, hex_slope),
            ]
        })
        .collect();
    let rows: Vec<[Axis; 2]> = (0..height)
        .map(|y| {
            let py = y as f32;
            let g1 = (py / grid_h + 0.5) as i32 as f32;
            let c1 = g1 * grid_h;
            let g2 = ((py - 0.5 * grid_h) / grid_h + 0.5) as i32 as f32;
            let c2 = g2 * grid_h + 0.5 * grid_h;
            [
                Axis::new(py - c1, c1, height, 0.5),
                Axis::new(py - c2, c2, height, 0.5),
            ]
        })
        .collect();

    let render_row = |y: usize, row: &mut [u32]| {
        let [ry1, ry2] = &rows[y];
        for (out, [cx1, cx2]) in row.iter_mut().zip(&cols) {
            let dist1_sq = cx1.sq + ry1.sq;
            let dist2_sq = cx2.sq + ry2.sq;
            let (cx, ry) = if dist1_sq < dist2_sq {
                (cx1, ry1)
            } else {
                (cx2, ry2)
            };
            // Distance to nearest hexagon edge
            let hex_dist = ry.abs.max(cx.scaled_abs + ry.scaled_abs);
            *out = if hex_dist > edge_limit {
                border_color
            } else {
                src_pixels[ry.idx * width + cx.idx]
            };
        }
    };

    #[cfg(feature = "parallel")]
    {
        use rayon::prelude::*;
        pixels
            .par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, row)| render_row(y, row));
    }

    #[cfg(not(feature = "parallel"))]
    {
        for (y, row) in pixels.chunks_mut(width).enumerate() {
            render_row(y, row);
        }
    }
}

/// Per-axis terms for one hex grid: squared offset to the nearest cell centre,
/// |offset| (raw and scaled) and the clamped centre pixel index.
struct Axis {
    sq: f32,
    abs: f32,
    scaled_abs: f32,
    idx: usize,
}

impl Axis {
    fn new(d: f32, center: f32, len: usize, scale: f32) -> Self {
        let idx = ((center + 0.5) as i32 as usize).clamp(0, len - 1);
        let abs = d.abs();
        Self {
            sq: d * d,
            abs,
            scaled_abs: abs * scale,
            idx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framebuffer::Framebuffer;

    #[test]
    fn test_apply_hex_mosaic() {
        let mut fb = Framebuffer::new(100, 100).unwrap();
        fb.clear(0xFFFF_FFFF);

        apply_hex_mosaic(&mut fb, 10.0, 1.0, 0xFF00_0000);

        // Ensure the border is drawn (some black pixels should exist)
        let has_black = fb.as_slice().iter().any(|&p| p == 0xFF00_0000);
        assert!(has_black);
    }
}
