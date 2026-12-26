use std::{fs, process::Command, time::SystemTime};

#[test]
fn cli_output_modes_reports_and_errors() {
    let binary = env!("CARGO_BIN_EXE_pixelstrict");
    let input =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../samples/house-pseudo.png");
    let temp = std::env::temp_dir().join(format!(
        "pixelstrict-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&temp).unwrap();
    let help = Command::new(binary).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("--output preserve|logical"));
    assert!(String::from_utf8_lossy(&help.stdout).contains("--shape 1|2|3"));
    for (mode, dimension) in [("default", 192), ("preserve", 192), ("logical", 32)] {
        let output = temp.join(format!("{mode}.png"));
        let report = temp.join(format!("{mode}.json"));
        let mut cmd = Command::new(binary);
        cmd.arg(&input)
            .arg(&output)
            .args([
                "--grid",
                "32",
                "--colors",
                "24",
                "--smoothing",
                "3",
                "--edge",
                "2",
                "--median",
                "--shape",
                "3",
                "--report",
            ])
            .arg(&report);
        if mode != "default" {
            cmd.args(["--output", mode]);
        }
        let result = cmd.output().unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            image::image_dimensions(&output).unwrap(),
            (dimension, dimension)
        );
        let json: serde_json::Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
        assert_eq!(
            json["output_mode"],
            if mode == "logical" {
                "logical"
            } else {
                "preserve"
            }
        );
        assert_eq!(json["output_width"], dimension);
        assert_eq!(json["options"]["shape_protection"], 3);
        assert_eq!(json["classes"].as_array().unwrap().len(), 5);
        assert!(json["silhouette_count"].as_u64().unwrap() > 0);
        assert!((0.0..=1.0).contains(&json["shape_score"].as_f64().unwrap()));
        for candidate in json["candidates"].as_array().unwrap() {
            assert!(
                (0.0..=1.0).contains(
                    &candidate["metrics"]["line_width_retention"]
                        .as_f64()
                        .unwrap()
                )
            );
        }
        assert_eq!(json["output_height"], dimension);
        assert_eq!(json["grid"]["width"], 32);
        assert_eq!(json["cell_pitch"], if mode == "logical" { 1 } else { 6 });
        let original = fs::read(&output).unwrap();
        let duplicate = cmd.output().unwrap();
        assert!(!duplicate.status.success());
        assert!(String::from_utf8_lossy(&duplicate.stderr).contains("already exists"));
        assert_eq!(fs::read(output).unwrap(), original);
    }
    let output = temp.join("invalid.png");
    for args in [
        vec!["--output", "invalid"],
        vec!["--output"],
        vec!["--report", "--median"],
        vec!["--shape", "0"],
        vec!["--shape", "4"],
        vec!["--shape"],
        vec!["--grid", "31", "--output", "preserve"],
    ] {
        let result = Command::new(binary)
            .current_dir(&temp)
            .arg(&input)
            .arg(&output)
            .args(args)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!output.exists());
        assert!(!temp.join("--median").exists());
    }
    // Both spellings name the same new file; reject before creating either.
    let output = temp.join("alias.png");
    let report = temp.join(".").join("alias.png");
    let result = Command::new(binary)
        .arg(&input)
        .arg(&output)
        .arg("--report")
        .arg(&report)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("different files"));
    assert!(!output.exists());

    // A missing parent is rejected before output, and an OS-level create
    // failure after reserving the PNG must roll it back too.
    let invalid_name = if cfg!(windows) {
        "invalid?.json".to_owned()
    } else {
        "x".repeat(512)
    };
    for report in [temp.join("missing/report.json"), temp.join(invalid_name)] {
        let result = Command::new(binary)
            .arg(&input)
            .arg(&output)
            .args(["--grid", "32", "--report"])
            .arg(&report)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(
            !output.exists(),
            "PNG left after report failure: {report:?}"
        );
        assert!(!report.exists());
    }
    fs::remove_dir_all(temp).unwrap();
}
