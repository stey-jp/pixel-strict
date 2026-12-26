use crate::{Grid, MAX_CELLS, grid::gcd};
use image::RgbaImage;
use serde::Serialize;
use std::collections::VecDeque;

/// Only remove a dominant, nearly uniform matte connected to the outer edge.
pub fn remove(image: &mut RgbaImage) -> usize {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let pixels = image.as_mut().as_chunks_mut::<4>().0;
    if w < 2 || h < 2 {
        return 0;
    }
    let border = (0..w)
        .chain(w * (h - 1)..w * h)
        .chain((1..h - 1).flat_map(|y| [y * w, y * w + w - 1]));
    let similar =
        |p: [u8; 4], matte: [u8; 4]| p[3] != 0 && (0..3).all(|c| p[c].abs_diff(matte[c]) <= 24);
    // Vote in constant space, then verify the candidate against the entire
    // perimeter (including transparent pixels). Never erase a solid image.
    let mut matte = [0; 4];
    let mut votes = 0;
    for i in border.clone() {
        let p = pixels[i];
        if p[3] == 0 {
            continue;
        }
        if votes == 0 {
            matte = p;
            votes = 1;
        } else if similar(p, matte) {
            votes += 1;
        } else {
            votes -= 1;
        }
    }
    let mut queue: VecDeque<_> = border.filter(|&i| similar(pixels[i], matte)).collect();
    if queue.len() <= w + h - 2 || !pixels.iter().any(|&p| p[3] != 0 && !similar(p, matte)) {
        return 0;
    }
    for &i in &queue {
        pixels[i] = [0; 4];
    }
    let mut removed = 0;
    while let Some(i) = queue.pop_front() {
        removed += 1;
        // Every matching border pixel was queued above. Compare with the
        // fixed matte, never the last neighbour, to prevent gradient creep.
        let mut visit = |j: usize| {
            if similar(pixels[j], matte) {
                pixels[j] = [0; 4];
                queue.push_back(j);
            }
        };
        if i >= w {
            visit(i - w);
        }
        if i + w < w * h {
            visit(i + w);
        }
        if i % w != 0 {
            visit(i - 1);
        }
        if i % w != w - 1 {
            visit(i + 1);
        }
    }
    removed
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Crop {
    pub fn bounds(grid: Grid, labels: &[u8], colors: &[[u8; 4]]) -> Option<Self> {
        Self::visible_bounds(grid.width, labels, |&k| colors[k as usize][3] != 0)
    }

    fn visible_bounds<T>(width: u32, pixels: &[T], visible: impl Fn(&T) -> bool) -> Option<Self> {
        let (mut x, mut y, mut right, mut bottom) = (width, u32::MAX, 0, 0);
        for (i, row) in pixels.chunks_exact(width as usize).enumerate() {
            if let Some(first) = row.iter().position(&visible) {
                x = x.min(first as u32);
                y = y.min(i as u32);
                right = right.max(row.iter().rposition(&visible).unwrap() as u32 + 1);
                bottom = i as u32 + 1;
            }
        }
        // A fully transparent image has no meaningful crop.
        (bottom > 0).then(|| Self {
            x,
            y,
            width: right - x,
            height: bottom - y,
        })
    }
}

/// Recover an integer sprite lattice when padding offsets its origin. Require
/// every internal color/alpha transition to agree, so one stray edge can veto it.
pub fn offset_sprite(image: &RgbaImage) -> Option<(Crop, Grid)> {
    let (w, h) = image.dimensions();
    let pixels = image.as_raw().as_chunks::<4>().0;
    let area = Crop::visible_bounds(w, pixels, |p| p[3] != 0)?;
    let aligned = |p| [w, h, area.x, area.y].iter().all(|n| n.is_multiple_of(p));
    let mut pitch = gcd(area.width, area.height);
    if aligned(pitch) {
        return None;
    }
    let stride = w as usize;
    let (mut vertical, mut horizontal) = (false, false);
    for y in 0..area.height {
        let start = (area.y + y) as usize * stride + area.x as usize;
        for x in 0..area.width {
            let i = start + x as usize;
            if x > 0 && pixels[i] != pixels[i - 1] {
                pitch = gcd(pitch, x);
                vertical = true;
            }
            if y > 0 && pixels[i] != pixels[i - stride] {
                pitch = gcd(pitch, y);
                horizontal = true;
            }
            if pitch == 1 {
                return None;
            }
        }
    }
    if !vertical || !horizontal || aligned(pitch) {
        return None;
    }
    let grid = Grid {
        width: area.width / pitch,
        height: area.height / pitch,
    };
    (u64::from(grid.width) * u64::from(grid.height) <= MAX_CELLS).then_some((area, grid))
}
