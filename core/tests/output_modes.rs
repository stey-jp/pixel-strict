mod common;
use common::*;
use image::{Rgba, RgbaImage};
use pixelstrict_core::{Grid, Options, OutputMode, convert, grid};

#[test]
fn preserve_defaults_and_json_modes() {
    for json in ["{}", r#"{"grid_width":32,"median":false}"#] {
        let options: Options = serde_json::from_str(json).unwrap();
        assert_eq!(options.output_mode, OutputMode::Preserve);
        assert_eq!(
            serde_json::to_value(options).unwrap()["output_mode"],
            "preserve"
        );
    }
    for mode in ["preserve", "logical"] {
        let options: Options =
            serde_json::from_value(serde_json::json!({"output_mode": mode})).unwrap();
        assert_eq!(serde_json::to_value(options).unwrap()["output_mode"], mode);
    }
    assert!(serde_json::from_str::<Options>(r#"{"output_mode":"resize"}"#).is_err());
}

#[test]
fn matte_removal_respects_closed_shapes_and_trims_in_whole_cells() {
    let source = RgbaImage::from_fn(30, 24, |x, y| {
        let (i, j) = (x / 3, y / 3);
        if (2..7).contains(&i) && (1..6).contains(&j) && (i, j) != (4, 3) {
            Rgba([18, 60, 100, 255])
        } else {
            Rgba([255 - (x % 9) as u8, 255, 255, 255])
        }
    });
    let bytes = encode(&source);
    let options = Options {
        grid_width: Some(10),
        remove_background: true,
        colors: Some(16),
        ..Options::default()
    };
    let full = convert(&bytes, &options).unwrap();
    assert_eq!(
        full.report.background_pixels_removed,
        Some(30 * 24 - 15 * 15)
    );
    let image = decoded(&full.png);
    assert_eq!(image.dimensions(), (30, 24));
    assert_eq!(image.get_pixel(0, 0).0, [0; 4]);
    assert_eq!(image.get_pixel(12, 9)[3], 255);
    for (output_mode, pitch) in [(OutputMode::Preserve, 3), (OutputMode::Logical, 1)] {
        let result = convert(
            &bytes,
            &Options {
                output_mode,
                trim: true,
                ..options
            },
        )
        .unwrap();
        let crop = result.report.crop.unwrap();
        assert_eq!((crop.x, crop.y, crop.width, crop.height), (2, 1, 5, 5));
        assert_eq!(result.report.cell_pitch, pitch);
        let trimmed = decoded(&result.png);
        assert_eq!(trimmed.dimensions(), (5 * pitch, 5 * pitch));
        assert!(trimmed.pixels().all(|p| p[3] == 255));
        assert!(trimmed.get_pixel(2 * pitch, 2 * pitch)[0] > 230);
        assert!(result.report.palette.iter().all(|p| p[3] == 255));
    }
    let trimmed = convert(
        &full.png,
        &Options {
            grid_width: Some(10),
            trim: true,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(decoded(&trimmed.png).dimensions(), (15, 15));
    assert_eq!(trimmed.report.background_pixels_removed, None);
}

#[test]
fn auto_logical_uses_the_original_grid_before_removing_the_matte() {
    for input in [
        include_bytes!("../../samples/shape/interrupted-stroke-input.png").as_slice(),
        include_bytes!("../../samples/shape/straight-facade-input.png").as_slice(),
    ] {
        let settings = Options {
            output_mode: OutputMode::Logical,
            ..Options::default()
        };
        let original = convert(input, &settings).unwrap();
        let cutout = Options {
            remove_background: true,
            trim: true,
            ..settings
        };
        let result = convert(input, &cutout).unwrap();
        assert_eq!(result.report.grid, original.report.grid);
        assert_eq!(result.report.cell_pitch, 1);
        assert!(result.report.background_pixels_removed.unwrap() > 0);
        let manual = convert(
            input,
            &Options {
                grid_width: Some(original.report.grid.width),
                ..cutout
            },
        )
        .unwrap();
        assert_eq!(result.png, manual.png);
    }
}

#[test]
fn auto_logical_recovers_exact_dots_with_uneven_margins() {
    let ink = Rgba([20, 40, 110, 255]);
    let sprite = RgbaImage::from_fn(13, 9, |x, y| {
        if x == 6 || y == 4 || (x == 7 && y == 3) {
            ink
        } else {
            Rgba([0; 4])
        }
    });
    for pitch in [2, 3, 4, 6, 9] {
        for transparent in [false, true] {
            let bg = if transparent {
                Rgba([0; 4])
            } else {
                Rgba([255; 4])
            };
            let source = RgbaImage::from_fn(13 * pitch + 14, 9 * pitch + 10, |x, y| {
                if (5..5 + 13 * pitch).contains(&x)
                    && (7..7 + 9 * pitch).contains(&y)
                    && sprite.get_pixel((x - 5) / pitch, (y - 7) / pitch) == &ink
                {
                    ink
                } else {
                    bg
                }
            });
            let result = convert(
                &encode(&source),
                &Options {
                    output_mode: OutputMode::Logical,
                    remove_background: !transparent,
                    trim: true,
                    ..Options::default()
                },
            )
            .unwrap();
            assert_eq!(
                decoded(&result.png),
                sprite,
                "pitch={pitch}, transparent={transparent}"
            );
            let region = result.report.source_region.unwrap();
            assert_eq!(
                (region.x, region.y, region.width, region.height),
                (5, 7, 13 * pitch, 9 * pitch)
            );
        }
    }
}

#[test]
fn ambiguous_mattes_and_blank_images_are_preserved() {
    for source in [
        RgbaImage::from_pixel(8, 6, Rgba([255; 4])),
        RgbaImage::new(8, 6),
        RgbaImage::from_fn(8, 6, |x, _| Rgba([if x < 4 { 0 } else { 255 }, 0, 0, 255])),
    ] {
        let result = convert(
            &encode(&source),
            &Options {
                grid_width: Some(8),
                remove_background: true,
                trim: true,
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(result.report.background_pixels_removed, Some(0));
        assert_eq!(decoded(&result.png), source);
    }
}

#[test]
fn preserve_paints_uniform_rectangles_without_new_colors_or_alpha() {
    for (width, height, pitch) in [
        (1254, 1254, 3),
        (1254, 1254, 2),
        (66, 44, 11),
        (36, 24, 6),
        (23, 17, 1),
    ] {
        let colors = [
            [40, 72, 120, 255],
            [200, 120, 40, 128],
            [111, 222, 77, 127],
            [6, 250, 10, 0],
        ];
        let source = RgbaImage::from_fn(width, height, |x, y| {
            Rgba(colors[((x / pitch + 3 * (y / pitch)) % 4) as usize])
        });
        let bytes = encode(&source);
        let options = Options {
            grid_width: Some(width / pitch),
            ..Options::default()
        };
        let result = convert(&bytes, &options).unwrap();
        let output = decoded(&result.png);
        assert_eq!(output.dimensions(), source.dimensions());
        assert_eq!(
            (result.report.output_width, result.report.output_height),
            (width, height)
        );
        assert_eq!(result.report.cell_pitch, pitch);
        assert_eq!(result.report.output_mode, OutputMode::Preserve);
        assert_eq!(
            result.report.grid,
            Grid {
                width: width / pitch,
                height: height / pitch
            }
        );

        // Same cell decisions, with a single output pixel per cell in legacy mode.
        // P=2 exceeds the legacy limit, so compare against the already-decided palette
        // and rectangles there; all other cases also compare every cell to Logical.
        let logical = if result.report.grid.width as u64 * result.report.grid.height as u64
            <= pixelstrict_core::MAX_CELLS
        {
            let legacy = convert(
                &bytes,
                &Options {
                    output_mode: OutputMode::Logical,
                    ..options
                },
            )
            .unwrap();
            assert_eq!(legacy.report.cell_pitch, 1);
            assert_eq!(
                (legacy.report.output_width, legacy.report.output_height),
                (width / pitch, height / pitch)
            );
            Some(decoded(&legacy.png))
        } else {
            None
        };
        for cy in 0..height / pitch {
            for cx in 0..width / pitch {
                let color = output.get_pixel(cx * pitch, cy * pitch);
                assert!(result.report.palette.contains(&color.0));
                if let Some(ref logical) = logical {
                    assert_eq!(color, logical.get_pixel(cx, cy));
                }
                for y in cy * pitch..(cy + 1) * pitch {
                    for x in cx * pitch..(cx + 1) * pitch {
                        assert_eq!(output.get_pixel(x, y), color);
                    }
                }
            }
        }
        assert!(output.pixels().any(|p| p[3] == 0));
        assert!(output.pixels().any(|p| p[3] == 255));
        assert!(output.pixels().all(|p| p[3] == 255 || p.0 == [0, 0, 0, 0]));
    }
}

#[test]
fn preserve_candidates_are_exact_gcd_divisors_without_pitch_cap() {
    for (width, height) in [(1254, 1254), (1254, 836), (197, 199), (1, 33)] {
        let candidates = grid::preserve_candidates(width, height);
        let expected: Vec<_> = (1..=width.min(height))
            .filter(|p| width.is_multiple_of(*p) && height.is_multiple_of(*p))
            .map(|p| Grid {
                width: width / p,
                height: height / p,
            })
            .collect();
        assert_eq!(candidates, expected);
    }
    for pitch in [2, 3, 6, 11, 209, 1254] {
        assert_eq!(
            grid::preserve_from_width(1254, 1254, 1254 / pitch).unwrap(),
            Grid {
                width: 1254 / pitch,
                height: 1254 / pitch
            }
        );
    }
    assert!(grid::preserve_from_width(1254, 1254, 314).is_err());
}

#[test]
fn preserve_manual_rejects_non_divisible_axes_and_respects_mode_limits() {
    for (w, h, columns) in [(1254, 1254, 314), (24, 25, 8)] {
        let bytes = encode(&RgbaImage::from_pixel(w, h, Rgba([40, 80, 120, 255])));
        let options = Options {
            grid_width: Some(columns),
            ..Options::default()
        };
        let error = convert(&bytes, &options).err().unwrap();
        assert!(
            error.contains("Preserve output requires equal integer square cells"),
            "{error}"
        );
        assert!(
            convert(
                &bytes,
                &Options {
                    output_mode: OutputMode::Logical,
                    ..options
                }
            )
            .is_ok()
        );
    }
    for (mode, size, limit) in [
        (OutputMode::Preserve, 1025, "1048576"),
        (OutputMode::Logical, 513, "262144"),
    ] {
        let bytes = encode(&RgbaImage::from_pixel(size, size, Rgba([40, 80, 120, 255])));
        let error = convert(
            &bytes,
            &Options {
                output_mode: mode,
                grid_width: Some(size),
                ..Options::default()
            },
        )
        .err()
        .unwrap();
        assert!(error.contains(limit), "{error}");
    }
}

#[test]
fn auto_preserve_selects_only_equal_integer_square_cells() {
    let source = noisy(&house(), 6);
    for (w, h) in [(197, 197), (1254, 1254), (126, 84), (197, 199)] {
        let input = image::imageops::resize(&source, w, h, image::imageops::FilterType::Nearest);
        let result = convert(&encode(&input), &Options::default()).unwrap();
        assert_eq!(decoded(&result.png).dimensions(), (w, h));
        for candidate in &result.report.candidates {
            let g = candidate.grid;
            assert!(w.is_multiple_of(g.width));
            let pitch = w / g.width;
            assert!(h.is_multiple_of(pitch));
            assert_eq!(h / pitch, g.height);
            assert!(g.width as u64 * g.height as u64 <= pixelstrict_core::MAX_PRESERVE_CELLS);
        }
        assert_eq!(result.report.grid.width * result.report.cell_pitch, w);
        assert_eq!(result.report.grid.height * result.report.cell_pitch, h);
    }
    for pitch in [3, 4, 6, 8] {
        let input = noisy(&house(), pitch);
        let result = convert(&encode(&input), &Options::default()).unwrap();
        assert_eq!(
            result.report.grid,
            Grid {
                width: 32,
                height: 32
            }
        );
        assert_eq!(result.report.cell_pitch, pitch);
    }
    // Coprime dimensions have only P=1, which can exceed the bounded cell count.
    let input = RgbaImage::from_pixel(1025, 1026, Rgba([0, 0, 0, 255]));
    assert!(
        convert(&encode(&input), &Options::default())
            .err()
            .unwrap()
            .contains("No valid grid candidates")
    );
}

#[test]
fn logical_pngs_match_existing_regression_samples_byte_for_byte() {
    let bytes = include_bytes!("../../samples/house-pseudo.png");
    let reference = decoded(include_bytes!("../../samples/house-reference.png"));
    for (width, colors, smoothing, png) in [
        (
            None,
            None,
            2,
            include_bytes!("../../samples/house-auto.png").as_slice(),
        ),
        (
            Some(32),
            Some(32),
            1,
            include_bytes!("../../samples/house-surface-weak.png").as_slice(),
        ),
        (
            Some(32),
            Some(32),
            3,
            include_bytes!("../../samples/house-surface-strong.png").as_slice(),
        ),
    ] {
        let result = convert(
            bytes,
            &Options {
                output_mode: OutputMode::Logical,
                grid_width: width,
                colors,
                smoothing,
                ..Options::default()
            },
        )
        .unwrap();
        assert_eq!(result.png, png);
        // Shape improvements intentionally update the PNG goldens, but must
        // remain close to the independent known-grid reference as well.
        let image = decoded(&result.png);
        let error: u64 = image
            .pixels()
            .zip(reference.pixels())
            .map(|(a, b)| (0..3).map(|c| a[c].abs_diff(b[c]) as u64).sum::<u64>())
            .sum();
        assert!(error as f64 / (32.0 * 32.0 * 3.0) < 3.5);
        assert_eq!(
            (result.report.output_width, result.report.output_height),
            (32, 32)
        );
    }
}

#[test]
fn ffi_old_json_defaults_to_preserve_and_returns_additive_report_fields() {
    use pixelstrict_core::ffi::*;
    let bytes = encode(&noisy(&house(), 3));
    let settings = br#"{"grid_width":32}"#;
    unsafe {
        let result = ps_convert(
            bytes.as_ptr(),
            bytes.len(),
            settings.as_ptr(),
            settings.len(),
        );
        let json = std::slice::from_raw_parts(ps_result_json(result), ps_result_json_len(result));
        let report: serde_json::Value = serde_json::from_slice(json).unwrap();
        assert_eq!(report["output_mode"], "preserve");
        assert_eq!(report["output_width"], 96);
        assert_eq!(report["output_height"], 96);
        assert_eq!(report["cell_pitch"], 3);
        assert_eq!(report["grid"]["width"], 32);
        assert_eq!(report["options"]["shape_protection"], 2);
        assert_eq!(report["classes"].as_array().unwrap().len(), 5);
        assert!(report["silhouette_count"].as_u64().unwrap() > 0);
        assert!((0.0..=1.0).contains(&report["shape_score"].as_f64().unwrap()));
        let png = std::slice::from_raw_parts(ps_result_png(result), ps_result_png_len(result));
        assert_eq!(decoded(png).dimensions(), (96, 96));
        ps_result_free(result);
    }
}
