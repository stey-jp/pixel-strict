mod background;
mod cell;
mod color;
pub mod ffi;
pub mod grid;
mod shape;

pub use background::Crop;
pub use cell::{Class, Metrics};
pub use grid::Grid;
use image::{ImageDecoder, ImageEncoder, ImageReader, RgbaImage};
use serde::{Deserialize, Serialize};
use std::{io::Cursor, time::Instant};

pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 16_777_216;
pub const MAX_CELLS: u64 = 262_144;
pub const MAX_PRESERVE_CELLS: u64 = 1_048_576;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OutputMode {
    #[default]
    Preserve,
    Logical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    pub output_mode: OutputMode,
    pub grid_width: Option<u32>,
    pub colors: Option<u8>,
    pub smoothing: u8,
    pub edge_protection: u8,
    pub shape_protection: u8,
    pub median: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub remove_background: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub trim: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            output_mode: OutputMode::Preserve,
            grid_width: None,
            colors: None,
            smoothing: 2,
            edge_protection: 2,
            shape_protection: 2,
            median: false,
            remove_background: false,
            trim: false,
        }
    }
}
impl Options {
    fn max_cells(&self) -> u64 {
        match self.output_mode {
            OutputMode::Preserve => MAX_PRESERVE_CELLS,
            OutputMode::Logical => MAX_CELLS,
        }
    }

    fn validate(&self, w: u32, h: u32) -> Result<Option<Grid>, String> {
        if !matches!(self.colors, None | Some(16 | 24 | 32)) {
            return Err("Colors must be Auto, 16, 24 or 32".into());
        }
        if !(1..=3).contains(&self.smoothing)
            || !(1..=3).contains(&self.edge_protection)
            || !(1..=3).contains(&self.shape_protection)
        {
            return Err("Strength must be 1, 2 or 3".into());
        }
        if let Some(n) = self.grid_width {
            if n == 0 || n > w {
                return Err(format!(
                    "Grid width must be between 1 and source width ({w})"
                ));
            }
            let g = match self.output_mode {
                OutputMode::Preserve => grid::preserve_from_width(w, h, n)?,
                OutputMode::Logical => grid::from_width(w, h, n),
            };
            if g.height > h || g.width as u64 * g.height as u64 > self.max_cells() {
                return Err(format!(
                    "Output exceeds {} cells; choose a smaller grid width",
                    self.max_cells()
                ));
            }
            return Ok(Some(g));
        }
        Ok(None)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidateReport {
    pub grid: Grid,
    pub metrics: Metrics,
}
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub source_width: u32,
    pub source_height: u32,
    /// Source-pixel bounds of a verified offset sprite, otherwise the full input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_region: Option<Crop>,
    pub grid: Grid,
    pub output_mode: OutputMode,
    pub output_width: u32,
    pub output_height: u32,
    /// Side length of each rendered square cell in output pixels (1 for Logical).
    pub cell_pitch: u32,
    /// Bounds within the selected grid, in whole cells.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<Crop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_pixels_removed: Option<usize>,
    pub palette: Vec<[u8; 4]>,
    /// FLAT, EDGE, DETAIL, UNKNOWN, LINE (old indices remain unchanged).
    pub classes: [usize; 5],
    pub silhouette_count: usize,
    pub preserved_detail_count: usize,
    pub line_continuity_score: f64,
    pub shape_score: f64,
    pub candidates: Vec<CandidateReport>,
    pub processing_ms: f64,
    pub options: Options,
}
pub struct Conversion {
    pub png: Vec<u8>,
    pub report: Report,
}

fn preprocess(image: &mut RgbaImage, median: bool) {
    for p in image.pixels_mut() {
        if p[3] < 128 {
            p.0 = [0, 0, 0, 0];
        } else {
            p[3] = 255;
        }
    }
    if !median {
        return;
    }
    // Delay each write until the last 3x3 window using that row has passed.
    let (w, h) = (image.width() as usize, image.height() as usize);
    let pixels = image.as_mut().as_chunks_mut::<4>().0;
    let mut previous = vec![[0u8; 4]; w];
    let mut filtered = previous.clone();
    for y in 0..h {
        let rows = &pixels[y.saturating_sub(1) * w..(y + 2).min(h) * w];
        for (x, dest) in filtered.iter_mut().enumerate() {
            // Median only within the same opacity class, preserving silhouette topology.
            *dest = pixels[y * w + x];
            if dest[3] == 0 {
                continue;
            }
            let mut values = [[0u8; 9]; 3];
            let mut count = 0;
            for row in rows.chunks_exact(w) {
                for p in &row[x.saturating_sub(1)..(x + 2).min(w)] {
                    if p[3] == 0 {
                        continue;
                    }
                    for c in 0..3 {
                        values[c][count] = p[c];
                    }
                    count += 1;
                }
            }
            for (c, v) in values.iter_mut().enumerate() {
                v[..count].sort_unstable();
                dest[c] = v[count / 2];
            }
        }
        if y > 0 {
            pixels[(y - 1) * w..y * w].copy_from_slice(&previous);
        }
        std::mem::swap(&mut filtered, &mut previous);
    }
    pixels[(h - 1) * w..].copy_from_slice(&previous);
}

pub fn convert(bytes: &[u8], options: &Options) -> Result<Conversion, String> {
    let start = Instant::now();
    if bytes.is_empty() || bytes.len() > MAX_INPUT_BYTES {
        return Err("Input must be between 1 byte and 64 MiB".into());
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    if !matches!(
        reader.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg | image::ImageFormat::WebP)
    ) {
        return Err("Supported formats: PNG, JPEG, WebP".into());
    }
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits.clone());
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("Invalid image: {e}"))?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w as u64 * h as u64 > MAX_PIXELS {
        return Err("Image limit: 8192 per side and 16 megapixels".into());
    }
    let manual_grid = options.validate(w, h)?;
    let mut grids = match manual_grid {
        Some(g) => vec![g],
        None => match options.output_mode {
            OutputMode::Preserve => grid::preserve_candidates(w, h),
            OutputMode::Logical => grid::candidates(w, h),
        },
    };
    grids.retain(|g| g.width as u64 * g.height as u64 <= options.max_cells());
    if grids.is_empty() {
        return Err("No valid grid candidates within the cell limit; try Logical output".into());
    }
    // Account for the decoded buffer as ImageReader::decode does.
    let mut decoded = limits
        .reserve(decoder.total_bytes())
        .and_then(|()| decoder.set_limits(limits))
        .and_then(|()| image::DynamicImage::from_decoder(decoder))
        .map_err(|e| format!("Decode failed: {e}"))?
        .into_rgba8();
    preprocess(&mut decoded, options.median);
    // The high contrast of a new alpha edge must not change Auto's choice.
    let auto_logical = manual_grid.is_none() && options.output_mode == OutputMode::Logical;
    let mut original = (auto_logical && options.remove_background)
        .then(|| color::quantize(&decoded, options.colors));
    let background_pixels_removed = options
        .remove_background
        .then(|| background::remove(&mut decoded));
    let mut source_region = None;
    if auto_logical
        && options.trim
        && let Some((area, grid)) = background::offset_sprite(&decoded)
    {
        original = None;
        decoded =
            image::imageops::crop_imm(&decoded, area.x, area.y, area.width, area.height).to_image();
        source_region = Some(area);
        grids = vec![grid];
    }
    let size = (decoded.width() as usize, decoded.height() as usize);
    let rerender = original.is_some() && background_pixels_removed.is_some_and(|n| n > 0);
    let q = original.unwrap_or_else(|| color::quantize(&decoded, options.colors));
    let masked = rerender.then_some(decoded);
    let (xp, yp) = grid::profiles(&q, size.0, size.1);
    let source_shape = shape::SourceShape::new(&q, size.0, size.1);
    let mut ranked: Vec<_> = grids
        .into_iter()
        .map(|g| (g, grid::alignment(g, &xp, &yp)))
        .collect();
    ranked.sort_unstable_by(|(a, x), (b, y)| y.total_cmp(x).then_with(|| b.width.cmp(&a.width)));
    // Keep the original resolution as a fallback when it missed the top eight.
    if let Some(&fine) = ranked
        .iter()
        .skip(8)
        .find(|(g, _)| g.width as usize == size.0)
    {
        ranked[8] = fine;
        ranked.truncate(9);
    } else {
        ranked.truncate(8);
    }
    let mut reports = Vec::with_capacity(ranked.len());
    let mut best: Option<(f64, Grid, Vec<u8>, [usize; 5])> = None;
    for (g, alignment) in ranked {
        let cells = cell::analyze(&q, size.0, size.1, g)?;
        let out = cell::decide(&cells, &q, g, options, size);
        let metrics = cell::evaluate(&cells, &out, &q, g, alignment, size, &source_shape);
        let score = metrics.score;
        if best.as_ref().is_none_or(|b| {
            score > b.0 + 1e-9 || ((score - b.0).abs() <= 1e-9 && g.width > b.1.width)
        }) {
            let mut classes = [0; 5];
            for c in &cells {
                classes[c.class as usize] += 1;
            }
            best = Some((score, g, out, classes));
        }
        reports.push(CandidateReport { grid: g, metrics });
    }
    reports.sort_by(|a, b| {
        b.metrics
            .score
            .total_cmp(&a.metrics.score)
            .then_with(|| b.grid.width.cmp(&a.grid.width))
    });
    let (_, grid, out, classes) = best.unwrap();
    let selected = &reports.iter().find(|r| r.grid == grid).unwrap().metrics;
    let silhouette_count = selected.silhouette_count;
    let preserved_detail_count = selected.preserved_detail_count;
    let line_continuity_score = selected.line_continuity_retention;
    let shape_score = selected.shape_score;
    let cell_pitch = match options.output_mode {
        OutputMode::Preserve => w / grid.width,
        OutputMode::Logical => 1,
    };
    drop(source_shape);
    // Reconstruct only the winning grid with the transparent palette.
    let (q, out) = if let Some(image) = masked {
        drop(q);
        let q = color::quantize(&image, options.colors);
        drop(image);
        let cells = cell::analyze(&q, size.0, size.1, grid)?;
        let out = cell::decide(&cells, &q, grid, options, size);
        (q, out)
    } else {
        (q, out)
    };
    drop(q.labels);
    drop(q.source_luma);
    let crop = if options.trim {
        Crop::bounds(grid, &out, &q.colors)
    } else {
        None
    };
    let area = crop.unwrap_or(Crop {
        x: 0,
        y: 0,
        width: grid.width,
        height: grid.height,
    });
    let output_width = area.width * cell_pitch;
    let output_height = area.height * cell_pitch;
    let pitch = cell_pitch as usize;
    let mut rgba = Vec::with_capacity(output_width as usize * output_height as usize);
    let mut used = [false; 32];
    for row in out
        .chunks_exact(grid.width as usize)
        .skip(area.y as usize)
        .take(area.height as usize)
    {
        let start = rgba.len();
        for &k in &row[area.x as usize..(area.x + area.width) as usize] {
            used[k as usize] = true;
            rgba.resize(rgba.len() + pitch, q.colors[k as usize]);
        }
        let end = rgba.len();
        for _ in 1..pitch {
            rgba.extend_from_within(start..end);
        }
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            rgba.as_flattened(),
            output_width,
            output_height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())?;
    let palette = q
        .colors
        .into_iter()
        .enumerate()
        .filter_map(|(i, c)| used[i].then_some(c))
        .collect();
    Ok(Conversion {
        png,
        report: Report {
            source_width: w,
            source_height: h,
            source_region,
            grid,
            output_mode: options.output_mode,
            output_width,
            output_height,
            cell_pitch,
            crop,
            background_pixels_removed,
            palette,
            classes,
            silhouette_count,
            preserved_detail_count,
            line_continuity_score,
            shape_score,
            candidates: reports,
            processing_ms: start.elapsed().as_secs_f64() * 1000.0,
            options: options.clone(),
        },
    })
}
