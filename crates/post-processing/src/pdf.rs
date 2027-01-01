//! PST-14: a minimal PDF writer for the report: A4 pages of fixed-pitch text, using the PDF's
//! built-in Courier font (no font file, no external library). Text is wrapped at `WRAP_COLUMNS`
//! and paged at `LINES_PER_PAGE`. Characters outside Windows-1252 are written as `?`.

use crate::pdf_chart::{chart_operators, Chart, CHARTS_PER_PAGE, SLOT_HEIGHT};

const PAGE_WIDTH: f32 = 595.0;
const PAGE_HEIGHT: f32 = 842.0;
const MARGIN: f32 = 50.0;
const FONT_SIZE: f32 = 9.0;
const LEADING: f32 = 11.0;

/// Characters per line: the text width over Courier's 0.6 em advance.
pub const WRAP_COLUMNS: usize = 90;
/// Lines per page.
pub const LINES_PER_PAGE: usize = ((PAGE_HEIGHT - 2.0 * MARGIN) / LEADING) as usize;

/// Splits `text` into lines of at most `WRAP_COLUMNS` characters (breaking at the last space
/// before the limit, else at the limit), keeping each line's own leading indent on the
/// continuation lines.
pub fn wrap_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.replace('\t', "    ");
        let chars: Vec<char> = line.chars().collect();
        if chars.len() <= WRAP_COLUMNS {
            out.push(line);
            continue;
        }
        let indent: String = chars.iter().take_while(|c| **c == ' ').collect();
        let mut rest: Vec<char> = chars;
        let mut first = true;
        while rest.len() > WRAP_COLUMNS {
            let limit = WRAP_COLUMNS;
            let cut = rest[..limit]
                .iter()
                .rposition(|c| *c == ' ')
                .filter(|i| *i > indent.chars().count() + 1)
                .unwrap_or(limit);
            let head: String = rest[..cut].iter().collect();
            out.push(head.trim_end().to_string());
            let tail: Vec<char> = rest[cut..]
                .iter()
                .copied()
                .skip_while(|c| *c == ' ')
                .collect();
            rest = if first || !indent.is_empty() {
                indent.chars().chain(tail).collect()
            } else {
                tail
            };
            first = false;
            if rest.iter().all(|c| *c == ' ') {
                rest.clear();
            }
        }
        if !rest.is_empty() {
            out.push(rest.into_iter().collect());
        }
    }
    out
}

/// A character as the PDF string byte it is written as (WinAnsi), or `?`.
fn winansi(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8,
        '\u{a0}'..='\u{ff}' => c as u32 as u8,
        '–' => 0x96,
        '—' => 0x97,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '€' => 0x80,
        _ => b'?',
    }
}

/// `line` as the text of a PDF string literal (without the parentheses).
pub(crate) fn escape_text(line: &str) -> String {
    escape(line)
}

fn escape(line: &str) -> String {
    let mut out = String::new();
    for c in line.chars() {
        match winansi(c) {
            b'\\' => out.push_str("\\\\"),
            b'(' => out.push_str("\\("),
            b')' => out.push_str("\\)"),
            b @ 0x20..=0x7e => out.push(b as char),
            b => out.push_str(&format!("\\{b:03o}")),
        }
    }
    out
}

/// A PDF of `text` (one or more A4 pages) with `title` in its document information.
pub fn text_pdf(title: &str, text: &str) -> Vec<u8> {
    report_pdf(title, text, &[])
}

/// A PDF of `text` followed by `charts` (PST-14), two to a page, with `title` in its document
/// information.
pub fn report_pdf(title: &str, text: &str, charts: &[Chart]) -> Vec<u8> {
    let lines = wrap_lines(text);
    let pages: Vec<&[String]> = if lines.is_empty() {
        vec![&[]]
    } else {
        lines.chunks(LINES_PER_PAGE).collect()
    };
    // One content stream per page: the text pages, then the chart pages.
    let mut streams: Vec<String> = pages
        .iter()
        .map(|page| {
            let mut stream = format!(
                // not-ui-text: PDF syntax
                "BT\n/F1 {FONT_SIZE} Tf\n{LEADING} TL\n{MARGIN} {} Td\n",
                PAGE_HEIGHT - MARGIN - FONT_SIZE
            );
            for line in page.iter() {
                stream.push_str(&format!("({}) '\n", escape(line)));
            }
            // not-ui-text: PDF syntax
            stream.push_str("ET\n");
            stream
        })
        .collect();
    for group in charts.chunks(CHARTS_PER_PAGE) {
        let mut stream = String::new();
        for (slot, chart) in group.iter().enumerate() {
            let top = PAGE_HEIGHT - MARGIN - slot as f32 * SLOT_HEIGHT;
            stream.push_str(&chart_operators(chart, MARGIN, top));
        }
        streams.push(stream);
    }
    // Objects: 1 catalog, 2 pages, 3 font, 4 info, then a page and its content per page.
    let mut objects: Vec<String> = Vec::new();
    let page_ids: Vec<usize> = (0..streams.len()).map(|i| 5 + 2 * i).collect();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    objects.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        page_ids
            .iter()
            .map(|id| format!("{id} 0 R"))
            .collect::<Vec<_>>()
            .join(" "),
        streams.len()
    ));
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>"
            .to_string(),
    );
    objects.push(format!(
        "<< /Title ({}) /Producer (ORION) >>",
        escape(title)
    ));
    for (i, stream) in streams.iter().enumerate() {
        let content_id = page_ids[i] + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {PAGE_HEIGHT}] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>"
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    let mut pdf: Vec<u8> = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        // not-ui-text: PDF syntax
        pdf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        // not-ui-text: PDF syntax
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_wrap_at_the_column_limit_keeping_the_indent() {
        let long = format!("  {}", "word ".repeat(40));
        let lines = wrap_lines(&long);
        assert!(lines.len() > 2);
        assert!(
            lines.iter().all(|l| l.chars().count() <= WRAP_COLUMNS),
            "{lines:?}"
        );
        assert!(lines.iter().all(|l| l.starts_with("  ")), "{lines:?}");
        let joined: String = lines.join(" ");
        assert_eq!(joined.split_whitespace().count(), 40);
        // A line with no space is cut at the limit and loses nothing.
        let solid = "x".repeat(200);
        let cut = wrap_lines(&solid);
        assert_eq!(cut.concat(), solid);
    }

    #[test]
    fn the_pdf_has_a_valid_cross_reference_table_and_every_line_in_order() {
        let text: String = (1..=150)
            .map(|i| format!("Line {i} (a) \\ b · é\n"))
            .collect();
        let pdf = text_pdf("Report (test)", &text);
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        let s = String::from_utf8_lossy(&pdf).into_owned();
        // Each xref offset points at its own "N 0 obj".
        let xref_at: usize = s
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let table = &s[xref_at..];
        let entries: Vec<usize> = table
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .map(|l| l[..10].parse().unwrap())
            .collect();
        assert!(entries.len() >= 6);
        for (i, offset) in entries.iter().enumerate() {
            assert!(
                s[*offset..].starts_with(&format!("{} 0 obj", i + 1)),
                "object {} at {offset}",
                i + 1
            );
        }
        // 150 lines make 3 pages of 67, in order.
        assert_eq!(s.matches("/Type /Page ").count(), 3);
        assert!(s.contains("/Count 3"));
        let first = s
            .find("(Line 1 \\(a\\) \\\\ b \\267 \\351)")
            .expect("line 1 escaped");
        let last = s.find("(Line 150 ").expect("line 150");
        assert!(first < last);
        assert!(s.contains("/Title (Report \\(test\\))"));
    }

    #[test]
    fn empty_text_still_makes_one_page() {
        let pdf = text_pdf("t", "");
        assert!(String::from_utf8_lossy(&pdf).contains("/Count 1"));
    }

    /// PST-14: charts follow the text, two to a page, each page with a valid cross-reference.
    #[test]
    fn charts_are_added_two_to_a_page_after_the_text() {
        use crate::pdf_chart::ChartSeries;
        let chart = |name: &str| Chart {
            title: format!("Chart {name}"),
            x_label: "Iteration".into(),
            y_label: "Value".into(),
            log_y: false,
            series: vec![ChartSeries {
                name: name.into(),
                points: vec![[0.0, 1.0], [1.0, 3.0], [2.0, 2.0]],
            }],
        };
        let pdf = report_pdf(
            "r",
            "one page of text\n",
            &[chart("a"), chart("b"), chart("c")],
        );
        let s = String::from_utf8_lossy(&pdf).into_owned();
        // 1 text page + 2 chart pages.
        assert_eq!(s.matches("/Type /Page ").count(), 3);
        assert!(s.contains("/Count 3"));
        let (a, c) = (s.find("(Chart a)").unwrap(), s.find("(Chart c)").unwrap());
        assert!(s.find("(Chart b)").unwrap() > a && c > a);
        // The text page comes first.
        assert!(s.find("(one page of text)").unwrap() < a);
        // Every xref offset points at its object.
        let xref_at: usize = s
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        for (i, l) in s[xref_at..]
            .lines()
            .skip(3)
            .take_while(|l| l.ends_with(" n "))
            .enumerate()
        {
            let offset: usize = l[..10].parse().unwrap();
            assert!(s[offset..].starts_with(&format!("{} 0 obj", i + 1)));
        }
    }
}
