//! Automatic OCR, translation, and typesetting for fresh desktop imports.

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use fukidashi_mcp::domain::Rect;
use fukidashi_mcp::vision::ocr::{OcrEngine, OcrRegion, PageAnalysis};

const MIN_BUBBLE_CONFIDENCE: f32 = 0.62;
const MIN_SPLIT_LINE_CONFIDENCE: f32 = 0.20;
const MIN_UNMATCHED_CONFIDENCE: f32 = 0.45;
const MIN_LAYOUT_SIDE: f32 = 24.0;
const MAX_CONTEXT_PAIRS: usize = 24;

#[derive(Clone)]
struct Candidate {
    id: String,
    source: String,
    bbox: Rect,
    bubble_bbox: Option<Rect>,
    confidence: f32,
    reading_order: usize,
    kind: &'static str,
    translate: bool,
}

/// Run the desktop auto pass on a fresh image-folder import. Completed pages
/// are persisted before the next page starts, so a failure can be retried.
pub fn run(
    job: &Path,
    settings: &crate::desktop_api::Settings,
    progress: impl Fn(String),
    cancel: &AtomicBool,
) -> Result<()> {
    let job =
        fs::canonicalize(job).with_context(|| format!("resolve desktop job {}", job.display()))?;
    if !job.is_dir() {
        bail!("desktop job is not a directory: {}", job.display());
    }
    require_fresh_desktop_import(&job)?;

    let project_path = job.join("project.json");
    let mut project: Value =
        serde_json::from_slice(&fs::read(&project_path).context("read desktop project")?)
            .context("parse desktop project")?;
    let page_count = project
        .get("pages")
        .and_then(Value::as_array)
        .map(Vec::len)
        .ok_or_else(|| anyhow!("desktop project has no pages array"))?;
    if page_count == 0 {
        bail!("desktop project contains no pages");
    }

    let config = fukidashi_mcp::config::Config::resolve(&fukidashi_mcp::config::ConfigArgs {
        models_dir: None,
        ort_dylib: None,
    })?;
    let jobs_root = job
        .parent()
        .ok_or_else(|| anyhow!("desktop job has no jobs directory"))?;
    let workflow = fukidashi_mcp::workflow::Workflow::new(jobs_root.to_path_buf())?;
    let font_path = ensure_vietnamese_font(&job)?;
    let mut engine = OcrEngine::default();

    for page_index in 0..page_count {
        check_cancel(cancel)?;
        match page_auto_status(&project, page_index) {
            Some("complete") => {
                progress(format!(
                    "Page {}/{} already complete",
                    page_index + 1,
                    page_count
                ));
                continue;
            }
            Some("translated") => {
                progress(format!(
                    "Page {}/{}: resuming render",
                    page_index + 1,
                    page_count
                ));
                project = render_page(&job, &project, page_index, cancel)?;
                mark_page_complete(&mut project, page_index, settings)?;
                fukidashi_mcp::editor::atomic_json_save(&project_path, &project)
                    .context("save resumed desktop page")?;
                continue;
            }
            _ => {}
        }

        let page = project["pages"][page_index].clone();
        if page
            .get("bubbles")
            .and_then(Value::as_array)
            .is_some_and(|items| !items.is_empty())
        {
            bail!(
                "page {} already has edits; refusing to overwrite them",
                page_index + 1
            );
        }
        let image_path = resolve_page_image(&job, &page)?;
        let (width, height) = fukidashi_mcp::domain::image_dimensions_guessed(&image_path)
            .with_context(|| format!("read page {} dimensions", page_index + 1))?;
        progress(format!(
            "Page {}/{}: recognizing dialogue",
            page_index + 1,
            page_count
        ));
        let analysis = engine
            .analyze(&config, &image_path, None, Some(settings.target.as_str()))
            .with_context(|| format!("OCR failed on page {}", page_index + 1))?;
        check_cancel(cancel)?;

        let candidates = collect_candidates(&analysis, width, height);
        let translatable = candidates
            .iter()
            .filter(|candidate| candidate.translate)
            .cloned()
            .collect::<Vec<_>>();
        let context = chapter_context(&project, page_index);

        let (cleaned_image, translations) = if translatable.is_empty() {
            let (path, _, _) = workflow
                .write_passthrough_clean_artifact(&image_path)
                .with_context(|| format!("preserve blank page {}", page_index + 1))?;
            (path, Vec::new())
        } else {
            progress(format!(
                "Page {}/{}: cleaning dialogue",
                page_index + 1,
                page_count
            ));
            let regions = cleaning_regions(&translatable, &analysis.text_lines, width, height);
            let (cleaned, mask, _) = engine
                .clean_with_regions(&config, &image_path, &regions, 3)
                .with_context(|| format!("text cleaning failed on page {}", page_index + 1))?;
            let (path, _, _) = workflow
                .write_clean_artifact(&image_path, &cleaned, &mask, 3, "desktop-auto")
                .with_context(|| format!("validate clean artifact on page {}", page_index + 1))?;
            check_cancel(cancel)?;
            progress(format!(
                "Page {}/{}: translating {} items",
                page_index + 1,
                page_count,
                translatable.len()
            ));
            let lines = translatable
                .iter()
                .map(|candidate| candidate.source.clone())
                .collect::<Vec<_>>();
            let translations = crate::desktop_api::translate(settings, &lines, &context)
                .with_context(|| format!("translation failed on page {}", page_index + 1))?;
            if translations.len() != translatable.len() {
                bail!(
                    "translation returned {} results for {} items on page {}",
                    translations.len(),
                    translatable.len(),
                    page_index + 1
                );
            }
            (path, translations)
        };
        check_cancel(cancel)?;

        let mut bubbles = Vec::with_capacity(candidates.len());
        let mut translation_index = 0usize;
        for candidate in &candidates {
            let translated = if candidate.translate {
                let text = translations
                    .get(translation_index)
                    .ok_or_else(|| anyhow!("missing translation for {}", candidate.id))?
                    .trim()
                    .to_owned();
                translation_index += 1;
                text
            } else {
                String::new()
            };
            let preserve_source = translated.is_empty();
            let needs_review = preserve_source
                || candidate.confidence < 0.72
                || candidate.kind == "unmatched_text";
            let display_text = if preserve_source {
                candidate.source.clone()
            } else {
                translated.clone()
            };
            bubbles.push(json!({
                "id": candidate.id.clone(),
                "source_text": candidate.source.clone(),
                "source_ocr": candidate.source.clone(),
                "translation": if preserve_source { candidate.source.clone() } else { translated },
                "text": display_text,
                "kind": candidate.kind,
                "preserve_by_default": preserve_source,
                "preserve_source": preserve_source,
                "needs_review": needs_review,
                "flagged": needs_review,
                "confidence": candidate.confidence,
                "reading_order": candidate.reading_order,
                "bbox": candidate.bbox,
                "text_bbox": candidate.bbox,
                "bubble_bbox": candidate.bubble_bbox,
                "font_path": font_path,
                "padding": 4.0,
                "min_font_size": 7.0,
                "max_font_size": 36.0,
                "text_color": null,
                "shape": null
            }));
        }
        if translation_index != translations.len() {
            bail!("translation result count did not match selected page items");
        }

        let page_mut = project["pages"][page_index]
            .as_object_mut()
            .ok_or_else(|| anyhow!("page {} is not an object", page_index + 1))?;
        page_mut.insert("bubbles".to_owned(), Value::Array(bubbles));
        page_mut.insert("cleaned_image_path".to_owned(), json!(cleaned_image));
        page_mut.insert("render_dirty".to_owned(), Value::Bool(true));
        page_mut.insert(
            "desktop_auto".to_owned(),
            json!({
                "status": "translated",
                "target": settings.target,
                "items": translation_index,
                "preserved": candidates.len().saturating_sub(translation_index)
            }),
        );
        fukidashi_mcp::editor::atomic_json_save(&project_path, &project)
            .with_context(|| format!("save translated page {}", page_index + 1))?;
        check_cancel(cancel)?;
        progress(format!("Page {}/{}: rendering", page_index + 1, page_count));
        project = render_page(&job, &project, page_index, cancel)?;
        mark_page_complete(&mut project, page_index, settings)?;
        fukidashi_mcp::editor::atomic_json_save(&project_path, &project)
            .with_context(|| format!("save rendered page {}", page_index + 1))?;
        engine.finish_heavy_call(config.session_recycle_pages());
    }

    engine.release_sessions();
    progress(format!("Automatic pass complete: {} pages", page_count));
    Ok(())
}

fn require_fresh_desktop_import(job: &Path) -> Result<()> {
    let ingress: Value = serde_json::from_slice(
        &fs::read(job.join("ingress.json")).context("read desktop import marker")?,
    )
    .context("parse desktop import marker")?;
    if ingress
        .get("source")
        .and_then(|value| value.get("kind"))
        .and_then(Value::as_str)
        != Some("desktop_folder_import")
    {
        bail!("automatic translation is available only for fresh desktop-import jobs");
    }
    let project: Value = serde_json::from_slice(
        &fs::read(job.join("project.json")).context("read desktop project")?,
    )?;
    let pages = project["pages"]
        .as_array()
        .ok_or_else(|| anyhow!("desktop project has no pages"))?;
    for (index, page) in pages.iter().enumerate() {
        let status = page
            .get("desktop_auto")
            .and_then(|value| value.get("status"))
            .and_then(Value::as_str);
        if status.is_none()
            && page
                .get("bubbles")
                .and_then(Value::as_array)
                .is_some_and(|items| !items.is_empty())
        {
            bail!(
                "page {} has existing edits; automatic translation will not replace them",
                index + 1
            );
        }
    }
    Ok(())
}

fn page_auto_status(project: &Value, index: usize) -> Option<&'static str> {
    match project["pages"][index]["desktop_auto"]["status"].as_str()? {
        "complete" => Some("complete"),
        "translated" => Some("translated"),
        _ => None,
    }
}

fn resolve_page_image(job: &Path, page: &Value) -> Result<PathBuf> {
    let raw = page
        .get("image_path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("page has no image_path"))?;
    let candidate = Path::new(raw);
    let candidate = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        job.join(candidate)
    };
    let resolved = fs::canonicalize(&candidate)
        .with_context(|| format!("resolve source image {}", candidate.display()))?;
    if !resolved.starts_with(job) || !resolved.is_file() {
        bail!(
            "source image is outside the imported job or missing: {}",
            resolved.display()
        );
    }
    Ok(resolved)
}

fn collect_candidates(analysis: &PageAnalysis, width: u32, height: u32) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    for bubble in &analysis.bubbles {
        let split = split_distinct_lines(bubble, &analysis.text_lines);
        if !split.is_empty() {
            for line in split {
                if let Some(candidate) =
                    bubble_candidate(line, Some(bubble.bbox), "dialogue", width, height, true)
                {
                    candidates.push(candidate);
                }
            }
        } else if let Some(candidate) =
            bubble_candidate(bubble, Some(bubble.bbox), "dialogue", width, height, false)
        {
            candidates.push(candidate);
        }
    }

    for region in &analysis.unmatched_text {
        if !eligible_unmatched(region, width, height) {
            continue;
        }
        // Identical dialogue can legitimately occur in different parts of a page.
        // Suppress only detections that describe the same spatial region.
        let duplicate = candidates
            .iter()
            .any(|candidate: &Candidate| overlap_over_smaller(candidate.bbox, region.bbox) >= 0.45);
        if !duplicate
            && let Some(candidate) =
                bubble_candidate(region, None, "unmatched_text", width, height, false)
        {
            candidates.push(candidate);
        }
    }
    candidates
}

fn split_distinct_lines<'a>(bubble: &OcrRegion, lines: &'a [OcrRegion]) -> Vec<&'a OcrRegion> {
    let parent_text = normalize_text(&bubble.text);
    if parent_text.is_empty() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    for line in lines {
        let text = normalize_text(&line.text);
        if !rects_overlap_or_close(bubble.bbox, line.bbox) {
            continue;
        }
        if text.is_empty()
            || line.confidence < MIN_SPLIT_LINE_CONFIDENCE
            || !parent_text.contains(&text)
            || line
                .text
                .chars()
                .filter(|character| character.is_alphanumeric())
                .count()
                == 0
            || matches
                .iter()
                .any(|existing: &&OcrRegion| normalize_text(&existing.text) == text)
        {
            continue;
        }
        matches.push(line);
    }
    let has_separated_pair = matches.iter().enumerate().any(|(index, left)| {
        matches
            .iter()
            .skip(index + 1)
            .any(|right| rects_clearly_separated(left.bbox, right.bbox))
    });
    let repeated_parent_recovered = matches.len() == 1
        && is_exact_repeated_parent(&parent_text, &normalize_text(&matches[0].text));
    let mostly_non_overlapping_pair = matches.iter().enumerate().any(|(index, left)| {
        matches
            .iter()
            .skip(index + 1)
            .any(|right| overlap_over_smaller(left.bbox, right.bbox) < 0.25)
    });
    if has_separated_pair || mostly_non_overlapping_pair || repeated_parent_recovered {
        matches
    } else {
        Vec::new()
    }
}

fn is_exact_repeated_parent(parent: &str, line: &str) -> bool {
    let parent = parent.chars().collect::<Vec<_>>();
    let line = line.chars().collect::<Vec<_>>();
    !line.is_empty()
        && parent.len() > line.len()
        && parent.len() % line.len() == 0
        && parent.chunks(line.len()).all(|chunk| chunk == line)
}

fn rects_overlap_or_close(left: Rect, right: Rect) -> bool {
    if overlap_over_smaller(left, right) > 0.0 {
        return true;
    }
    let horizontal_gap = (right.x1 - left.x2).max(left.x1 - right.x2).max(0.0);
    let vertical_gap = (right.y1 - left.y2).max(left.y1 - right.y2).max(0.0);
    horizontal_gap <= 32.0 && vertical_gap <= 32.0
}

fn rects_clearly_separated(left: Rect, right: Rect) -> bool {
    let vertical_gap = (right.y1 - left.y2).max(left.y1 - right.y2).max(0.0);
    let horizontal_gap = (right.x1 - left.x2).max(left.x1 - right.x2).max(0.0);
    let min_height = (left.y2 - left.y1).min(right.y2 - right.y1).max(1.0);
    let min_width = (left.x2 - left.x1).min(right.x2 - right.x1).max(1.0);
    vertical_gap >= 18.0_f32.max(min_height * 0.15)
        || horizontal_gap >= 18.0_f32.max(min_width * 0.15)
}

fn bubble_candidate(
    region: &OcrRegion,
    bubble_bbox: Option<Rect>,
    kind: &'static str,
    width: u32,
    height: u32,
    split_line: bool,
) -> Option<Candidate> {
    let bbox = region.bbox.clip(width as f32, height as f32)?;
    let text = region.text.trim();
    if text.is_empty() || !plausible_area(bbox, width, height) {
        return None;
    }
    if region.confidence < 0.20 {
        return None;
    }
    let char_count = text
        .chars()
        .filter(|character| character.is_alphanumeric())
        .count();
    if char_count == 0 && region.confidence < 0.65 {
        return None;
    }
    let min_side = (bbox.x2 - bbox.x1).min(bbox.y2 - bbox.y1);
    let confidence_limit = if split_line {
        0.50
    } else {
        MIN_BUBBLE_CONFIDENCE
    };
    // Exact repeated chunks are often OCR artifacts, but can also be real stutters
    // or refrains. Keep them as source text and flag them for a human instead.
    let translate = !repeated_ocr(text)
        && region.confidence >= confidence_limit
        && min_side >= MIN_LAYOUT_SIDE
        && (char_count >= 2 || text.chars().any(is_cjk));
    Some(Candidate {
        id: region.id.clone(),
        source: text.to_owned(),
        bbox,
        bubble_bbox: bubble_bbox.filter(|rect| rect.clip(width as f32, height as f32).is_some()),
        confidence: region.confidence,
        reading_order: region.reading_order,
        kind,
        translate,
    })
}

fn eligible_unmatched(region: &OcrRegion, width: u32, height: u32) -> bool {
    let text = region.text.trim();
    let alphanumeric_count = text
        .chars()
        .filter(|character| character.is_alphanumeric())
        .count();
    let cjk = text.chars().filter(|character| is_cjk(*character)).count();
    let Some(bbox) = region.bbox.clip(width as f32, height as f32) else {
        return false;
    };
    if region.confidence < MIN_UNMATCHED_CONFIDENCE
        || (alphanumeric_count < 2
            && !(alphanumeric_count == 1 && cjk == 1 && region.confidence >= 0.70))
        || text.chars().count() > 80
        || !plausible_area(bbox, width, height)
    {
        return false;
    }
    let area_fraction =
        ((bbox.x2 - bbox.x1) * (bbox.y2 - bbox.y1)) / (width.max(1) as f32 * height.max(1) as f32);
    let aspect = (bbox.x2 - bbox.x1) / (bbox.y2 - bbox.y1).max(1.0);
    let short_japanese = alphanumeric_count == 1 && cjk == 1 && region.confidence >= 0.70;
    if (area_fraction > 0.12 && !short_japanese)
        || aspect < 0.16
        || ((bbox.y2 - bbox.y1) > height as f32 * 0.34 && !short_japanese)
    {
        return false;
    }
    let has_sentence_cue = text
        .chars()
        .any(|character| "!?！？。、…".contains(character));
    (cjk >= 2 && (has_sentence_cue || cjk >= 4))
        || (cjk == 1 && alphanumeric_count == 1 && region.confidence >= 0.70)
        || is_short_latin_dialogue(text)
}

fn is_short_latin_dialogue(text: &str) -> bool {
    text.split_whitespace().count() >= 3
        && text
            .chars()
            .any(|character| ".?!,:;'\"…".contains(character))
}

fn plausible_area(rect: Rect, width: u32, height: u32) -> bool {
    let page_area = width.max(1) as f32 * height.max(1) as f32;
    let area = ((rect.x2 - rect.x1).max(0.0) * (rect.y2 - rect.y1).max(0.0)) / page_area;
    area <= 0.42
}

fn repeated_ocr(text: &str) -> bool {
    let normalized = normalize_text(text);
    let characters = normalized.chars().collect::<Vec<_>>();
    if characters.len() < 2 {
        return false;
    }
    for width in 1..=characters.len() / 2 {
        if characters.len() % width == 0 {
            let piece = &characters[..width];
            if characters.chunks(width).all(|chunk| chunk == piece) {
                return true;
            }
        }
    }
    false
}

fn normalize_text(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_cjk(character: char) -> bool {
    matches!(character as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af)
}

fn overlap_over_smaller(left: Rect, right: Rect) -> f32 {
    let width = (left.x2.min(right.x2) - left.x1.max(right.x1)).max(0.0);
    let height = (left.y2.min(right.y2) - left.y1.max(right.y1)).max(0.0);
    let intersection = width * height;
    let left_area = (left.x2 - left.x1).max(0.0) * (left.y2 - left.y1).max(0.0);
    let right_area = (right.x2 - right.x1).max(0.0) * (right.y2 - right.y1).max(0.0);
    intersection / left_area.min(right_area).max(1.0)
}

fn padded_rect(rect: Rect, width: u32, height: u32) -> Rect {
    Rect {
        x1: (rect.x1 - 1.0).max(0.0),
        y1: (rect.y1 - 1.0).max(0.0),
        x2: (rect.x2 + 1.0).min(width as f32),
        y2: (rect.y2 + 1.0).min(height as f32),
    }
}

fn cleaning_regions(
    candidates: &[Candidate],
    text_lines: &[OcrRegion],
    width: u32,
    height: u32,
) -> Vec<Rect> {
    let mut regions = Vec::new();
    for candidate in candidates {
        let detected_parent = candidate
            .bubble_bbox
            .unwrap_or(candidate.bbox)
            .clip(width as f32, height as f32)
            .unwrap_or(candidate.bbox);
        let parent = if candidate.kind == "dialogue"
            && overlap_over_smaller(candidate.bbox, detected_parent) < 0.55
        {
            candidate.bbox
        } else {
            detected_parent
        };
        let source = normalize_text(&candidate.source);
        let mut matched = Vec::new();
        if candidate.kind == "dialogue" {
            for line in text_lines {
                let line_text = normalize_text(&line.text);
                if line_text.is_empty()
                    || !(source.contains(&line_text) || line_text.contains(&source))
                {
                    continue;
                }
                if let Some(clipped) = intersect_rect(line.bbox, parent, width, height) {
                    matched.push(padded_within_parent(clipped, parent, width, height));
                }
            }
        }
        if matched.is_empty() {
            let fallback = if candidate.kind == "dialogue" {
                inset_rect(parent, width, height)
            } else {
                candidate.bbox
            };
            matched.push(padded_rect(fallback, width, height));
        }
        for rect in matched {
            if !regions
                .iter()
                .any(|existing| overlap_over_smaller(*existing, rect) >= 0.80)
            {
                regions.push(rect);
            }
        }
    }
    regions
}

fn intersect_rect(line: Rect, parent: Rect, width: u32, height: u32) -> Option<Rect> {
    let line = line.clip(width as f32, height as f32)?;
    let parent = parent.clip(width as f32, height as f32)?;
    Rect {
        x1: line.x1.max(parent.x1),
        y1: line.y1.max(parent.y1),
        x2: line.x2.min(parent.x2),
        y2: line.y2.min(parent.y2),
    }
    .clip(width as f32, height as f32)
}

fn padded_within_parent(rect: Rect, parent: Rect, width: u32, height: u32) -> Rect {
    intersect_rect(padded_rect(rect, width, height), parent, width, height).unwrap_or(rect)
}

fn inset_rect(rect: Rect, width: u32, height: u32) -> Rect {
    let rect = rect.clip(width as f32, height as f32).unwrap_or(rect);
    let inset_x = ((rect.x2 - rect.x1) * 0.08).min(12.0);
    let inset_y = ((rect.y2 - rect.y1) * 0.08).min(12.0);
    Rect {
        x1: rect.x1 + inset_x,
        y1: rect.y1 + inset_y,
        x2: rect.x2 - inset_x,
        y2: rect.y2 - inset_y,
    }
}

fn chapter_context(project: &Value, before_index: usize) -> Vec<(String, String)> {
    let mut context = Vec::new();
    if let Some(pages) = project.get("pages").and_then(Value::as_array) {
        for page in pages.iter().take(before_index) {
            if let Some(items) = page.get("bubbles").and_then(Value::as_array) {
                for item in items {
                    let source = item
                        .get("source_text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    let translated = item
                        .get("translation")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim();
                    if !source.is_empty() && !translated.is_empty() && source != translated {
                        context.push((source.to_owned(), translated.to_owned()));
                    }
                }
            }
        }
    }
    if context.len() > MAX_CONTEXT_PAIRS {
        context.drain(..context.len() - MAX_CONTEXT_PAIRS);
    }
    context
}

fn render_page(job: &Path, project: &Value, index: usize, cancel: &AtomicBool) -> Result<Value> {
    check_cancel(cancel)?;
    let page = project
        .get("pages")
        .and_then(Value::as_array)
        .and_then(|pages| pages.get(index))
        .ok_or_else(|| anyhow!("page {} is missing", index + 1))?;
    let image_path = resolve_page_image(job, page)?;
    let rendered = fukidashi_mcp::editor::render_editor_page(job, &image_path, project, index)
        .with_context(|| format!("render page {}", index + 1))?;
    rendered
        .get("state")
        .cloned()
        .ok_or_else(|| anyhow!("render page {} returned no project state", index + 1))
}

fn mark_page_complete(
    project: &mut Value,
    index: usize,
    settings: &crate::desktop_api::Settings,
) -> Result<()> {
    let page = project
        .get_mut("pages")
        .and_then(Value::as_array_mut)
        .and_then(|pages| pages.get_mut(index))
        .ok_or_else(|| anyhow!("page {} is missing after render", index + 1))?;
    page["desktop_auto"]["status"] = Value::String("complete".to_owned());
    page["desktop_auto"]["target"] = Value::String(settings.target.clone());
    let warnings = page
        .get("typeset_warnings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let warning_indices = warnings
        .iter()
        .filter_map(|warning| warning.get("bubble_index").and_then(Value::as_u64))
        .map(|value| value as usize)
        .collect::<Vec<_>>();
    if let Some(bubbles) = page.get_mut("bubbles").and_then(Value::as_array_mut) {
        for warning_index in warning_indices {
            if let Some(bubble) = bubbles.get_mut(warning_index) {
                bubble["needs_review"] = Value::Bool(true);
                bubble["flagged"] = Value::Bool(true);
            }
        }
    }
    Ok(())
}

fn ensure_vietnamese_font(job: &Path) -> Result<PathBuf> {
    let font = fukidashi_mcp::fonts::PATRICK_HAND_REGULAR;
    if !font.has_expected_sha256() {
        bail!("bundled Vietnamese fallback font failed its integrity check");
    }
    let assets = job.join("assets");
    fs::create_dir_all(&assets).context("create project font directory")?;
    let path = assets.join(font.file_name);
    if path.exists() {
        let bytes = fs::read(&path).context("read project Vietnamese font")?;
        if bytes != font.bytes {
            bail!(
                "project font path is occupied by a different file: {}",
                path.display()
            );
        }
    } else {
        let temporary =
            tempfile::NamedTempFile::new_in(&assets).context("stage project Vietnamese font")?;
        fs::write(temporary.path(), font.bytes).context("write project Vietnamese font")?;
        temporary
            .persist(&path)
            .map_err(|error| anyhow!("publish project Vietnamese font: {}", error.error))?;
    }
    fs::canonicalize(path).context("resolve project Vietnamese font")
}

fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Acquire) {
        bail!("automatic desktop pass canceled; completed pages are saved");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(
        id: &str,
        text: &str,
        bbox: Rect,
        confidence: f32,
        reading_order: usize,
    ) -> OcrRegion {
        OcrRegion {
            id: id.to_owned(),
            bbox,
            text: text.to_owned(),
            source_language: "ja".into(),
            script: "Japanese".into(),
            recognizer: "baberu-ocr".into(),
            confidence,
            uncertainty: 1.0 - confidence,
            detector_label: 0,
            detector_confidence: confidence,
            reading_order,
            vision_correction: fukidashi_mcp::vision::ocr::VisionCorrection {
                image_path: "page.png".into(),
                bbox,
                contract: "source-image-bbox",
            },
        }
    }

    #[test]
    fn splits_combined_utterances_only_for_separated_trusted_lines() {
        let bubble = region(
            "bubble-1",
            "あったまきちゃう！ 弟子のプリンーさい！",
            Rect {
                x1: 100.0,
                y1: 0.0,
                x2: 220.0,
                y2: 420.0,
            },
            0.55,
            0,
        );
        let first = region(
            "line-1",
            "あったまきちゃう！",
            Rect {
                x1: 100.0,
                y1: 0.0,
                x2: 210.0,
                y2: 260.0,
            },
            0.87,
            0,
        );
        let second = region(
            "line-2",
            "弟子のプリンーさい！",
            Rect {
                x1: 175.0,
                y1: 300.0,
                x2: 220.0,
                y2: 420.0,
            },
            0.55,
            1,
        );
        let analysis = PageAnalysis {
            source_language: "ja".into(),
            target_language: "vi".into(),
            bubbles: vec![bubble],
            text_lines: vec![first, second],
            unmatched_text: Vec::new(),
            translation_handoff: fukidashi_mcp::vision::ocr::TranslationHandoff {
                target_language: "vi".into(),
                status: "pending",
                items: Vec::new(),
            },
        };
        let selected = collect_candidates(&analysis, 300, 500);
        assert_eq!(
            selected
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["line-1", "line-2"]
        );
        assert!(selected.iter().all(|item| item.translate));
    }

    #[test]
    fn rejects_decorative_unmatched_regions_but_keeps_small_dialogue() {
        let valid = region(
            "line-valid",
            "放流！",
            Rect {
                x1: 700.0,
                y1: 700.0,
                x2: 756.0,
                y2: 800.0,
            },
            0.82,
            0,
        );
        let logo = region(
            "logo",
            "ナナの猫日記",
            Rect {
                x1: 20.0,
                y1: 20.0,
                x2: 700.0,
                y2: 250.0,
            },
            0.95,
            1,
        );
        let sidebar = region(
            "sidebar",
            "猫大好きそんな気がする",
            Rect {
                x1: 30.0,
                y1: 100.0,
                x2: 70.0,
                y2: 1000.0,
            },
            0.93,
            2,
        );
        assert!(eligible_unmatched(&valid, 900, 1200));
        assert!(!eligible_unmatched(&logo, 900, 1200));
        assert!(!eligible_unmatched(&sidebar, 900, 1200));
    }

    #[test]
    fn repeated_and_tiny_ocr_is_not_sent_for_translation() {
        let repeated = region(
            "bubble-repeat",
            "ねずみねずみねずみ",
            Rect {
                x1: 20.0,
                y1: 20.0,
                x2: 80.0,
                y2: 100.0,
            },
            0.88,
            0,
        );
        let tiny = region(
            "bubble-tiny",
            "はっ",
            Rect {
                x1: 20.0,
                y1: 20.0,
                x2: 36.0,
                y2: 35.0,
            },
            0.88,
            1,
        );
        let repeated_candidate =
            bubble_candidate(&repeated, None, "dialogue", 200, 200, false).unwrap();
        assert!(!repeated_candidate.translate);
        let candidate = bubble_candidate(&tiny, None, "dialogue", 200, 200, false).unwrap();
        assert!(!candidate.translate);
    }

    #[test]
    fn repeated_ocr_detection_uses_unicode_character_boundaries() {
        assert!(repeated_ocr("ねずみねずみねずみ"));
        assert!(!repeated_ocr("ねずみが逃げた"));
    }

    #[test]
    fn repeated_parent_recovers_one_trusted_text_line() {
        let bubble = region(
            "bubble",
            "word word",
            Rect {
                x1: 100.0,
                y1: 100.0,
                x2: 260.0,
                y2: 260.0,
            },
            0.46,
            0,
        );
        let line = region(
            "line",
            "word",
            Rect {
                x1: 140.0,
                y1: 150.0,
                x2: 220.0,
                y2: 190.0,
            },
            0.78,
            0,
        );

        let lines = [line];
        let matched = split_distinct_lines(&bubble, &lines);
        assert_eq!(matched.len(), 1);
        let candidate =
            bubble_candidate(matched[0], Some(bubble.bbox), "dialogue", 400, 400, true).unwrap();
        assert_eq!(candidate.source, "word");
        assert!(candidate.translate);

        let analysis = PageAnalysis {
            source_language: "ja".into(),
            target_language: "vi".into(),
            bubbles: vec![bubble],
            text_lines: lines.to_vec(),
            unmatched_text: Vec::new(),
            translation_handoff: fukidashi_mcp::vision::ocr::TranslationHandoff {
                target_language: "vi".into(),
                status: "pending",
                items: Vec::new(),
            },
        };
        let selected = collect_candidates(&analysis, 400, 400);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].source, "word");
    }

    #[test]
    fn mostly_non_overlapping_lines_survive_a_mixed_parent_box() {
        let bubble = region(
            "bubble",
            "firstphrase secondphrase",
            Rect {
                x1: 336.0,
                y1: 24.0,
                x2: 455.0,
                y2: 233.0,
            },
            0.41,
            0,
        );
        let first = region(
            "line-first",
            "firstphrase",
            Rect {
                x1: 336.0,
                y1: 24.0,
                x2: 455.0,
                y2: 233.0,
            },
            0.31,
            0,
        );
        let second = region(
            "line-second",
            "secondphrase",
            Rect {
                x1: 281.0,
                y1: 84.0,
                x2: 348.0,
                y2: 309.0,
            },
            0.65,
            1,
        );

        let lines = [first, second];
        let matched = split_distinct_lines(&bubble, &lines);
        assert_eq!(matched.len(), 2);
        assert!(
            !bubble_candidate(matched[0], Some(bubble.bbox), "dialogue", 600, 400, true)
                .unwrap()
                .translate
        );
        assert!(
            bubble_candidate(matched[1], Some(bubble.bbox), "dialogue", 600, 400, true)
                .unwrap()
                .translate
        );
    }

    #[test]
    fn short_japanese_dialogue_can_translate_and_low_confidence_is_preserved() {
        let short = region(
            "short",
            "\u{308f}",
            Rect {
                x1: 20.0,
                y1: 20.0,
                x2: 80.0,
                y2: 100.0,
            },
            0.88,
            0,
        );
        assert!(
            bubble_candidate(&short, None, "dialogue", 200, 200, false)
                .unwrap()
                .translate
        );
        assert!(eligible_unmatched(&short, 200, 200));

        let uncertain = region(
            "uncertain",
            "\u{3042}\u{306a}\u{305f}\u{306f}\u{3069}\u{3053}\u{304b}\u{3089}",
            Rect {
                x1: 20.0,
                y1: 20.0,
                x2: 100.0,
                y2: 120.0,
            },
            0.31,
            1,
        );
        let candidate = bubble_candidate(&uncertain, None, "dialogue", 200, 200, false).unwrap();
        assert!(!candidate.translate);
        assert_eq!(
            candidate.source,
            "\u{3042}\u{306a}\u{305f}\u{306f}\u{3069}\u{3053}\u{304b}\u{3089}"
        );
    }

    #[test]
    fn cleaning_uses_text_line_clipped_to_parent_not_whole_bubble() {
        let parent = Rect {
            x1: 100.0,
            y1: 100.0,
            x2: 300.0,
            y2: 300.0,
        };
        let line_bbox = Rect {
            x1: 90.0,
            y1: 140.0,
            x2: 170.0,
            y2: 180.0,
        };
        let candidate = Candidate {
            id: "line".into(),
            source: "dialogue".into(),
            bbox: line_bbox,
            bubble_bbox: Some(parent),
            confidence: 0.9,
            reading_order: 0,
            kind: "dialogue",
            translate: true,
        };
        let line = region("line", "dialogue", line_bbox, 0.9, 0);

        let regions = cleaning_regions(&[candidate], &[line], 400, 400);
        assert_eq!(regions.len(), 1);
        assert!(regions[0].x1 >= parent.x1 && regions[0].y1 >= parent.y1);
        assert!(regions[0].x2 <= parent.x2 && regions[0].y2 <= parent.y2);
        assert!(regions[0].x2 - regions[0].x1 < parent.x2 - parent.x1);
        assert!(regions[0].y2 - regions[0].y1 < parent.y2 - parent.y1);
    }

    #[test]
    fn unmatched_identical_text_is_deduplicated_only_when_boxes_overlap() {
        let first = region(
            "line-first",
            "放流！",
            Rect {
                x1: 700.0,
                y1: 700.0,
                x2: 756.0,
                y2: 800.0,
            },
            0.82,
            0,
        );
        let far_repeat = region(
            "line-far-repeat",
            "放流！",
            Rect {
                x1: 500.0,
                y1: 700.0,
                x2: 556.0,
                y2: 800.0,
            },
            0.82,
            1,
        );
        let overlapping_repeat = region(
            "line-overlap-repeat",
            "放流！",
            Rect {
                x1: 702.0,
                y1: 704.0,
                x2: 754.0,
                y2: 796.0,
            },
            0.82,
            2,
        );
        let analysis = PageAnalysis {
            source_language: "ja".into(),
            target_language: "vi".into(),
            bubbles: Vec::new(),
            text_lines: Vec::new(),
            unmatched_text: vec![first, far_repeat, overlapping_repeat],
            translation_handoff: fukidashi_mcp::vision::ocr::TranslationHandoff {
                target_language: "vi".into(),
                status: "pending",
                items: Vec::new(),
            },
        };

        let selected = collect_candidates(&analysis, 900, 1200);
        assert_eq!(
            selected
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["line-first", "line-far-repeat"]
        );
    }
}
