use crate::Grid;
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
        let visible = |&k: &u8| colors[k as usize][3] != 0;
        let (mut x, mut y, mut right, mut bottom) = (grid.width, grid.height, 0, 0);
        for (i, row) in labels.chunks_exact(grid.width as usize).enumerate() {
            if let Some(first) = row.iter().position(visible) {
                x = x.min(first as u32);
                y = y.min(i as u32);
                right = right.max(row.iter().rposition(visible).unwrap() as u32 + 1);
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
