//! MIL-03 / MIL-07: what every exported plot image and data table carries — the identity of the
//! configuration that made it (ORION version and build, OpenFOAM, WSL2 distribution, SHA-256 of
//! the case inputs) and the project's handling marking (distribution statement, export-control
//! notice, CUI banner).
//!
//! CSV tables get `# ` comment lines at the top (and the CUI banner at the bottom). PNG images
//! get a text strip under the picture with the same lines, and the identity and marking again
//! as PNG text chunks, so a script can read them without reading pixels.

use post_processing::provenance::ConfigIdentity;
use project_store::marking::HandlingMarking;
use std::path::Path;

/// The identity and marking to put on one export. `Default` stamps nothing (no case open, no
/// marking), so a screen that was never given a case writes its file unchanged.
#[derive(Clone, Debug, Default)]
pub struct ExportStamp {
    /// The configuration that made the export; `None` when there is no case.
    pub identity: Option<ConfigIdentity>,
    /// The project's marking; empty when none is set.
    pub marking: HandlingMarking,
}

/// PNG text-chunk keywords.
pub const PNG_IDENTITY_KEY: &str = "ORION-identity";
pub const PNG_MARKING_KEY: &str = "ORION-marking";
/// CGNS `Descriptor_t` node names (INT-10).
// not-ui-text: CGNS node names
pub const CGNS_MARKING_NODE: &str = "Marking";
// not-ui-text: CGNS node names
pub const CGNS_IDENTITY_NODE: &str = "Identity";
pub const CGNS_IDENTITY_JSON_NODE: &str = "IdentityJson";

const BANNER_PX: f32 = 13.0;
const BANNER_PAD: usize = 6;

impl ExportStamp {
    pub fn new(identity: Option<ConfigIdentity>, marking: HandlingMarking) -> Self {
        Self { identity, marking }
    }

    /// True when the stamp would add nothing.
    pub fn is_empty(&self) -> bool {
        self.identity.is_none() && self.marking.is_empty()
    }

    /// `text` (a CSV table) with the identity lines under the top marking, as `# ` comments.
    /// Unchanged by an empty stamp.
    pub fn csv(&self, text: &str) -> String {
        let mut body = String::new();
        if let Some(identity) = &self.identity {
            for line in identity.lines() {
                body.push_str("# ");
                body.push_str(&line);
                body.push('\n');
            }
        }
        body.push_str(text);
        self.marking.mark_text(&body, "# ")
    }

    /// `text` (a VTK XML file) with the marking and identity as an XML comment under the
    /// `<?xml ...?>` line. Unchanged by an empty stamp.
    pub fn vtu(&self, text: String) -> String {
        let lines = self.banner_lines();
        if lines.is_empty() {
            return text;
        }
        let mut comment = String::from("<!--\n");
        for line in &lines {
            // `--` may not appear inside an XML comment.
            comment.push_str(&line.replace("--", "- -"));
            comment.push('\n');
        }
        comment.push_str("-->\n");
        match text.find('\n') {
            Some(i) if text.starts_with("<?xml") => {
                let (head, rest) = text.split_at(i + 1);
                format!("{head}{comment}{rest}")
            }
            _ => format!("{comment}{text}"),
        }
    }

    /// INT-10: the stamp as named texts for a CGNS file's `Descriptor_t` nodes: the marking
    /// lines, the identity lines and the identity as JSON. Empty for an empty stamp.
    pub fn cgns(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        if !self.marking.is_empty() {
            out.push((
                CGNS_MARKING_NODE.to_string(),
                self.marking.lines().join("\n"),
            ));
        }
        if let Some(identity) = &self.identity {
            out.push((CGNS_IDENTITY_NODE.to_string(), identity.lines().join("\n")));
            out.push((CGNS_IDENTITY_JSON_NODE.to_string(), identity.to_json()));
        }
        out
    }

    /// The lines under a picture: the marking first, then the identity.
    pub fn banner_lines(&self) -> Vec<String> {
        let mut lines = self.marking.lines();
        if let Some(identity) = &self.identity {
            lines.extend(identity.lines());
        }
        lines
    }

    /// `image` as a PNG with the stamp: the banner strip under the picture and the text chunks.
    /// An empty stamp gives the plain picture.
    pub fn png(&self, image: &egui::ColorImage) -> Result<Vec<u8>, String> {
        let stamped = self.with_banner(image);
        let [w, h] = stamped.size;
        let rgb: Vec<u8> = stamped
            .pixels
            .iter()
            .flat_map(|p| [p.r(), p.g(), p.b()])
            .collect();
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        if let Some(identity) = &self.identity {
            encoder
                .add_itxt_chunk(PNG_IDENTITY_KEY.to_string(), identity.to_json())
                .map_err(|e| e.to_string())?;
        }
        if !self.marking.is_empty() {
            encoder
                .add_itxt_chunk(PNG_MARKING_KEY.to_string(), self.marking.lines().join("\n"))
                .map_err(|e| e.to_string())?;
        }
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgb).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(out)
    }

    /// `image` with the banner strip added under it (the same image for an empty stamp).
    pub fn with_banner(&self, image: &egui::ColorImage) -> egui::ColorImage {
        let lines = self.banner_lines();
        if lines.is_empty() || image.size[0] == 0 {
            return image.clone();
        }
        let [w, h] = image.size;
        let font_data = egui::FontDefinitions::default().font_data;
        let Some(font) = font_data
            .values()
            .find_map(|d| ab_glyph::FontRef::try_from_slice(&d.font).ok())
        else {
            return image.clone();
        };
        let rows = wrap_lines(&font, &lines, BANNER_PX, w.saturating_sub(2 * BANNER_PAD));
        let line_h = (BANNER_PX * 1.25).ceil() as usize;
        let strip_h = rows.len() * line_h + 2 * BANNER_PAD;
        let mut pixels = image.pixels.clone();
        pixels.resize((h + strip_h) * w, egui::Color32::WHITE);
        let mut out = egui::ColorImage {
            size: [w, h + strip_h],
            pixels,
        };
        // A thin rule between the picture and the strip.
        for x in 0..w {
            out.pixels[h * w + x] = egui::Color32::from_gray(160);
        }
        for (i, row) in rows.iter().enumerate() {
            let baseline = h + BANNER_PAD + i * line_h + (BANNER_PX as usize);
            draw_text(&mut out, &font, row, BANNER_PX, BANNER_PAD, baseline);
        }
        out
    }
}

/// The width of `text` in pixels at `px`.
fn text_width(font: &ab_glyph::FontRef<'_>, text: &str, px: f32) -> f32 {
    use ab_glyph::{Font, ScaleFont};
    let scaled = font.as_scaled(px);
    text.chars()
        .map(|c| scaled.h_advance(scaled.glyph_id(c)))
        .sum()
}

/// Breaks every line at spaces so none is wider than `max_w` (a word wider than that stays whole).
fn wrap_lines(
    font: &ab_glyph::FontRef<'_>,
    lines: &[String],
    px: f32,
    max_w: usize,
) -> Vec<String> {
    let mut out = Vec::new();
    for line in lines {
        let indent: String = line.chars().take_while(|c| *c == ' ').collect();
        let mut current = String::new();
        for word in line.split_whitespace() {
            let candidate = if current.is_empty() {
                format!("{indent}{word}")
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && text_width(font, &candidate, px) > max_w as f32 {
                out.push(std::mem::replace(&mut current, format!("{indent}{word}")));
            } else {
                current = candidate;
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    out
}

/// Draws `text` in black with its left edge at `x0` and baseline at `baseline`.
fn draw_text(
    image: &mut egui::ColorImage,
    font: &ab_glyph::FontRef<'_>,
    text: &str,
    px: f32,
    x0: usize,
    baseline: usize,
) {
    use ab_glyph::{Font, ScaleFont};
    let scaled = font.as_scaled(px);
    let [w, h] = image.size;
    let mut x = x0 as f32;
    for c in text.chars() {
        let id = scaled.glyph_id(c);
        let glyph = id.with_scale_and_position(px, ab_glyph::point(x, baseline as f32));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                let (ix, iy) = (
                    bounds.min.x as i64 + gx as i64,
                    bounds.min.y as i64 + gy as i64,
                );
                if ix < 0 || iy < 0 || ix as usize >= w || iy as usize >= h {
                    return;
                }
                let idx = iy as usize * w + ix as usize;
                let shade = (255.0 * (1.0 - coverage.clamp(0.0, 1.0))) as u8;
                let old = image.pixels[idx];
                let v = shade.min(old.r());
                image.pixels[idx] = egui::Color32::from_rgb(v, v, v);
            });
        }
        x += scaled.h_advance(id);
    }
}

pub use post_processing::provenance::study_inputs_sha256;

/// MIL-03: the identity of a study export: the configuration of `base` (the project's case) with
/// the inputs hash taken over every case folder of the study.
pub fn study_identity(
    base: &Path,
    chosen: Option<&wsl2_bridge::OpenFoamInstallation>,
    study_dir: &Path,
    folders: &[String],
) -> ConfigIdentity {
    let mut identity = crate::config_identity(base, chosen);
    identity.inputs_sha256 = study_inputs_sha256(study_dir, folders);
    identity
}

#[cfg(test)]
mod tests {
    use super::*;
    use project_store::marking::{Distribution, HandlingMarking, EXPORT_CONTROL_WARNING};

    fn identity() -> ConfigIdentity {
        ConfigIdentity {
            orion_version: "0.1.0".into(),
            build_id: "abc123".into(),
            openfoam: Some("OpenFOAM v2406".into()),
            wsl_distribution: Some("Ubuntu".into()),
            inputs_sha256: Ok("ab".repeat(32)),
        }
    }

    fn marking_d() -> HandlingMarking {
        HandlingMarking {
            distribution: Some(Distribution::D),
            reason: "Administrative or operational use".into(),
            date: "2026-12-22".into(),
            office: "AFLCMC/XYZ".into(),
            export_control: true,
            ..Default::default()
        }
    }

    fn image(w: usize, h: usize) -> egui::ColorImage {
        egui::ColorImage::new([w, h], egui::Color32::from_rgb(10, 120, 200))
    }

    fn text_chunks(bytes: &[u8]) -> Vec<(String, String)> {
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let reader = decoder.read_info().unwrap();
        reader
            .info()
            .utf8_text
            .iter()
            .map(|c| (c.keyword.clone(), c.get_text().unwrap()))
            .collect()
    }

    #[test]
    fn test_mil_03_csv_carries_all_four_identity_fields() {
        let stamp = ExportStamp::new(Some(identity()), HandlingMarking::default());
        let out = stamp.csv("x,y\n1,2\n");
        for needle in [
            "v0.1.0",
            "abc123",
            "OpenFOAM v2406",
            "Ubuntu",
            &"ab".repeat(32),
        ] {
            assert!(out.contains(needle), "{needle} missing from:\n{out}");
        }
        assert!(out.lines().take_while(|l| l.starts_with('#')).count() >= 5);
        assert!(out.ends_with("x,y\n1,2\n"));
    }

    #[test]
    fn test_mil_07_csv_carries_the_marking_and_none_without() {
        let marked = ExportStamp::new(None, marking_d()).csv("x,y\n1,2\n");
        assert!(marked.starts_with("# DISTRIBUTION STATEMENT D."));
        assert!(marked.contains(EXPORT_CONTROL_WARNING));
        assert_eq!(ExportStamp::default().csv("x,y\n1,2\n"), "x,y\n1,2\n");
    }

    #[test]
    fn test_mil_03_png_has_identity_and_marking_chunks_and_a_banner() {
        let stamp = ExportStamp::new(Some(identity()), marking_d());
        let bytes = stamp.png(&image(640, 200)).unwrap();
        let chunks = text_chunks(&bytes);
        let id = chunks.iter().find(|(k, _)| k == PNG_IDENTITY_KEY).unwrap();
        assert!(id.1.contains("\"build_id\": \"abc123\""));
        let mk = chunks.iter().find(|(k, _)| k == PNG_MARKING_KEY).unwrap();
        assert!(mk.1.contains("DISTRIBUTION STATEMENT D"));
        // The picture is taller by the banner, and the banner has dark text pixels.
        let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!(info.width, 640);
        assert!(info.height > 200 + 40);
        let strip = &buf[200 * 640 * 3 + 640 * 3..];
        assert!(
            strip.chunks(3).any(|p| p[0] < 100),
            "no text drawn in the banner"
        );
    }

    #[test]
    fn test_mil_07_png_without_marking_or_identity_is_the_plain_picture() {
        let plain = ExportStamp::default().png(&image(64, 32)).unwrap();
        assert!(text_chunks(&plain).is_empty());
        let mut reader = png::Decoder::new(std::io::Cursor::new(&plain))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        assert_eq!(reader.next_frame(&mut buf).unwrap().height, 32);
    }

    #[test]
    fn test_mil_03_study_hash_changes_with_one_character_in_any_case() {
        let dir = std::env::temp_dir().join(format!("orion-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for case in ["a", "b"] {
            std::fs::create_dir_all(dir.join(case).join("system")).unwrap();
            std::fs::write(dir.join(case).join("system/controlDict"), "endTime 10;\n").unwrap();
        }
        let folders = vec!["a".to_string(), "b".to_string()];
        let before = study_inputs_sha256(&dir, &folders).unwrap();
        assert_eq!(before, study_inputs_sha256(&dir, &folders).unwrap());
        std::fs::write(dir.join("b/system/controlDict"), "endTime 11;\n").unwrap();
        assert_ne!(before, study_inputs_sha256(&dir, &folders).unwrap());
        assert!(study_inputs_sha256(&dir, &["missing".into()]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
