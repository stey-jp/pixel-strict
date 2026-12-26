mod tone;

use crate::{Options, color::Quantized, grid::Grid};
use serde::Serialize;
use std::collections::VecDeque;

const AXES: [(i32, i32); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];
const STRAIGHT_CONTRAST: f32 = 0.0007;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Class {
    #[default]
    Flat,
    Edge,
    Detail,
    Unknown,
    Line,
}

#[derive(Default)]
pub struct Cell {
    // Single-color cells (including every 1px cell) need no palette allocation.
    // Mixed cells store only present labels, in ascending palette order.
    samples: Option<Box<[ColorSample]>>,
    present: u32,
    // Labels occupying at least 5.5% of this cell, in palette order.
    candidates: u32,
    solid_line: f32,
    solid_direction: u8,
    solid_borders: u8,
    // Allowed source colors on the majority side of a stable straight boundary.
    boundary_colors: u32,
    boundary_luma: f32,
    source_luma: f32,
    pub dominant: u8,
    pub class: Class,
    // Palette bitsets keep protection bounded to colors actually present in a cell.
    silhouette: u32,
    lines: u32,
    details: u32,
}

#[derive(Clone, Copy, Default)]
struct ColorSample {
    coverage: f32,
    line: f32,
    direction: u8,
    // Left, right, top and bottom contact bits for this label.
    borders: u8,
}

impl Cell {
    fn mark_detail(&mut self, label: u8) {
        self.details |= 1 << label;
        if self.class != Class::Line {
            self.class = Class::Detail;
        }
    }

    fn sample(&self, k: usize) -> ColorSample {
        let bit = 1u32 << k;
        if self.present & bit == 0 {
            return ColorSample::default();
        }
        match &self.samples {
            Some(samples) => samples[(self.present & (bit - 1)).count_ones() as usize],
            None => ColorSample {
                coverage: 1.0,
                line: self.solid_line,
                direction: self.solid_direction,
                borders: self.solid_borders,
            },
        }
    }

    fn coverage(&self, k: usize) -> f32 {
        self.sample(k).coverage
    }

    fn line(&self, k: usize) -> f32 {
        self.sample(k).line
    }

    fn direction(&self, k: usize) -> u8 {
        self.sample(k).direction
    }

    fn coverages(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        labels(self.present).map(|k| (k, self.coverage(k)))
    }

    fn touches(&self, side: usize, mask: u32) -> bool {
        labels(mask & self.present).any(|k| self.sample(k).borders & (1 << side) != 0)
    }

    fn significant(&self, minimum: f32) -> u32 {
        labels(self.candidates)
            .filter(|&k| self.coverage(k) >= minimum)
            .fold(0, |mask, k| mask | (1 << k))
    }
}

// Building-oriented defaults. Future presets can replace this balance without
// changing classification, the pipeline, or output geometry.
struct ShapeBalance {
    silhouette: f32,
    line: f32,
    detail: f32,
    smoothing: [f32; 5],
    silhouette_smoothing: f32,
    retention_weights: [f64; 4],
    candidate_weight: f64,
    refinement_penalty: f64,
    tone_error_weight: f32,
    tone_structure_weight: f32,
}
const BUILDING: ShapeBalance = ShapeBalance {
    silhouette: 0.45,
    line: 0.85,
    detail: 0.65,
    smoothing: [1.0, 0.10, 0.035, 0.10, 0.025],
    silhouette_smoothing: 0.015,
    retention_weights: [0.35, 0.30, 0.20, 0.15],
    candidate_weight: 1.25,
    refinement_penalty: 0.08,
    tone_error_weight: 0.25,
    tone_structure_weight: 0.1,
};

fn smoothing_factor(c: &Cell) -> f32 {
    if c.silhouette != 0 {
        return BUILDING.silhouette_smoothing;
    }
    BUILDING.smoothing[c.class as usize]
}

fn protected(c: &Cell) -> bool {
    c.silhouette | c.lines | c.details | c.boundary_colors != 0
}

fn neighbor(i: usize, dx: i32, dy: i32, g: Grid) -> Option<usize> {
    let x = (i % g.width as usize) as i32 + dx;
    let y = (i / g.width as usize) as i32 + dy;
    if x >= 0 && y >= 0 && x < g.width as i32 && y < g.height as i32 {
        Some(y as usize * g.width as usize + x as usize)
    } else {
        None
    }
}

// Keep row-major accumulation order without dividing once per neighbor.
fn neighbors(i: usize, g: Grid) -> impl Iterator<Item = usize> + Clone {
    let w = g.width as usize;
    let x = i % w;
    let y = i / w;
    let left = x.saturating_sub(1);
    let right = (x + 2).min(w);
    (y.saturating_sub(1)..(y + 2).min(g.height as usize))
        .flat_map(move |row| row * w + left..row * w + right)
        .filter(move |&n| n != i)
}

fn adjacent(i: usize, g: Grid) -> impl Iterator<Item = usize> {
    let w = g.width as usize;
    let x = i % w;
    [
        (x + 1 < w).then_some(i + 1),
        (x != 0).then(|| i - 1),
        (i + w < w * g.height as usize).then_some(i + w),
        i.checked_sub(w),
    ]
    .into_iter()
    .flatten()
}

pub fn analyze(q: &Quantized, w: usize, h: usize, g: Grid) -> Result<Vec<Cell>, String> {
    let memory_error = || "Not enough memory to analyze this image; choose a smaller grid width";
    let mut cells = Vec::new();
    cells
        .try_reserve_exact((g.width * g.height) as usize)
        .map_err(|_| memory_error())?;
    // A single palette entry forms one component. Only components of
    // two to six cells are classified as details by protect_details.
    if q.colors.len() == 1 {
        let len = (g.width * g.height) as usize;
        let detail = (2..=6).contains(&len);
        cells.resize_with(len, || Cell {
            present: 1,
            candidates: 1,
            details: u32::from(detail),
            class: if detail { Class::Detail } else { Class::Flat },
            ..Cell::default()
        });
        return Ok(cells);
    }
    for gy in 0..g.height as usize {
        let y0 = gy * h / g.height as usize;
        let y1 = (gy + 1) * h / g.height as usize;
        for gx in 0..g.width as usize {
            let x0 = gx * w / g.width as usize;
            let x1 = (gx + 1) * w / g.width as usize;
            // A solid square has no preferred direction. The common small
            // squares need neither 32 histograms nor second moments.
            let i = y0 * w + x0;
            let dominant = q.labels[i];
            let side = x1 - x0;
            if side == y1 - y0
                && side <= 32
                && (side == 1
                    || (q.labels[(y1 - 1) * w + x1 - 1] == dominant
                        && (y0..y1).all(|y| {
                            q.labels[y * w + x0..y * w + x1]
                                .iter()
                                .all(|&k| k == dominant)
                        })))
            {
                cells.push(Cell {
                    dominant,
                    present: 1 << dominant,
                    candidates: 1 << dominant,
                    solid_borders: 0b1111,
                    ..Default::default()
                });
                continue;
            }
            let mut present = 0u32;
            let mut counts = [0u32; 32];
            let mut luma_sum = 0u64;
            let mut moments = [[0.0f32; 5]; 32];
            for y in y0..y1 {
                for x in x0..x1 {
                    let k = q.labels[y * w + x] as usize;
                    present |= 1 << k;
                    counts[k] += 1;
                    luma_sum += q.source_luma[y * w + x] as u64;
                    let rx = (x - x0) as f32;
                    let ry = (y - y0) as f32;
                    let m = &mut moments[k];
                    m[0] += rx;
                    m[1] += ry;
                    m[2] += rx * rx;
                    m[3] += ry * ry;
                    m[4] += rx * ry;
                }
            }
            let total = ((x1 - x0) * (y1 - y0)) as f32;
            let mut borders = [0u8; 32];
            let mixed = present.count_ones() > 1;
            if mixed {
                for y in y0..y1 {
                    borders[q.labels[y * w + x0] as usize] |= 1;
                    borders[q.labels[y * w + x1 - 1] as usize] |= 2;
                }
                for x in x0..x1 {
                    borders[q.labels[y0 * w + x] as usize] |= 4;
                    borders[q.labels[(y1 - 1) * w + x] as usize] |= 8;
                }
            }
            let dominant = labels(present)
                .max_by_key(|&k| (counts[k], std::cmp::Reverse(k)))
                .unwrap();
            let mut cell = Cell {
                present,
                source_luma: luma_sum as f32 / total,
                dominant: dominant as u8,
                ..Cell::default()
            };
            let mut samples = Vec::new();
            if mixed {
                samples
                    .try_reserve_exact(present.count_ones() as usize)
                    .map_err(|_| memory_error())?;
            }
            let mut significant = 0;
            let mut similar_coverage = 0.0;
            let mut thin_contour = false;
            let mut elongated = false;
            for k in labels(present) {
                let coverage = counts[k] as f32 / total;
                let mut sample = ColorSample {
                    coverage,
                    borders: if mixed { borders[k] } else { 0b1111 },
                    ..ColorSample::default()
                };
                if counts[k] >= 2 {
                    let m = moments[k].map(|v| v / counts[k] as f32);
                    let xx = m[2] - m[0] * m[0];
                    let yy = m[3] - m[1] * m[1];
                    let xy = m[4] - m[0] * m[1];
                    sample.line = ((xx - yy).powi(2) + 4.0 * xy * xy).sqrt() / (xx + yy).max(0.001);
                    sample.direction = if xy.abs() > (xx - yy).abs() * 0.5 {
                        if xy >= 0.0 { 2 } else { 3 }
                    } else {
                        u8::from(xx < yy)
                    };
                }
                if coverage >= 0.055 {
                    cell.candidates |= 1 << k;
                    thin_contour |= sample.line > 0.75 && q.distances[dominant][k] > 0.008;
                }
                elongated |= sample.line > 0.45;
                significant += usize::from(coverage >= 0.12);
                if q.distances[dominant][k] <= 0.004 {
                    similar_coverage += coverage;
                }
                if mixed {
                    samples.push(sample);
                } else {
                    cell.solid_line = sample.line;
                    cell.solid_direction = sample.direction;
                    cell.solid_borders = sample.borders;
                }
            }
            cell.class = if thin_contour {
                Class::Edge
            } else if similar_coverage >= 0.88 {
                Class::Flat
            } else if significant <= 2 && elongated {
                Class::Edge
            } else if significant >= 3 {
                Class::Detail
            } else {
                Class::Unknown
            };
            if mixed {
                cell.samples = Some(samples.into_boxed_slice());
            }
            cells.push(cell);
        }
    }
    // A pure-color cell can itself be a thin contour. Context must classify it too.
    for i in 0..cells.len() {
        let c = &cells[i];
        if c.class == Class::Flat
            && neighbors(i, g)
                .any(|n| q.distances[c.dominant as usize][cells[n].dominant as usize] > 0.008)
        {
            cells[i].class = Class::Edge;
        }
    }
    protect_silhouettes(&mut cells, q, g);
    protect_lines(&mut cells, q, g);
    protect_details(&mut cells, q, g);
    for (i, cell) in cells.iter_mut().enumerate() {
        if labels(cell.candidates)
            .any(|k| q.distances[k][cell.dominant as usize] > STRAIGHT_CONTRAST)
        {
            (cell.boundary_colors, cell.boundary_luma) =
                tone::straight_boundary(i, cell, q, w, h, g, false);
            if cell.boundary_colors == 0 {
                (cell.boundary_colors, cell.boundary_luma) =
                    tone::straight_boundary(i, cell, q, w, h, g, true);
            }
        }
    }
    Ok(cells)
}

fn protect_silhouettes(cells: &mut [Cell], q: &Quantized, g: Grid) {
    // Flood border-connected surfaces against a fixed seed, never color-chain
    // through gradients. This is an exterior approximation, not segmentation.
    let mut exterior = vec![false; cells.len()];
    let mut queue = VecDeque::new();
    for start in 0..cells.len() {
        let x = start % g.width as usize;
        let y = start / g.width as usize;
        if exterior[start]
            || (x > 0 && y > 0 && x + 1 < g.width as usize && y + 1 < g.height as usize)
        {
            continue;
        }
        exterior[start] = true;
        let seed = cells[start].dominant as usize;
        queue.push_back(start);
        while let Some(i) = queue.pop_front() {
            for n in adjacent(i, g) {
                if !exterior[n] && q.distances[seed][cells[n].dominant as usize] <= 0.004 {
                    exterior[n] = true;
                    queue.push_back(n);
                }
            }
        }
    }
    for i in 0..cells.len() {
        let candidates = cells[i].candidates;
        let alpha = q.colors[cells[i].dominant as usize][3];
        if labels(candidates).any(|k| q.colors[k][3] != alpha) {
            cells[i].silhouette = candidates;
            continue;
        }
        let mut mask = 0;
        for k in labels(candidates) {
            let boundary = neighbors(i, g).any(|n| {
                let other = cells[n].dominant as usize;
                q.colors[k][3] != q.colors[other][3]
                    || ((exterior[i] || exterior[n]) && q.distances[k][other] > 0.008)
            });
            if boundary {
                mask |= 1 << k;
            }
        }
        cells[i].silhouette = mask;
    }
}

fn protect_lines(cells: &mut [Cell], q: &Quantized, g: Grid) {
    for i in 0..cells.len() {
        let mut mask = 0;
        for k in labels(cells[i].candidates) {
            let amount = cells[i].coverage(k);
            let subcell = amount <= 0.5
                && thin_direction(&cells[i], k, q)
                && q.distances[k][cells[i].dominant as usize] > 0.008
                && directional_support(i, k, cells, g, q, false)
                    > if cells[i].line(k) > 0.75 {
                        0.12
                    } else {
                        cells[i].line(k) * 0.12
                    };
            let thin = amount >= 0.5
                && AXES.iter().any(|&(dx, dy)| {
                    let along = [-1, 1].into_iter().any(|s| {
                        neighbor(i, dx * s, dy * s, g).is_some_and(|n| cells[n].coverage(k) >= 0.5)
                    });
                    // Contrast on both sides within two cells excludes broad faces.
                    along
                        && [-1, 1].into_iter().all(|s| {
                            (1..=2).any(|d| {
                                neighbor(i, -dy * s * d, dx * s * d, g).is_some_and(|n| {
                                    cells[n].coverage(k) < 0.18
                                        && q.distances[k][cells[n].dominant as usize] > 0.0007
                                })
                            })
                        })
                });
            if subcell || thin {
                mask |= 1 << k;
            }
        }
        cells[i].lines = mask;
        if mask != 0 {
            cells[i].class = Class::Line;
        }
    }
    // Join turns and T-junctions from the original line map. A corner lacks
    // two-sided perpendicular contrast, but must not be treated as flat noise.
    let lines: Vec<_> = cells.iter().map(|c| c.lines).collect();
    for (i, cell) in cells.iter_mut().enumerate() {
        for k in labels(cell.candidates & !cell.lines) {
            if cell.coverage(k) < 0.18 {
                continue;
            }
            let axes = AXES
                .iter()
                .filter(|&&(dx, dy)| {
                    [-1, 1].into_iter().any(|s| {
                        neighbor(i, dx * s, dy * s, g).is_some_and(|n| lines[n] & (1 << k) != 0)
                    })
                })
                .take(2)
                .count();
            if axes >= 2 {
                cell.lines |= 1 << k;
                cell.class = Class::Line;
            }
        }
    }
}

// Visit the whole component so it cannot be counted twice. Keep only the
// frontier and up to six indices, even when the component spans the canvas.
#[derive(Default)]
struct Component {
    queue: VecDeque<usize>,
    small: [usize; 6],
}

impl Component {
    fn detail(&mut self, start: usize, g: Grid, mut visit: impl FnMut(usize) -> bool) -> &[usize] {
        self.queue.push_back(start);
        let mut len = 0;
        while let Some(i) = self.queue.pop_front() {
            if len < self.small.len() {
                self.small[len] = i;
            }
            len += 1;
            for n in neighbors(i, g) {
                if visit(n) {
                    self.queue.push_back(n);
                }
            }
        }
        if (2..=self.small.len()).contains(&len) {
            &self.small[..len]
        } else {
            &[]
        }
    }
}

fn protect_details(cells: &mut [Cell], q: &Quantized, g: Grid) {
    // Group near-identical dominant shades before measuring component size;
    // palette fragments of a noisy face are not separate small objects.
    let mut seen = vec![false; cells.len()];
    let mut component = Component::default();
    for start in 0..cells.len() {
        if seen[start] {
            continue;
        }
        let seed = cells[start].dominant as usize;
        seen[start] = true;
        let region = component.detail(start, g, |n| {
            if seen[n] || q.distances[seed][cells[n].dominant as usize] > STRAIGHT_CONTRAST {
                return false;
            }
            seen[n] = true;
            true
        });
        for &i in region {
            let cell = &mut cells[i];
            cell.mark_detail(cell.dominant);
        }
    }
    drop(seen);
    // Only a contrasting minority label can acquire a second protection bit.
    // Start there but include all connected cells when measuring its size.
    if cells.iter().all(|c| c.samples.is_none()) {
        return;
    }
    let mut visited = vec![0u32; cells.len()];
    for start in 0..cells.len() {
        let c = &cells[start];
        let minority = c.candidates & !visited[start] & !(1 << c.dominant);
        for k in labels(minority) {
            let bit = 1 << k;
            if cells[start].coverage(k) < 0.18
                || q.distances[k][cells[start].dominant as usize] <= 0.008
            {
                continue;
            }
            visited[start] |= bit;
            let region = component.detail(start, g, |n| {
                if visited[n] & bit != 0 || cells[n].coverage(k) < 0.18 {
                    return false;
                }
                visited[n] |= bit;
                true
            });
            let contrast = region.iter().any(|&i| {
                neighbors(i, g).any(|n| {
                    cells[n].coverage(k) < 0.18
                        && q.distances[k][cells[n].dominant as usize] > 0.0003
                })
            });
            if contrast {
                for &i in region {
                    if q.distances[k][cells[i].dominant as usize] > 0.008 {
                        cells[i].mark_detail(k as u8);
                    }
                }
            }
        }
    }
}

fn labels(mut mask: u32) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        if mask == 0 {
            return None;
        }
        let k = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        Some(k)
    })
}

fn coverage(c: &Cell, mask: u32) -> f32 {
    labels(mask & c.present).map(|k| c.coverage(k)).sum()
}

fn supporting_coverage(c: &Cell, k: usize, mask: u32, axis: u8) -> f32 {
    // Fall back across a shade change, rather than boosting colors already
    // represented in the neighboring cell (e.g. mixed boundary pixels).
    if c.present & (1 << k) != 0 {
        return c.coverage(k);
    }
    let amount = labels(mask & c.present)
        .filter(|&label| c.line(label) >= 0.60 && c.direction(label) == axis)
        .map(|label| c.coverage(label))
        .sum::<f32>();
    // A different broad face is not evidence for a minority line color.
    if amount <= 0.5 { amount } else { 0.0 }
}

fn thin_direction(c: &Cell, k: usize, q: &Quantized) -> bool {
    // Half-cell-width straight strokes have lower anisotropy. Accept those
    // only at strong contrast so blended face edges are not promoted to lines.
    c.line(k) > 0.75
        || (c.direction(k) < 2 && c.line(k) >= 0.60 && q.distances[k][c.dominant as usize] > 0.05)
}

fn contrasting_shades(k: usize, dominant: usize, q: &Quantized) -> u32 {
    let tolerance = q.distances[k][dominant] * 0.125;
    labels(q.shades[k])
        .filter(|&other| q.distances[k][other] <= tolerance)
        .fold(0, |mask, other| mask | (1 << other))
}

fn support_mask(c: &Cell, k: usize, q: &Quantized) -> u32 {
    // Similar shades may support a high-contrast subcell contour, never a
    // low-contrast face or a different opacity. Selection still uses real colors.
    if c.coverage(k) <= 0.5
        && thin_direction(c, k, q)
        && q.distances[k][c.dominant as usize] > 0.008
    {
        contrasting_shades(k, c.dominant as usize, q)
    } else {
        1 << k
    }
}

fn directional_support(
    i: usize,
    k: usize,
    cells: &[Cell],
    g: Grid,
    q: &Quantized,
    endpoints: bool,
) -> f32 {
    let c = &cells[i];
    let sample = c.sample(k);
    let mask = support_mask(c, k, q);
    let mut best = 0.0f32;
    for (axis, &(dx, dy)) in AXES.iter().enumerate() {
        if sample.line > 0.45 && sample.direction != axis as u8 {
            continue;
        }
        let mut support = [0.0f32; 2];
        for (side, sign) in [-1, 1].into_iter().enumerate() {
            let Some(n) = neighbor(i, dx * sign, dy * sign, g) else {
                continue;
            };
            let other = &cells[n];
            let amount = (supporting_coverage(other, k, mask, axis as u8) / 0.18).min(1.0);
            // One-sided support preserves endpoints only during color selection.
            if endpoints {
                best = best.max(amount * 0.6);
            }
            support[side] = if other.line(k) > 0.5 && other.direction(k) != axis as u8 {
                amount * 0.25
            } else {
                amount
            };
        }
        let [a, b] = support;
        let own = if sample.line > 0.45 {
            sample.line
        } else {
            0.35
        };
        best = best.max(own * (a.min(b) * 0.85 + a.max(b) * 0.15));
    }
    best
}

fn straight_spill(i: usize, k: usize, cells: &[Cell], g: Grid, q: &Quantized) -> bool {
    let c = &cells[i];
    let axis = c.direction(k) as usize;
    if axis > 1 || c.line(k) < 0.90 || q.distances[k][c.dominant as usize] <= 0.008 {
        return false;
    }
    let mask = contrasting_shades(k, c.dominant as usize, q);
    if coverage(c, mask) > 0.5 {
        return false;
    }
    let (dx, dy) = AXES[axis];
    let (px, py) = (dy, dx);
    for sign in [-1, 1] {
        let Some(j) = neighbor(i, px * sign, py * sign, g) else {
            continue;
        };
        let side = if axis == 1 { 0 } else { 2 } + usize::from(sign > 0);
        // Only consolidate fragments actually touching across the same border.
        if !c.touches(side, mask) || !cells[j].touches(side ^ 1, mask) {
            continue;
        }
        let mut sums = [0.0; 2];
        let mut rows = 0;
        let mut joined = 0;
        let mut straight = true;
        for offset in -2..=2 {
            let (Some(a), Some(b)) = (
                neighbor(i, dx * offset, dy * offset, g),
                neighbor(j, dx * offset, dy * offset, g),
            ) else {
                continue;
            };
            let pair = [&cells[a], &cells[b]];
            let amounts = pair.map(|cell| coverage(cell, mask));
            if amounts[0] + amounts[1] < 0.055 {
                continue;
            }
            // Broad lines, turns and crossings keep their original decisions.
            if amounts[0] + amounts[1] > 0.75
                || pair.iter().zip(amounts).any(|(cell, amount)| {
                    amount >= 0.055
                        && !labels(mask).any(|label| {
                            cell.coverage(label) >= 0.055
                                && cell.line(label) >= 0.60
                                && cell.direction(label) as usize == axis
                        })
                })
            {
                straight = false;
                break;
            }
            rows += 1;
            joined += usize::from(pair[0].touches(side, mask) && pair[1].touches(side ^ 1, mask));
            for (sum, amount) in sums.iter_mut().zip(amounts) {
                *sum += amount;
            }
        }
        if straight
            && rows >= 3
            && joined >= 2
            && (sums[1] > sums[0] || (sums[1] == sums[0] && j < i))
        {
            return true;
        }
    }
    false
}

pub fn decide(
    cells: &[Cell],
    q: &Quantized,
    g: Grid,
    o: &Options,
    size: (usize, usize),
) -> Vec<u8> {
    let luma: Vec<_> = q
        .colors
        .iter()
        .map(|c| (77.0 * c[0] as f32 + 150.0 * c[1] as f32 + 29.0 * c[2] as f32) / 256.0)
        .collect();
    let smooth = [0.0, 0.45, 0.85, 1.2][o.smoothing as usize];
    let protect = [0.0, 0.55, 0.95, 1.35][o.edge_protection as usize];
    let tolerance = [0.0, 0.0007, 0.0018, 0.004][o.smoothing as usize];
    let shape = [0.0, 0.55, 1.0, 1.45][o.shape_protection as usize];
    // Without an eligible pair of shades a flood cannot change any votes.
    let merge = (0..q.colors.len()).any(|k| q.distances[k][..k].iter().any(|&d| d <= tolerance));
    if !merge && cells.iter().all(|c| c.samples.is_none()) {
        return cells.iter().map(|c| c.dominant).collect();
    }
    let mut output = Vec::with_capacity(cells.len());
    for (i, c) in cells.iter().enumerate() {
        let ns = neighbors(i, g);
        let mut candidates = c.candidates;
        if c.boundary_colors != 0 {
            candidates = c.boundary_colors;
        } else if merge && c.class == Class::Flat {
            // Nearby shades of a flat surface may compete even when absent.
            for n in ns.clone() {
                let k = cells[n].dominant;
                if q.distances[c.dominant as usize][k as usize] <= tolerance {
                    candidates |= 1 << k;
                }
            }
        }
        if candidates.count_ones() <= 1 {
            output.push(if candidates == 0 {
                c.dominant
            } else {
                candidates.trailing_zeros() as u8
            });
            continue;
        }
        let mut adjacent_cells = [0usize; 8];
        let mut count = 0;
        for n in ns {
            adjacent_cells[count] = n;
            count += 1;
        }
        let adjacent_cells = &adjacent_cells[..count];
        let neighbor_count = count.max(1) as f32;
        let mut best = c.dominant;
        let mut best_score = f32::NEG_INFINITY;
        let effective_smoothing = smooth * smoothing_factor(c);
        let tone = tone::target(i, cells, q, g, size, &luma);
        let structure_weight = if tone.is_some() {
            BUILDING.tone_structure_weight
        } else {
            1.0
        };
        for k in labels(candidates) {
            let delta = q.distances[c.dominant as usize][k];
            let near = delta <= tolerance;
            if c.boundary_colors == 0 && straight_spill(i, k, cells, g, q) {
                continue;
            }
            let continuity = adjacent_cells
                .iter()
                .map(|&n| cells[n].coverage(k))
                .sum::<f32>()
                / neighbor_count;
            let edge = directional_support(i, k, cells, g, q, c.lines & (1 << k) != 0);
            let (coverage_weight, edge_weight) = match c.class {
                Class::Flat => (0.65, 0.15),
                Class::Edge | Class::Line => (1.0, 1.0),
                Class::Detail => (1.2, 0.65),
                Class::Unknown => (1.15, 0.55),
            };
            let isolated = if continuity < 0.01 && edge < 0.1 {
                1.0
            } else {
                0.0
            };
            let variation = if near {
                delta.sqrt() * 2.0
            } else {
                delta.sqrt() * 0.35
            };
            let score = c.coverage(k) * coverage_weight
                + continuity * (0.12 + effective_smoothing)
                + edge * protect * edge_weight * structure_weight
                + shape
                    * structure_weight
                    * (if c.lines & (1 << k) != 0 {
                        BUILDING.line * edge
                    } else {
                        0.0
                    } + if c.silhouette & (1 << k) != 0 {
                        BUILDING.silhouette * (c.coverage(k) + edge).min(1.0)
                    } else {
                        0.0
                    } + if c.details & (1 << k) != 0 {
                        BUILDING.detail * if c.silhouette != 0 { 1.2 } else { 1.0 }
                    } else {
                        0.0
                    })
                - isolated * effective_smoothing * 0.20
                - tone.map_or(0.0, |value| {
                    (luma[k] - value).abs() * BUILDING.tone_error_weight
                })
                - variation;
            if score > best_score {
                best_score = score;
                best = k as u8;
            }
        }
        output.push(best);
    }
    if !merge {
        return output;
    }
    // Merge only connected FLAT regions, bounded against a fixed seed color.
    // No in-place neighborhood updates: traversal order cannot propagate new colors.
    // Writes only touch visited cells, which later searches never read.
    let mut region = Vec::new();
    let mut visited = vec![false; cells.len()];
    for start in 0..cells.len() {
        if visited[start] || cells[start].class != Class::Flat || protected(&cells[start]) {
            continue;
        }
        visited[start] = true;
        let seed = output[start] as usize;
        region.clear();
        region.push(start);
        let mut cursor = 0;
        let mut votes = [0u32; 32];
        while cursor < region.len() {
            let i = region[cursor];
            cursor += 1;
            votes[output[i] as usize] += 1;
            for n in adjacent(i, g) {
                if !visited[n]
                    && cells[n].class != Class::Detail
                    && cells[n].lines | cells[n].details == 0
                    && cells[n].boundary_colors == 0
                    // Exterior boundaries allow only much closer shades of the
                    // same face; opacity/contrast boundaries cannot be merged.
                    && q.distances[seed][output[n] as usize]
                        <= tolerance * if cells[n].silhouette != 0 { 0.2 } else { 1.0 }
                    && cells[n]
                        .coverages()
                        .filter(|(k, _)| q.distances[seed][*k] <= tolerance)
                        .map(|(_, v)| v)
                        .sum::<f32>()
                        >= 0.88
                {
                    visited[n] = true;
                    region.push(n);
                }
            }
        }
        let winner = (0..q.colors.len())
            .max_by_key(|&k| (votes[k], std::cmp::Reverse(k)))
            .unwrap_or(seed) as u8;
        for &i in &region {
            output[i] = winner;
        }
    }
    output
}

#[derive(Debug, Clone, Serialize)]
pub struct Metrics {
    pub surface_uniformity: f64,
    pub edge_continuity: f64,
    pub isolated_pixels: usize,
    pub source_error: f64,
    pub grid_alignment: f64,
    pub silhouette_count: usize,
    pub preserved_detail_count: usize,
    pub silhouette_retention: f64,
    pub line_continuity_retention: f64,
    pub line_width_retention: f64,
    pub small_detail_retention: f64,
    pub corner_edge_consistency: f64,
    pub shape_score: f64,
    pub score: f64,
}

pub fn evaluate(
    cells: &[Cell],
    out: &[u8],
    q: &Quantized,
    g: Grid,
    alignment: f64,
    (w, h): (usize, usize),
    source_shape: &crate::shape::SourceShape,
) -> Metrics {
    let mut isolated = 0;
    let mut near_edges = 0;
    let mut uniform = 0;
    let mut edge_total = 0.0;
    let mut edge_kept = 0.0;
    let mut error = 0.0;
    let mut silhouette_count = 0;
    let mut detail_total = 0;
    let mut preserved_detail_count = 0;
    let mut line_total = 0;
    let mut line_kept = 0;
    let mut corner_total = 0;
    let mut corner_kept = 0;
    for (i, c) in cells.iter().enumerate() {
        let color = out[i] as usize;
        let ns = neighbors(i, g);
        silhouette_count += usize::from(c.silhouette != 0);
        if c.details != 0 {
            detail_total += 1;
            preserved_detail_count += usize::from(c.details & (1 << color) != 0);
        }
        if q.colors.len() == 1 {
            continue;
        }
        for &(dx, dy) in &[(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            if let (Some(a), Some(b)) = (neighbor(i, dx, 0, g), neighbor(i, 0, dy, g)) {
                let contrast_a = q.distances[c.dominant as usize][cells[a].dominant as usize];
                let contrast_b = q.distances[c.dominant as usize][cells[b].dominant as usize];
                if contrast_a > 0.008 && contrast_b > 0.008 {
                    corner_total += 1;
                    corner_kept += usize::from(
                        q.distances[color][out[a] as usize] > contrast_a * 0.25
                            && q.distances[color][out[b] as usize] > contrast_b * 0.25
                            && q.distances[c.dominant as usize][color]
                                < contrast_a.min(contrast_b) * 0.25,
                    );
                }
            }
        }
        let mut has_match = false;
        for n in ns {
            if c.lines != 0 && n > i && cells[n].lines & c.lines != 0 {
                line_total += 1;
                line_kept += usize::from(out[n] == out[i] && c.lines & (1 << color) != 0);
            }
            if q.distances[color][out[n] as usize] < 0.004 {
                near_edges += 1;
                if out[i] == out[n] {
                    uniform += 1;
                    has_match = true;
                }
            }
        }
        isolated += usize::from(!has_match && cells.len() > 1);
        if matches!(c.class, Class::Edge | Class::Line) {
            let kept = directional_support(i, color, cells, g, q, false);
            let mut potential = if c.candidates & (1 << color) != 0 {
                kept
            } else {
                0.0
            };
            for k in labels(c.candidates & !(1 << color)) {
                potential = potential.max(directional_support(i, k, cells, g, q, false));
            }
            edge_total += potential as f64;
            edge_kept += kept as f64;
        }
        if c.samples.is_none() && c.dominant == out[i] {
            continue;
        }
        let x = i % g.width as usize;
        let y = i / g.width as usize;
        let area = ((x + 1) * w / g.width as usize - x * w / g.width as usize)
            * ((y + 1) * h / g.height as usize - y * h / g.height as usize);
        error += c
            .coverages()
            .map(|(k, v)| v as f64 * q.distances[k][color] as f64)
            .sum::<f64>()
            * area as f64;
    }
    let source_error = error / (w * h).max(1) as f64;
    let surface_uniformity = if near_edges == 0 {
        1.0
    } else {
        uniform as f64 / near_edges as f64
    };
    let edge_continuity = if edge_total < 1e-9 {
        1.0
    } else {
        (edge_kept / edge_total).min(1.0)
    };
    let isolation = isolated as f64 / out.len().max(1) as f64;
    let ratio = |kept: usize, total: usize| {
        if total == 0 {
            1.0
        } else {
            kept as f64 / total as f64
        }
    };
    let [
        silhouette_retention,
        source_lines,
        boundaries,
        source_details,
        line_width_retention,
    ] = source_shape.retention(out, q, g, w, h);
    let line_continuity_retention = source_lines * ratio(line_kept, line_total);
    let small_detail_retention = source_details * ratio(preserved_detail_count, detail_total);
    let corner_edge_consistency = boundaries * ratio(corner_kept, corner_total);
    let shape_score = [
        silhouette_retention,
        line_continuity_retention * line_width_retention,
        small_detail_retention,
        corner_edge_consistency,
    ]
    .into_iter()
    .zip(BUILDING.retention_weights)
    .map(|(value, weight)| value * weight)
    .sum::<f64>();
    // Periodic alignment is weak evidence if a shape family is mostly lost.
    let alignment_credit = (2.0
        * silhouette_retention
            .min(line_continuity_retention)
            .min(line_width_retention)
            .min(small_detail_retention)
            .min(corner_edge_consistency))
    .clamp(0.1, 1.0);
    // Constant cost per doubling, independent of source upscaling.
    let refinement = (g.width as f64).log2() * BUILDING.refinement_penalty;
    let score = alignment * alignment_credit * 2.0
        + surface_uniformity * 0.20
        + edge_continuity * 0.15
        + shape_score * BUILDING.candidate_weight
        - source_error.sqrt() * 3.0
        - isolation * 0.8
        - refinement;
    Metrics {
        surface_uniformity,
        edge_continuity,
        isolated_pixels: isolated,
        source_error,
        grid_alignment: alignment,
        silhouette_count,
        preserved_detail_count,
        silhouette_retention,
        line_continuity_retention,
        line_width_retention,
        small_detail_retention,
        corner_edge_consistency,
        shape_score,
        score,
    }
}
