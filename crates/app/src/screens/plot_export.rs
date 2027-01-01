//! MON-12: exports a Run & Monitoring plot as an image (PNG) and its data series as a CSV file.
//! The CSV holds every stored point of the plotted series (not the decimated points drawn for a
//! long run), one row per iteration; the image is the plot's own area cropped from a screenshot.

use crate::screens::plot_series::ResidualSeries;
use crate::screens::post_processing::{crop_color_image, IMAGE_CAPTURE_TIMEOUT};
use run_control::force_coeffs::ForceCoeffSample;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The export buttons' labels.
pub const EXPORT_RESIDUALS_CSV_LABEL: ui_text::Text =
    ui_text::text!("plot_export.export_residuals_csv_label");
pub const EXPORT_RESIDUALS_IMAGE_LABEL: ui_text::Text =
    ui_text::text!("plot_export.export_residuals_image_label");
pub const EXPORT_COEFFS_CSV_LABEL: ui_text::Text =
    ui_text::text!("plot_export.export_coeffs_csv_label");
pub const EXPORT_COEFFS_IMAGE_LABEL: ui_text::Text =
    ui_text::text!("plot_export.export_coeffs_image_label");
pub const EXPORT_CONTINUITY_CSV_LABEL: ui_text::Text =
    ui_text::text!("plot_export.export_continuity_csv_label");
pub const EXPORT_CONTINUITY_IMAGE_LABEL: ui_text::Text =
    ui_text::text!("plot_export.export_continuity_image_label");
pub const EXPORT_FIELD_RANGE_CSV_LABEL: ui_text::Text =
    ui_text::text!("plot_export.export_field_range_csv_label");
pub const EXPORT_FIELD_RANGE_IMAGE_LABEL: ui_text::Text =
    ui_text::text!("plot_export.export_field_range_image_label");

const CAPTURE_FAILED: ui_text::Text = ui_text::text!("plot_export.capture_failed");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotKind {
    Residuals,
    ForceCoefficients,
    /// MON-07: the continuity errors.
    Continuity,
    /// MON-07: the bounded fields' minimum and maximum.
    FieldRange,
}

impl PlotKind {
    fn index(self) -> usize {
        match self {
            PlotKind::Residuals => 0,
            PlotKind::ForceCoefficients => 1,
            PlotKind::Continuity => 2,
            PlotKind::FieldRange => 3,
        }
    }

    /// The plot's name in messages and its default file name.
    pub fn name(self) -> &'static str {
        match self {
            PlotKind::Residuals => "residuals",
            PlotKind::ForceCoefficients => "force-coefficients",
            PlotKind::Continuity => "continuity-errors",
            PlotKind::FieldRange => "field-min-max",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotFormat {
    Csv,
    Image,
}

/// The CSV of the residual `fields` (every stored point): `iteration,<field>,...`, one row per
/// iteration any of them has; a cell is empty where a field has no value that iteration.
/// Returns the text and its row count (without the header).
pub fn residuals_csv(
    series: &ResidualSeries,
    fields: &[String],
    kind: crate::screens::plot_series::ResidualKind,
) -> (String, usize) {
    let mut iterations: Vec<u64> = fields
        .iter()
        .flat_map(|f| series.full_kind(kind, f).iter().map(|p| p[0] as u64))
        .collect();
    iterations.sort_unstable();
    iterations.dedup();
    // not-ui-text: CSV header
    let mut text = format!("iteration,{}\n", fields.join(","));
    for &iteration in &iterations {
        text.push_str(&iteration.to_string());
        for field in fields {
            text.push(',');
            let points = series.full_kind(kind, field);
            // Series are in iteration order, so a binary search finds the point.
            if let Ok(at) = points.binary_search_by(|p| (p[0] as u64).cmp(&iteration)) {
                text.push_str(&format!("{:e}", points[at][1]));
            }
        }
        text.push('\n');
    }
    (text, iterations.len())
}

/// MON-07: the CSV of log quantities `names` (`time,<name>,...`): one row per time any of them
/// has a value at, an empty cell where one has none. Returns the text and the row count.
pub fn quantities_csv(
    series: &std::collections::BTreeMap<String, Vec<[f64; 2]>>,
    names: &[String],
) -> (String, usize) {
    let mut rows: std::collections::BTreeMap<u64, (f64, Vec<Option<f64>>)> = Default::default();
    for (column, name) in names.iter().enumerate() {
        for point in series.get(name).map_or(&[][..], Vec::as_slice) {
            let row = rows
                .entry(point[0].to_bits())
                .or_insert_with(|| (point[0], vec![None; names.len()]));
            row.1[column] = Some(point[1]);
        }
    }
    // not-ui-text: CSV header
    let mut text = format!("time,{}\n", names.join(","));
    for (time, values) in rows.values() {
        text.push_str(&format!("{time}"));
        for value in values {
            text.push(',');
            if let Some(v) = value {
                text.push_str(&format!("{v:e}"));
            }
        }
        text.push('\n');
    }
    (text, rows.len())
}

/// The CSV of the force coefficients: `iteration,Cl,Cd,Cm` and one row per sample.
pub fn force_coeffs_csv(samples: &[ForceCoeffSample]) -> (String, usize) {
    // not-ui-text: CSV header
    let mut text = "iteration,Cl,Cd,Cm\n".to_string();
    for s in samples {
        text.push_str(&format!(
            "{},{:e},{:e},{:e}\n",
            s.iteration, s.cl, s.cd, s.cm
        ));
    }
    (text, samples.len())
}

/// What the plot export buttons have asked for, where the plots are, and the result.
#[derive(Default)]
pub struct PlotExporter {
    /// Set by a button; taken by the window, which asks where to save.
    pub request: Option<(PlotKind, PlotFormat)>,
    rects: [Option<egui::Rect>; 4],
    pending: Option<(PathBuf, PlotKind, Instant)>,
    /// The last export's result, shown under the plots.
    pub note: Option<Result<String, String>>,
    /// MIL-03 / MIL-07: the identity and marking every export carries; set before an export.
    pub stamp: crate::export_stamp::ExportStamp,
}

impl PlotExporter {
    /// Where `kind`'s plot was drawn this frame.
    pub fn record_rect(&mut self, kind: PlotKind, rect: egui::Rect) {
        self.rects[kind.index()] = Some(rect);
    }

    fn name(path: &Path) -> String {
        path.file_name().map_or_else(
            || ui_text::tr!("plot_export.the_file").to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    }

    /// Writes `text` (`rows` data rows) to `path` and sets the note.
    pub fn write_csv(&mut self, kind: PlotKind, path: &Path, text: &str, rows: usize) {
        let name = Self::name(path);
        self.note = Some(
            project_store::atomic_write::atomic_write(path, self.stamp.csv(text).as_bytes())
                .map(|()| {
                    ui_text::tr!(
                        "plot_export.exported_rows_of_the_plot_to",
                        rows = rows,
                        kind = kind.name(),
                        name = name
                    )
                })
                .map_err(|e| {
                    ui_text::tr!(
                        "plot_export.could_not_write_choose_a_folder",
                        name = name,
                        kind = e.kind()
                    )
                }),
        );
        self.log(&self.note);
    }

    /// Remembers where the PNG goes and asks the renderer for a screenshot.
    pub fn begin_image(
        &mut self,
        ctx: &egui::Context,
        kind: PlotKind,
        path: PathBuf,
        now: Instant,
    ) {
        self.pending = Some((path, kind, now));
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
        ctx.request_repaint();
    }

    /// Finishes a pending image export once the screenshot arrives (or times out).
    pub fn poll_image(&mut self, ctx: &egui::Context, now: Instant) {
        let Some((path, kind, asked)) = self.pending.clone() else {
            return;
        };
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        match shot {
            Some(image) => {
                self.pending = None;
                self.write_image(kind, &path, &image, ctx.pixels_per_point());
            }
            None if now.duration_since(asked) >= IMAGE_CAPTURE_TIMEOUT => {
                self.pending = None;
                self.note = Some(Err(CAPTURE_FAILED.to_string()));
                self.log(&self.note);
            }
            None => ctx.request_repaint_after(Duration::from_millis(100)),
        }
    }

    /// Crops `screenshot` to `kind`'s plot and writes it to `path` as a PNG.
    pub fn write_image(
        &mut self,
        kind: PlotKind,
        path: &Path,
        screenshot: &egui::ColorImage,
        scale: f32,
    ) {
        let name = Self::name(path);
        self.note = Some(match self.rects[kind.index()] {
            None => Err(CAPTURE_FAILED.to_string()),
            Some(r) => {
                let crop = crop_color_image(
                    screenshot,
                    [
                        r.min.x * scale,
                        r.min.y * scale,
                        r.max.x * scale,
                        r.max.y * scale,
                    ],
                );
                if crop.size[0] == 0 || crop.size[1] == 0 {
                    Err(CAPTURE_FAILED.to_string())
                } else {
                    self.stamp
                        .png(&crop)
                        .and_then(|bytes| {
                            project_store::atomic_write::atomic_write(path, &bytes)
                                .map_err(|e| e.kind().to_string())
                        })
                        .map(|()| {
                            ui_text::tr!(
                                "plot_export.exported_the_plot_to",
                                kind = kind.name(),
                                name = name
                            )
                        })
                        .map_err(|e| {
                            ui_text::tr!(
                                "plot_export.could_not_write_choose_a_folder_2",
                                name = name,
                                e = e
                            )
                        })
                }
            }
        });
        self.log(&self.note);
    }

    fn log(&self, note: &Option<Result<String, String>>) {
        match note {
            Some(Ok(text)) => tracing::info!("{text}"),
            Some(Err(text)) => tracing::warn!("{text}"),
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::plot_series::ResidualKind;
    use run_control::residual::ResidualSample;

    fn samples() -> Vec<ResidualSample> {
        // p is solved every iteration, k only from iteration 3.
        (1..=5)
            .map(|i| {
                let mut fields = std::collections::BTreeMap::new();
                fields.insert("p".to_string(), 1.0 / f64::from(i));
                if i >= 3 {
                    fields.insert("k".to_string(), 1e-5 * f64::from(i));
                }
                ResidualSample {
                    iteration: i,
                    fields,
                    ..Default::default()
                }
            })
            .collect()
    }

    #[test]
    fn residual_csv_has_one_row_per_iteration_with_every_stored_point() {
        let mut series = ResidualSeries::default();
        series.sync(&samples());
        let (text, rows) = residuals_csv(
            &series,
            &["p".to_string(), "k".to_string()],
            ResidualKind::Initial,
        );
        assert_eq!(rows, 5);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[0], "iteration,p,k");
        // Empty where k has no value, exact values where it has.
        assert_eq!(lines[1], "1,1e0,");
        assert_eq!(lines[3], "3,3.333333333333333e-1,3.0000000000000004e-5");
        // Round trip: the CSV's numbers are the series' numbers exactly.
        let p3: f64 = lines[3].split(',').nth(1).unwrap().parse().unwrap();
        assert_eq!(p3, 1.0 / 3.0);
    }

    #[test]
    fn residual_csv_of_one_series_matches_its_point_count_even_when_the_plot_is_decimated() {
        let many: Vec<ResidualSample> = (1..=5000)
            .map(|i| ResidualSample {
                iteration: i,
                fields: [("p".to_string(), 1.0 / f64::from(i))].into(),
                ..Default::default()
            })
            .collect();
        let mut series = ResidualSeries::default();
        series.sync(&many);
        assert!(series.plotted("p").len() < 5000, "the plot is decimated");
        let (text, rows) = residuals_csv(&series, &["p".to_string()], ResidualKind::Initial);
        assert_eq!(rows, 5000);
        assert_eq!(text.lines().count(), 5001);
    }

    #[test]
    fn quantities_csv_joins_series_on_time_with_exact_values() {
        let mut series = std::collections::BTreeMap::new();
        series.insert("min k".to_string(), vec![[3.0, -1e-5], [4.0, -2.5e-5]]);
        series.insert("max k".to_string(), vec![[4.0, 2.0]]);
        let names = ["min k".to_string(), "max k".to_string()];
        let (text, rows) = quantities_csv(&series, &names);
        assert_eq!(rows, 2);
        assert_eq!(text, "time,min k,max k\n3,-1e-5,\n4,-2.5e-5,2e0\n");
    }

    #[test]
    fn force_coefficient_csv_has_a_row_per_sample() {
        let samples = [
            ForceCoeffSample {
                iteration: 10,
                time: 10.0,
                cl: 0.5,
                cd: 0.02,
                cm: -0.1,
            },
            ForceCoeffSample {
                iteration: 20,
                time: 20.0,
                cl: 0.6,
                cd: 0.021,
                cm: -0.11,
            },
        ];
        let (text, rows) = force_coeffs_csv(&samples);
        assert_eq!(rows, 2);
        assert_eq!(
            text,
            "iteration,Cl,Cd,Cm\n10,5e-1,2e-2,-1e-1\n20,6e-1,2.1e-2,-1.1e-1\n"
        );
    }

    /// MIL-03 / MIL-07: a plot's CSV and PNG carry the stamp; with none set they are as before.
    #[test]
    fn test_mil_07_plot_exports_carry_the_stamp() {
        use project_store::marking::{Distribution, HandlingMarking};
        let dir = std::env::temp_dir().join(format!("orion-plot-stamp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut exporter = PlotExporter::default();
        exporter.record_rect(
            PlotKind::Residuals,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(300.0, 100.0)),
        );
        let screenshot = egui::ColorImage::new([320, 120], egui::Color32::from_rgb(10, 20, 30));
        let plain = dir.join("plain.csv");
        exporter.write_csv(PlotKind::Residuals, &plain, "time,Ux\n1,0.5\n", 1);
        assert_eq!(std::fs::read_to_string(&plain).unwrap(), "time,Ux\n1,0.5\n");
        exporter.stamp = crate::export_stamp::ExportStamp::new(
            Some(post_processing::provenance::ConfigIdentity {
                orion_version: "0.1.0".into(),
                build_id: "abc123".into(),
                openfoam: Some("OpenFOAM v2406".into()),
                wsl_distribution: Some("Ubuntu".into()),
                inputs_sha256: Ok("cd".repeat(32)),
            }),
            HandlingMarking {
                distribution: Some(Distribution::A),
                ..Default::default()
            },
        );
        let marked = dir.join("marked.csv");
        exporter.write_csv(PlotKind::Residuals, &marked, "time,Ux\n1,0.5\n", 1);
        let text = std::fs::read_to_string(&marked).unwrap();
        assert!(text.starts_with("# DISTRIBUTION STATEMENT A."), "{text}");
        assert!(text.contains(&"cd".repeat(32)) && text.ends_with("time,Ux\n1,0.5\n"));
        let image = dir.join("marked.png");
        exporter.write_image(PlotKind::Residuals, &image, &screenshot, 1.0);
        let reader = png::Decoder::new(std::io::BufReader::new(
            std::fs::File::open(&image).unwrap(),
        ))
        .read_info()
        .unwrap();
        let keys: Vec<_> = reader
            .info()
            .utf8_text
            .iter()
            .map(|c| c.keyword.clone())
            .collect();
        assert!(keys.contains(&crate::export_stamp::PNG_IDENTITY_KEY.to_string()));
        assert!(keys.contains(&crate::export_stamp::PNG_MARKING_KEY.to_string()));
        assert!(reader.info().height > 100, "the banner strip is missing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_is_the_plot_area_cropped_from_the_screenshot() {
        let dir = std::env::temp_dir().join(format!("orion-plot-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut exporter = PlotExporter::default();
        exporter.record_rect(
            PlotKind::Residuals,
            egui::Rect::from_min_max(egui::pos2(10.0, 20.0), egui::pos2(110.0, 70.0)),
        );
        let screenshot = egui::ColorImage::new([200, 100], egui::Color32::from_rgb(10, 20, 30));
        let path = dir.join("r.png");
        exporter.write_image(PlotKind::Residuals, &path, &screenshot, 1.0);
        assert_eq!(
            exporter.note,
            Some(Ok("Exported the residuals plot to r.png.".to_string()))
        );
        let decoder =
            png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
        let reader = decoder.read_info().unwrap();
        assert_eq!((reader.info().width, reader.info().height), (100, 50));
        // A plot that was never drawn says what to do.
        exporter.write_image(
            PlotKind::ForceCoefficients,
            &dir.join("c.png"),
            &screenshot,
            1.0,
        );
        assert!(
            matches!(&exporter.note, Some(Err(e)) if e.starts_with("Could not capture the plot."))
        );
        assert!(!dir.join("c.png").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
