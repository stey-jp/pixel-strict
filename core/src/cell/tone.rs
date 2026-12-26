//! Straight face geometry and pre-quantization brightness guides.
use super::{AXES, Cell, Grid, Quantized, STRAIGHT_CONTRAST, coverage, labels, neighbor};

pub(super) fn straight_boundary(
    i: usize,
    cell: &Cell,
    q: &Quantized,
    w: usize,
    h: usize,
    g: Grid,
    source: bool,
) -> (u32, f32) {
    let (gx, gy) = (i % g.width as usize, i / g.width as usize);
    for vertical in [true, false] {
        let (column, row, width, height, columns, rows) = if vertical {
            (gx, gy, w, h, g.width as usize, g.height as usize)
        } else {
            (gy, gx, h, w, g.height as usize, g.width as usize)
        };
        let (x0, x1) = (column * width / columns, (column + 1) * width / columns);
        if x1 - x0 < 2 || column == 0 || column + 1 == columns {
            continue;
        }
        let index = |x: usize, y: usize| if vertical { y * w + x } else { x * w + y };
        let palette_at = |x, y| q.labels[index(x, y)] as usize;
        let at = |x, y| {
            if source {
                q.source_luma[index(x, y)] as usize
            } else {
                palette_at(x, y)
            }
        };
        let distance = |a: usize, b: usize| {
            if source {
                (a as f32 - b as f32).powi(2)
            } else {
                q.distances[a][b]
            }
        };
        let threshold = if source {
            24.0 * 24.0
        } else {
            STRAIGHT_CONTRAST
        };
        let mid = (row * height / rows + (row + 1) * height / rows - 1) / 2;
        // Anchor inside the neighboring faces, excluding narrow strokes with
        // the same background on both sides.
        let left = ((column - 1) * width / columns + x0 - 1) / 2;
        let right = (x1 + (column + 2) * width / columns - 1) / 2;
        let (a, b) = (at(left, mid), at(right, mid));
        if source
            && (q.colors[palette_at(left, mid)][3] == 0 || q.colors[palette_at(right, mid)][3] == 0)
        {
            continue;
        }
        let contrast = distance(a, b);
        let palette_contrast = q.distances[palette_at(left, mid)][palette_at(right, mid)];
        if contrast <= threshold || palette_contrast <= STRAIGHT_CONTRAST {
            continue;
        }
        let tolerance = contrast * 0.25;
        // Verify broad faces, rather than accidentally anchoring on another
        // nearby thin line. Palette shades are grouped against fixed anchors.
        let broad = |start: usize, end: usize, seed: usize| {
            (start..end)
                .filter(|&x| distance(seed, at(x, mid)) <= tolerance)
                .count()
                * 4
                >= (end - start) * 3
        };
        if !broad((column - 1) * width / columns, x0, a)
            || !broad(x1, (column + 2) * width / columns, b)
        {
            continue;
        }
        let agrees =
            |x, y| distance(a, at(x - 1, y)) <= tolerance && distance(b, at(x, y)) <= tolerance;
        let search = if source { x0..x1 + 1 } else { x0 + 1..x1 };
        let boundary = search
            .filter(|&x| agrees(x, mid))
            .filter(|&x| !source || distance(at(x - 1, mid), at(x, mid)) >= contrast * 0.0625)
            .max_by(|&x, &other| {
                distance(at(x - 1, mid), at(x, mid))
                    .total_cmp(&distance(at(other - 1, mid), at(other, mid)))
                    .then_with(|| other.cmp(&x))
            });
        let Some(boundary) = boundary else {
            continue;
        };
        let (mut total, mut aligned) = (0, 0);
        for r in row.saturating_sub(2)..=(row + 2).min(rows - 1) {
            let (y0, y1) = (r * height / rows, (r + 1) * height / rows);
            let mut previous = usize::MAX;
            for y in [y0, (y0 + y1 - 1) / 2, y1 - 1] {
                if y == previous {
                    continue;
                }
                previous = y;
                total += 1;
                let (row_a, row_b) = (at(left, y), at(right, y));
                let row_contrast = distance(row_a, row_b);
                let matches = |x| {
                    row_contrast > threshold
                        && distance(row_a, at(x - 1, y)) <= row_contrast * 0.25
                        && distance(row_b, at(x, y)) <= row_contrast * 0.25
                        && (!source || distance(at(x - 1, y), at(x, y)) >= row_contrast * 0.0625)
                };
                // A blended transition may move by one source pixel as its
                // brightness varies. It must still round to the same cell side.
                aligned += usize::from(if source {
                    (boundary.saturating_sub(1).max(x0)..=(boundary + 1).min(x1)).any(|x| {
                        (x - x0 >= x1 - x) == (boundary - x0 >= x1 - boundary) && matches(x)
                    })
                } else {
                    matches(boundary)
                });
            }
        }
        if total < 9 || aligned * 5 < total * 4 {
            continue;
        }
        let target = palette_at(
            if boundary - x0 >= x1 - boundary {
                left
            } else {
                right
            },
            mid,
        );
        let mask: u32 = labels(cell.candidates)
            .filter(|&k| q.distances[target][k] <= (palette_contrast * 0.25).min(0.004))
            .fold(0, |mask, k| mask | (1 << k));
        // When the whole cell already belongs to this face, leave ordinary
        // surface merging enabled instead of locking its small color variations.
        let restricts = cell.candidates & !mask != 0;
        if mask != 0 && (!source || restricts) {
            if mask.count_ones() == 1 {
                return (mask, 0.0);
            }
            // Measure only the selected face inside this cell. Averaging the
            // opposite face as well would bias its tone toward the background.
            let (start, end) = if boundary - x0 >= x1 - boundary {
                (x0, boundary)
            } else {
                (boundary, x1)
            };
            let (y0, y1) = (row * height / rows, (row + 1) * height / rows);
            let mut sum = 0u64;
            for y in y0..y1 {
                for x in start..end {
                    sum += q.source_luma[index(x, y)] as u64;
                }
            }
            return (mask, sum as f32 / ((end - start) * (y1 - y0)) as f32);
        }
    }
    (0, 0.0)
}

pub(super) fn target(
    i: usize,
    cells: &[Cell],
    q: &Quantized,
    g: Grid,
    size: (usize, usize),
    luma: &[f32],
) -> Option<f32> {
    let c = &cells[i];
    if c.samples.is_none() || c.details != 0 || labels(c.present).any(|k| q.colors[k][3] == 0) {
        return None;
    }
    if c.boundary_colors != 0 {
        return boundary_tone(c, q, luma);
    }
    let mask = c.significant(0.1);
    if mask.count_ones() < 2 || coverage(c, mask) < 0.88 {
        return None;
    }
    coherent_tone(i, cells, q, g, mask).or_else(|| diagonal_tone(i, c, q, g, size, luma, mask))
}

// Brightness range and error gap between the two closest shades.
fn shade_range(mask: u32, luma: &[f32], target: f32) -> (f32, f32, f32) {
    let (mut nearest, mut next) = (f32::INFINITY, f32::INFINITY);
    let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
    for k in labels(mask) {
        low = low.min(luma[k]);
        high = high.max(luma[k]);
        let error = (luma[k] - target).abs();
        if error < nearest {
            next = nearest;
            nearest = error;
        } else {
            next = next.min(error);
        }
    }
    (low, high, next - nearest)
}

// Geometry already restricts choices to one face. Resolve competing close
// shades using that face's source brightness without admitting colors across it.
fn boundary_tone(c: &Cell, q: &Quantized, luma: &[f32]) -> Option<f32> {
    if labels(c.boundary_colors)
        .any(|a| labels(c.boundary_colors).any(|b| q.distances[a][b] > 0.004))
    {
        return None;
    }
    let (low, high, gap) = shade_range(c.boundary_colors, luma, c.boundary_luma);
    // Near a palette midpoint, noise must not flip an otherwise stable shade.
    // Leave subtle surface shades and ambiguous choices to the existing score.
    if high - low < 10.0 || gap < 4.0 {
        return None;
    }
    Some(c.boundary_luma)
}

// Three competing shades of a continuous stroke must not receive more weight
// than the source brightness merely because one forms a thin stripe in a cell.
fn coherent_tone(i: usize, cells: &[Cell], q: &Quantized, g: Grid, mask: u32) -> Option<f32> {
    let c = &cells[i];
    if mask.count_ones() < 3
        || c.coverage(c.dominant as usize) > 0.75
        || labels(mask).any(|a| labels(mask).any(|b| q.distances[a][b] > 0.018))
    {
        return None;
    }
    let family = (0..q.colors.len())
        .filter(|&k| q.distances[c.dominant as usize][k] <= 0.018)
        .fold(0, |mask, k| mask | (1 << k));
    for (axis, &(dx, dy)) in AXES[..2].iter().enumerate() {
        if !labels(mask).any(|k| c.line(k) >= 0.6 && c.direction(k) == axis as u8) {
            continue;
        }
        let mut total = c.source_luma;
        let mut ambiguous = 1;
        let mut count = 1;
        let mut stopped = [false; 2];
        // Keep a centered five-cell window when possible. At an endpoint or a
        // lighting step, seek the missing support on the same uninterrupted side.
        // Stop on a brightness/direction change; never skip cells to collect votes.
        'support: for distance in 1..=4 {
            for (side, sign) in [-1, 1].into_iter().enumerate() {
                if stopped[side] {
                    continue;
                }
                let Some(n) = neighbor(i, dx * sign * distance, dy * sign * distance, g) else {
                    stopped[side] = true;
                    continue;
                };
                let other = &cells[n];
                if (other.source_luma - c.source_luma).abs() > 6.0
                    || coverage(other, family) < 0.88
                    || !labels(family).any(|k| {
                        other.coverage(k) >= 0.1
                            && other.line(k) >= 0.6
                            && other.direction(k) == axis as u8
                    })
                {
                    stopped[side] = true;
                    continue;
                }
                total += other.source_luma;
                ambiguous += usize::from(
                    other.boundary_colors == 0
                        && other.details == 0
                        && labels(family).filter(|&k| other.coverage(k) >= 0.1).count() >= 3,
                );
                count += 1;
                if count == 5 {
                    break 'support;
                }
            }
        }
        if count == 5 && ambiguous >= 3 {
            return Some(total / 5.0);
        }
    }
    None
}

// Compare translated source profiles, including shallow diagonals. Cell-level
// directions alone alias a 2:1 staircase into alternating horizontal/diagonal
// fragments and over-reward its minor shades as separate lines.
fn diagonal_tone(
    i: usize,
    c: &Cell,
    q: &Quantized,
    g: Grid,
    (w, h): (usize, usize),
    luma: &[f32],
    mask: u32,
) -> Option<f32> {
    let (gx, gy) = (i % g.width as usize, i / g.width as usize);
    let (x0, x1) = (gx * w / g.width as usize, (gx + 1) * w / g.width as usize);
    let (y0, y1) = (gy * h / g.height as usize, (gy + 1) * h / g.height as usize);
    if x1 - x0 < 3 || y1 - y0 < 3 {
        return None;
    }
    if labels(mask).any(|a| {
        labels(mask).any(|b| {
            q.distances[a][b] > 0.06
                || [0, 2].into_iter().any(|channel| {
                    let chroma = |k: usize| q.colors[k][channel] as i16 - q.colors[k][1] as i16;
                    (chroma(a) - chroma(b)).abs() > 40
                })
        })
    }) {
        return None;
    }
    let (low, high, gap) = shade_range(mask, luma, c.source_luma);
    // Small palette variations in a flat face are not diagonal structure.
    // Keep them eligible for the existing region merge and noise removal.
    if high - low < 20.0 {
        return None;
    }
    let xs = [x0, (x0 + x1 - 1) / 2, x1 - 1];
    let ys = [y0, (y0 + y1 - 1) / 2, y1 - 1];
    let profile_matches = |dx: i32, dy: i32| {
        let mut error = 0;
        let mut brightness = 0i32;
        for y in ys {
            for x in xs {
                let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 {
                    return false;
                }
                let (a, b) = (y * w + x, yy as usize * w + xx as usize);
                let difference = q.source_luma[a].abs_diff(q.source_luma[b]) as u32;
                if q.colors[q.labels[b] as usize][3] == 0
                    || q.distances[q.labels[a] as usize][q.labels[b] as usize] > 0.06
                {
                    return false;
                }
                error += difference;
                brightness += q.source_luma[a] as i32 - q.source_luma[b] as i32;
            }
        }
        error <= 9 * 18 && brightness.abs() <= 9 * 6
    };
    for swap in [false, true] {
        let major = 2 * if swap { y1 - y0 } else { x1 - x0 } as i32;
        let minor = if swap { x1 - x0 } else { y1 - y0 } as i32;
        for step in [(minor + 1) / 2, minor, minor * 3 / 2, minor * 2] {
            for sign in [-1, 1] {
                let (dx, dy) = if swap {
                    (step * sign, major)
                } else {
                    (major, step * sign)
                };
                // Visit every intervening cell-length, allowing only a one
                // source-pixel phase adjustment perpendicular to the scan.
                let mut support = 0;
                for side in [-1, 1] {
                    for distance in 1..=4 - support {
                        if !(-1..=1).any(|phase| {
                            profile_matches(
                                dx * distance * side / 2 + if swap { phase } else { 0 },
                                dy * distance * side / 2 + if swap { 0 } else { phase },
                            )
                        }) {
                            break;
                        }
                        support += 1;
                    }
                }
                if support >= 4 {
                    // Do not reinterpret a narrow ridge as a flat face: both
                    // sides of a real thin line can have the same background.
                    let side_luma = |sign: i32| {
                        let x = xs[1] as i32 - dy * sign / 2;
                        let y = ys[1] as i32 + dx * sign / 2;
                        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                            return None;
                        }
                        let index = y as usize * w + x as usize;
                        (q.colors[q.labels[index] as usize][3] != 0)
                            .then_some(q.source_luma[index] as f32)
                    };
                    let (Some(a), Some(b)) = (side_luma(-1), side_luma(1)) else {
                        continue;
                    };
                    if (a - b).abs() < 12.0
                        && ((a.min(b) - c.source_luma > 6.0 && a.min(b) - low >= 24.0)
                            || (c.source_luma - a.max(b) > 6.0 && high - a.max(b) >= 24.0))
                    {
                        // A supported narrow ridge needs its ink, not the
                        // average of ink and background, even at an endpoint.
                        return Some(if a.min(b) > c.source_luma { low } else { high });
                    }
                    // At a palette midpoint, leave shade selection to the
                    // existing score instead of amplifying small source noise.
                    if gap < 4.0 {
                        continue;
                    }
                    return Some(c.source_luma);
                }
            }
        }
    }
    None
}
