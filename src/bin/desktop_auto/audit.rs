//! Verify the saved raster, independently of the translator and layout engine.
use super::{Context, Path, Rect, Result, Value, bail, json};
use image::RgbImage;

fn read_artifact(job: &Path, path: &Value) -> Result<RgbImage> {
    let path = job
        .join(path.as_str().context("missing auto-check image")?)
        .canonicalize()?;
    if !path.starts_with(job) {
        bail!("auto-check image outside job");
    }
    Ok(fukidashi_mcp::domain::open_image_guessed(&path)?.into_rgb8())
}

fn numbers(s: &str) -> Vec<&str> {
    let mut v: Vec<_> = s
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .collect();
    v.sort_unstable();
    v
}

fn inspect(b: &Value, report: &Value, clean: &RgbImage, rendered: &RgbImage) -> Vec<&'static str> {
    let mut issues = Vec::new();
    if b["preserve_source"] == true {
        return issues;
    }
    let src = b["source_text"].as_str().unwrap_or("").trim();
    let dst = b["translation"].as_str().unwrap_or("").trim();
    if dst.is_empty() {
        issues.push("Empty translation");
    } else if src.eq_ignore_ascii_case(dst) && src.split_whitespace().count() >= 3 {
        issues.push("Translation matches the source");
    }
    if numbers(src) != numbers(dst) {
        issues.push("Check numbers against the source");
    }
    let ink = serde_json::from_value::<Rect>(report["ink_bbox"].clone())
        .ok()
        .and_then(|r| r.clip(clean.width() as f32, clean.height() as f32));
    let Some(ink) = ink.filter(|_| report["skipped"] != true) else {
        issues.push("No rendered text bounds");
        return issues;
    };
    if let Ok(safe) = serde_json::from_value::<Rect>(report["safe_bbox"].clone()) {
        if ink.x1 < safe.x1 - 1.0
            || ink.y1 < safe.y1 - 1.0
            || ink.x2 > safe.x2 + 1.0
            || ink.y2 > safe.y2 + 1.0
        {
            issues.push("Text extends outside the safe area");
        }
    }
    // A layout can succeed even if the foreground and background are identical.
    let mut visible = 0;
    'rows: for y in ink.y1.floor() as u32..ink.y2.ceil() as u32 {
        for x in ink.x1.floor() as u32..ink.x2.ceil() as u32 {
            let before = clean.get_pixel(x, y);
            let after = rendered.get_pixel(x, y);
            if (0..3).any(|c| before[c].abs_diff(after[c]) >= 24) {
                visible += 1;
                if visible >= 3 {
                    break 'rows;
                }
            }
        }
    }
    if visible < 3 {
        issues.push("Little or no visible ink after rendering");
    }
    issues
}

pub(super) fn check(job: &Path, page: &mut Value, report: &Value) -> Result<()> {
    let clean = read_artifact(job, &page["corrected_cleaned_image_path"])?;
    let rendered = read_artifact(job, &page["rendered_image_path"])?;
    if clean.dimensions() != rendered.dimensions() {
        bail!("rendered image dimensions differ from the cleaned page");
    }
    let entries = report["bubbles"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let bubbles = page["bubbles"]
        .as_array_mut()
        .context("missing auto bubbles")?;
    let mut flagged = 0usize;
    for (i, b) in bubbles.iter_mut().enumerate() {
        let entry = entries
            .iter()
            .find(|v| v["index"].as_u64() == Some(i as u64))
            .unwrap_or(&Value::Null);
        let issues = inspect(b, entry, &clean, &rendered);
        if !issues.is_empty() {
            b["flagged"] = json!(true);
            b["auto_flagged"] = json!(true);
            b["needs_review"] = json!(true);
            let mut notes = b["auto_review"].as_array().cloned().unwrap_or_default();
            for issue in issues {
                if !notes.iter().any(|note| note.as_str() == Some(issue)) {
                    notes.push(json!(issue));
                }
            }
            b["auto_review"] = Value::Array(notes);
            flagged += 1;
        }
    }
    page["desktop_auto"]["post_render_flags"] = json!(flagged);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_actual_pixels_and_ignores_preserved_regions() {
        let clean = RgbImage::new(20, 20);
        let mut rendered = clean.clone();
        let mut b = json!({"source_text":"Wait 3 minutes", "translation":"Chờ 3 phút"});
        let r = json!({"ink_bbox": {"x1":2,"y1":2,"x2":12,"y2":12}});
        rendered.put_pixel(0, 0, image::Rgb([255; 3]));
        assert_eq!(inspect(&b, &r, &clean, &rendered).len(), 1);
        for x in 3..8 {
            rendered.put_pixel(x, 4, image::Rgb([255; 3]));
        }
        assert!(inspect(&b, &r, &clean, &rendered).is_empty());
        b["translation"] = json!("Chờ 8 phút");
        assert_eq!(inspect(&b, &r, &clean, &rendered).len(), 1);
        b["preserve_source"] = json!(true);
        assert!(inspect(&b, &Value::Null, &clean, &rendered).is_empty());
    }

    #[test]
    fn flags_untranslated_text_and_overflow() {
        let clean = RgbImage::new(12, 12);
        let rendered = RgbImage::from_pixel(12, 12, image::Rgb([255; 3]));
        let b = json!({"source_text":"We need help", "translation":"We need help"});
        let r = json!({"ink_bbox":{"x1":1,"y1":1,"x2":11,"y2":11},
                       "safe_bbox":{"x1":4,"y1":4,"x2":9,"y2":9}});
        assert_eq!(inspect(&b, &r, &clean, &rendered).len(), 2);
    }
}
