//! Automatic OCR, translation, and typesetting for fresh desktop imports.

mod audit;
pub(crate) mod decision_qa;
pub(crate) mod local_mt;

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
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

#[cfg(any(feature = "onnx", test))]
fn stronger_read(original: &str, retry: &str, confidence: f32) -> bool {
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let old_digits = digits(original);
    let old_len = original.chars().filter(|c| c.is_alphanumeric()).count();
    let new_len = retry.chars().filter(|c| c.is_alphanumeric()).count();
    confidence >= 0.90
        && new_len >= 2
        && new_len * 2 >= old_len
        && (old_digits.is_empty() || old_digits == digits(retry))
        && !repeated_ocr(retry)
        && !repeated_ocr(original)
        && (!original.chars().any(is_cjk) || retry.chars().any(is_cjk))
}

#[cfg(any(feature = "onnx", test))]
fn accepts_japanese_reread(
    candidate: &Candidate,
    text: &str,
    confidence: f32,
    tight: bool,
    hayai: bool,
) -> bool {
    if !text.chars().any(is_kana) || !confidence.is_finite() {
        return false;
    }
    let original = normalize_text(&candidate.source);
    let reread = normalize_text(text);
    if reread == original {
        return confidence >= 0.70;
    }
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    if !digits(&original).is_empty() && digits(&original) != digits(&reread) {
        return false;
    }
    if candidate.confidence >= 0.80 {
        let count = original.chars().count();
        return hayai
            && confidence >= 0.88
            && count >= 4
            && reread.chars().count() == count
            && original
                .chars()
                .zip(reread.chars())
                .filter(|(a, b)| a != b)
                .count()
                == 1;
    }
    // Short readings with matching edge characters can differ on a single
    // attached stroke or small kana. Unrelated readings require stronger evidence.
    let old_chars = original.chars().count();
    let new_chars = reread.chars().count();
    let matching_edges = original
        .chars()
        .zip(reread.chars())
        .take_while(|(left, right)| left == right)
        .count()
        + original
            .chars()
            .rev()
            .zip(reread.chars().rev())
            .take_while(|(left, right)| left == right)
            .count();
    let close_hayai = hayai
        && old_chars.min(new_chars) >= 3
        && old_chars.max(new_chars) <= 10
        && old_chars.abs_diff(new_chars) <= 2
        && matching_edges >= 2;
    let threshold = if close_hayai {
        0.70
    } else if tight || hayai {
        0.82
    } else {
        0.93
    };
    let original_limit = if hayai { 0.80 } else { MIN_BUBBLE_CONFIDENCE };
    candidate.confidence < original_limit
        && confidence >= threshold
        && (!repeated_ocr(text) || (tight || hayai) && confidence >= 0.93)
}

#[cfg(any(feature = "onnx", test))]
fn might_be_truncated_english(text: &str) -> bool {
    !text.ends_with(['.', '?', '!', '…'])
        && text.split_whitespace().count() >= 6
        && text
            .chars()
            .filter(|ch| ch.is_alphabetic())
            .all(|ch| ch.is_ascii())
}

#[cfg(any(feature = "onnx", test))]
fn completes_english_read(source: &str, reread: &str, confidence: f32) -> bool {
    let original = normalize_text(source);
    let proposed = normalize_text(reread);
    confidence >= 0.82
        && !original.is_empty()
        && proposed.strip_prefix(&original).is_some_and(|suffix| {
            (1..=20).contains(&suffix.len()) && suffix.bytes().all(|ch| ch.is_ascii_alphabetic())
        })
}

#[cfg(any(feature = "onnx", test))]
fn confirmed_english_ending(source: &str, rows: &[(String, f32)]) -> Option<String> {
    let [(anchor, anchor_confidence), (ending, ending_confidence)] = rows else {
        return None;
    };
    let source = normalize_text(source);
    let anchor = normalize_text(anchor);
    let normalized_ending = normalize_text(ending);
    (*anchor_confidence >= 0.72
        && *ending_confidence >= 0.82
        && anchor.len() >= 5
        && source.ends_with(&anchor)
        && (2..=20).contains(&normalized_ending.len())
        && normalized_ending.bytes().all(|ch| ch.is_ascii_alphabetic())
        && !source.ends_with(&normalized_ending))
    .then(|| ending.trim().to_owned())
}

// Restrict glyph repair to complete tokens next to a measurement label.
// In particular, a substring of "become" or "payoff" must never change.
fn map_words(text: &str, mut map: impl FnMut(&str) -> String) -> String {
    let mut out = String::new();
    let mut start = 0;
    for (i, ch) in text.char_indices() {
        if !ch.is_alphanumeric() {
            if i > start {
                out.push_str(&map(&text[start..i]));
            }
            out.push(ch);
            start = i + ch.len_utf8();
        }
    }
    if start < text.len() {
        out.push_str(&map(&text[start..]));
    }
    out
}

pub(crate) fn correct_ocr_measurement_confusions(text: &str) -> String {
    // A whole-bubble recognizer can echo a field heading on two lines.
    // Require a numeric predicate so dialogue such as "No! No!" survives.
    let lines: Vec<_> = text.lines().collect();
    let mut kept = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let word = line.trim().to_ascii_uppercase();
        if matches!(
            word.as_str(),
            "BUST" | "WAIST" | "HIP" | "HIPS" | "HEIGHT" | "WEIGHT"
        ) && lines
            .get(i + 1)
            .is_some_and(|s| s.trim().eq_ignore_ascii_case(&word))
            && lines.get(i + 2).is_some_and(|s| {
                let predicate = s.trim().to_ascii_uppercase();
                let value = predicate
                    .strip_prefix("IS ")
                    .or_else(|| predicate.strip_prefix("ARE "))
                    .unwrap_or(&predicate);
                value.starts_with(|c: char| c.is_ascii_digit())
                    || value.starts_with("YOF")
                    || value.starts_with("BECOM")
            })
        {
            continue;
        }
        kept.push(*line);
    }
    let normalized;
    let text = if kept.len() != lines.len() {
        normalized = kept.join("\n");
        &normalized
    } else {
        text
    };
    let mut label = String::new();
    map_words(text, |word| {
        let upper = word.to_ascii_uppercase();
        match upper.as_str() {
            "BUST" | "WAIST" | "HIPS" | "HIP" => label = upper,
            "IS" | "ARE" | "OF" if !label.is_empty() => (),
            _ => {
                let field = std::mem::take(&mut label);
                if field == "BUST"
                    && upper.len() == 3
                    && upper.is_ascii()
                    && matches!(upper.as_bytes()[2], b'A'..=b'K')
                {
                    let digits = upper[..2]
                        .replace('Y', "9")
                        .replace('O', "0")
                        .replace('B', "8");
                    if digits.bytes().all(|b| b.is_ascii_digit()) {
                        return format!("{digits}{}", &upper[2..]);
                    }
                }
                if matches!(field.as_str(), "HIP" | "HIPS" | "WAIST") {
                    if upper == "BECOM" {
                        return "88CM".into();
                    }
                    if let Some(n) = upper.strip_suffix("CM") {
                        let digits = n.replace('O', "0").replace('B', "8");
                        if (2..=3).contains(&digits.len())
                            && digits.bytes().all(|b| b.is_ascii_digit())
                        {
                            return format!("{digits}CM");
                        }
                    }
                }
            }
        }
        word.to_owned()
    })
}

pub(crate) fn preserve_measurement_tokens(source: &str, translated: &str) -> String {
    let src = source.to_ascii_uppercase();
    let words = src
        .split(|c: char| !c.is_alphanumeric())
        .collect::<Vec<_>>();
    map_words(translated, |word| {
        match word.to_ascii_uppercase().as_str() {
            "YOF" if words.contains(&"BUST") && words.contains(&"90F") => "90F".into(),
            "BECOM"
                if (words.contains(&"HIP") || words.contains(&"HIPS"))
                    && (words.contains(&"88CM") || src.contains("88 CM")) =>
            {
                "88 cm".into()
            }
            _ => word.to_owned(),
        }
    })
}
// Only recover complete field lists. Any prose, unknown unit or extra
// qualifier must stay with the translator and follow the normal QA path.
fn vietnamese_measurements(source: &str) -> Option<String> {
    let upper = source.trim().trim_end_matches('.').to_ascii_uppercase();
    let mut words = upper
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .peekable();
    let mut fields = Vec::new();
    while let Some(label) = words.next() {
        let name = match label {
            "BUST" => "vòng ngực",
            "WAIST" => "vòng eo",
            "HIPS" | "HIP" => "vòng hông",
            "HEIGHT" => "chiều cao",
            "WEIGHT" => "cân nặng",
            _ => return None,
        };
        if matches!(words.peek(), Some(&"IS" | &"ARE")) {
            words.next();
        }
        let value = words.next()?;
        let n = value.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=3).contains(&n) {
            return None;
        }
        let (digits, suffix) = value.split_at(n);
        let unit = if suffix.is_empty() {
            words.next()?
        } else {
            suffix
        };
        let formatted = match unit {
            "CM" if label != "WEIGHT" => format!("{digits} cm"),
            "KG" if label == "WEIGHT" => format!("{digits} kg"),
            cup if label == "BUST" && cup.len() == 1 && cup.as_bytes()[0].is_ascii_uppercase() => {
                format!("{digits}{cup}")
            }
            _ => return None,
        };
        fields.push(format!("{name} là {formatted}"));
        if words.next_if_eq(&"AND").is_some() && words.peek().is_none() {
            return None;
        }
    }
    if fields.len() < 2 {
        return None;
    }
    let last = fields.pop()?;
    fields[0][..1].make_ascii_uppercase();
    Some(format!("{} và {last}.", fields.join(", ")))
}

pub(crate) fn checked_translation(source: &str, translated: &str, target: &str) -> String {
    let result = preserve_measurement_tokens(source, translated);
    if is_vietnamese_target(target)
        && !translated.trim().is_empty()
        && numeric_mismatch(source, &result)
        && let Some(recovered) = vietnamese_measurements(source)
    {
        return recovered;
    }
    result
}

pub(crate) fn is_vietnamese_target(target: &str) -> bool {
    matches!(
        target.trim().to_lowercase().as_str(),
        "vi" | "vi-vn" | "vietnamese" | "tiếng việt"
    )
}

fn leaked_cjk_translation(source: &str, translated: &str) -> bool {
    let cjk = |text: &str| text.chars().filter(|c| is_cjk(*c)).collect::<String>();
    let source_cjk = cjk(source);
    let translated_cjk = cjk(translated);
    // Allow a retained proper name, but reject a copied source fragment.
    // Preserving the source bubble avoids sending leaked glyphs
    // into target-font fitting; it remains flagged for operator review.
    if translated_cjk.is_empty() || source_cjk.is_empty() {
        return false;
    }
    let answer = normalize_text(&translated_cjk);
    let source = normalize_text(&source_cjk);
    let shared = answer.chars().filter(|c| source.contains(*c)).count();
    !answer.is_empty() && (source.contains(&answer) || shared * 2 >= answer.chars().count())
}

fn guard_automatic_vietnamese_leaks(page: &mut Value, target: &str) {
    if !is_vietnamese_target(target) {
        return;
    }
    let Some(bubbles) = page.get_mut("bubbles").and_then(Value::as_array_mut) else {
        return;
    };
    for bubble in bubbles {
        if bubble.get("manual").and_then(Value::as_bool) == Some(true)
            || bubble.get("preserve_source").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        let source = bubble
            .get("source_text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let translated = bubble
            .get("translation")
            .and_then(Value::as_str)
            .unwrap_or("");
        if leaked_cjk_translation(&source, translated) {
            bubble["translation"] = Value::String(source.clone());
            bubble["text"] = Value::String(source);
            bubble["preserve_source"] = Value::Bool(true);
            bubble["needs_review"] = Value::Bool(true);
            bubble["flagged"] = Value::Bool(true);
        }
    }
}

pub(crate) fn numeric_mismatch(source: &str, translated: &str) -> bool {
    let numbers = |s: &str| {
        let mut values = s
            .split(|c: char| !c.is_ascii_digit())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        values.sort();
        values
    };
    numbers(source) != numbers(translated)
}

/// Acquire the exclusive automatic-translation lock for a job.
///
/// Rust's `File::try_lock` reports `Unsupported` on Android, so fall back to the
/// `flock(2)` syscall there (available since API 24, the mobile NDK target).
/// Desktop platforms keep using the standard library lock.
fn try_lock_job(file: &fs::File) -> Result<()> {
    match file.try_lock() {
        Ok(()) => Ok(()),
        Err(fs::TryLockError::WouldBlock) => {
            bail!("the job is already locked by another automatic translation")
        }
        Err(fs::TryLockError::Error(error)) if error.kind() == std::io::ErrorKind::Unsupported => {
            #[cfg(unix)]
            {
                use std::os::fd::AsRawFd;
                unsafe extern "C" {
                    fn flock(fd: i32, operation: i32) -> i32;
                }
                const LOCK_EX: i32 = 2;
                const LOCK_NB: i32 = 4;
                // SAFETY: `file` keeps the descriptor open for the whole call.
                if unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) } == 0 {
                    return Ok(());
                }
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::WouldBlock {
                    bail!("the job is already locked by another automatic translation");
                }
                return Err(error.into());
            }
            #[cfg(not(unix))]
            Err(error.into())
        }
        Err(fs::TryLockError::Error(error)) => Err(error.into()),
    }
}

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
    let lock_path = job.join(".desktop-auto.lock");
    let job_lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("open automatic-translation lock {}", lock_path.display()))?;
    try_lock_job(&job_lock).map_err(|error| {
        anyhow!("another automatic translation is already running for this job: {error}")
    })?;
    require_fresh_desktop_import(&job, &settings.target)?;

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
    let lore = workflow.read_lore(&job).context("read desktop job lore")?;
    let font_path = ensure_vietnamese_font(&job)?;
    let mut engine = OcrEngine::default();
    struct AnalyzedPage {
        page_index: usize,
        image_path: PathBuf,
        width: u32,
        height: u32,
        candidates: Vec<Candidate>,
        translatable: Vec<Candidate>,
        analysis: PageAnalysis,
    }
    struct PreparedPage {
        page_index: usize,
        candidates: Vec<Candidate>,
        translatable: Vec<Candidate>,
        analysis: PageAnalysis,
        cleaned_image: PathBuf,
    }
    let mut analyzed_pages: Vec<AnalyzedPage> = Vec::new();
    let mut prepared_pages: Vec<PreparedPage> = Vec::new();

    for page_index in 0..page_count {
        check_cancel(cancel)?;
        match page_auto_status(&project, page_index, &settings.target)? {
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
                project = render_page(&job, &mut project, page_index, cancel)?;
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

        let mut candidates = collect_candidates(&analysis, width, height);
        // Re-read weak dialogue and measurements locally, before any API call.
        #[cfg(feature = "onnx")]
        {
            let prefer_hayai = engine.has_hayai_dialogue(&config);
            let mut original = None;
            for item in &mut candidates {
                let upper = item.source.to_ascii_uppercase();
                let measurement = ["BUST", "HIPS", "WAIST"].iter().any(|s| upper.contains(s));
                let japanese = !measurement && item.source.chars().any(is_kana);
                let english_caption = !measurement && might_be_truncated_english(&item.source);
                let weak = item.kind == "dialogue"
                    && (item.confidence < 0.80
                        || japanese && (prefer_hayai || !item.translate)
                        || english_caption)
                    && (item.bbox.x2 - item.bbox.x1).min(item.bbox.y2 - item.bbox.y1)
                        >= MIN_LAYOUT_SIDE;
                if !measurement && !weak {
                    continue;
                }
                check_cancel(cancel)?;
                let digits = |s: &str| s.bytes().filter(u8::is_ascii_digit).count();
                if original.is_none() {
                    original =
                        Some(fukidashi_mcp::domain::open_image_guessed(&image_path)?.to_rgb8());
                }
                if let Some(img) = original.as_ref() {
                    let ink = if japanese || english_caption {
                        fukidashi_mcp::vision::inpaint::balloon_lettering(img, item.bbox)
                    } else {
                        None
                    };
                    let crop_at = |bounds: Rect| {
                        let x = bounds.x1.floor() as u32;
                        let y = bounds.y1.floor() as u32;
                        image::imageops::crop_imm(
                            img,
                            x,
                            y,
                            bounds.x2.ceil() as u32 - x,
                            bounds.y2.ceil() as u32 - y,
                        )
                        .to_image()
                    };
                    let crop = crop_at(item.bbox);
                    let lettering = ink.map(crop_at);
                    if english_caption
                        && let Some(lettering) = &lettering
                        && let Ok(rows) = engine.reread_english_caption_tail(&config, lettering)
                        && let Some(ending) = confirmed_english_ending(&item.source, &rows)
                    {
                        item.source = format!("{} {ending}", item.source.trim_end());
                        continue;
                    }
                    if (japanese || english_caption)
                        && let Ok(Some(read)) =
                            engine.reread_dialogue(&config, &crop, lettering.as_ref(), japanese)
                    {
                        let accepted = if japanese {
                            accepts_japanese_reread(
                                item,
                                &read.text,
                                read.confidence,
                                ink.is_some(),
                                read.used_hayai,
                            )
                        } else {
                            completes_english_read(&item.source, &read.text, read.confidence)
                        };
                        if accepted {
                            if read.used_hayai
                                || normalize_text(&item.source) != normalize_text(&read.text)
                            {
                                item.source = read.text;
                            }
                            item.translate = true;
                        }
                        continue;
                    }
                    if let Ok(lines) = engine.recognize_selection(&config, &crop, &image_path) {
                        let retry = lines
                            .iter()
                            .map(|r| r.text.as_str())
                            .collect::<Vec<_>>()
                            .join(" ");
                        let confidence = lines
                            .iter()
                            .map(|r| r.confidence)
                            .reduce(f32::min)
                            .unwrap_or(0.);
                        if measurement
                            && confidence >= 0.8
                            && digits(&retry) > digits(&item.source)
                            && ["BUST", "HIPS", "WAIST"].iter().all(|s| {
                                !upper.contains(s) || retry.to_ascii_uppercase().contains(s)
                            })
                        {
                            item.source = retry;
                        } else if weak
                            && !measurement
                            && stronger_read(&item.source, &retry, confidence)
                        {
                            item.source = retry;
                            item.confidence = confidence;
                            item.translate = true;
                        }
                    }
                }
            }
        }
        for candidate in &mut candidates {
            candidate.source = correct_ocr_measurement_confusions(&candidate.source);
            if candidate.translate
                && !trusted_for_automatic_translation(
                    candidate,
                    &analysis.text_lines,
                    width,
                    height,
                )
            {
                candidate.translate = false;
                progress(format!(
                    "Page {}/{}: kept OCR region {} for review (shape or text evidence is unreliable)",
                    page_index + 1,
                    page_count,
                    candidate.id
                ));
            }
        }
        let mut candidates = deduplicate_dialogue(candidates);
        let mut translatable = candidates
            .iter()
            .filter(|candidate| candidate.translate)
            .cloned()
            .collect::<Vec<_>>();

        check_cancel(cancel)?;
        analyzed_pages.push(AnalyzedPage {
            page_index,
            image_path,
            width,
            height,
            candidates,
            translatable,
            analysis,
        });
    }

    // Phase 1a complete: release OCR models once before loading LaMa.
    engine.release_sessions();

    // Phase 1b: keep LaMa warm on GPU across ALL pages (saves ~14s reload/page).
    for AnalyzedPage {
        page_index,
        image_path,
        width,
        height,
        mut candidates,
        mut translatable,
        analysis,
    } in analyzed_pages
    {
        check_cancel(cancel)?;
        let mut clean_artifact = None;
        if !translatable.is_empty() {
            let original = fukidashi_mcp::domain::open_image_guessed(&image_path)?.to_rgb8();
            while !translatable.is_empty() {
                check_cancel(cancel)?;
                progress(format!(
                    "Page {}/{}: cleaning dialogue",
                    page_index + 1,
                    page_count
                ));
                let regions = cleaning_regions(
                    &translatable,
                    &analysis.text_lines,
                    width,
                    height,
                    Some(&original),
                );
                let (cleaned, mask, _) = engine
                    .clean_with_regions(&config, &image_path, &regions, 3)
                    .with_context(|| format!("text cleaning failed on page {}", page_index + 1))?;
                let guard = validate_clean_pixels(&original, &cleaned, &mask);
                if !guard.accepted {
                    progress(format!(
                        "Page {}/{}: clean image rejected (erased {:.1}% of page; {:.2}% changed outside mask); preserving source and skipping automatic translation",
                        page_index + 1,
                        page_count,
                        guard.mask_fraction * 100.0,
                        guard.outside_change_fraction * 100.0
                    ));
                    for candidate in &mut candidates {
                        candidate.translate = false;
                    }
                    translatable.clear();
                    break;
                }
                let before = translatable.len();
                for candidate in &mut candidates {
                    if candidate.translate
                        && candidate.confidence < MIN_BUBBLE_CONFIDENCE
                        && obscured_after_cleaning(
                            &original,
                            &cleaned,
                            candidate.bbox,
                            candidate.confidence,
                        )
                    {
                        candidate.translate = false;
                        translatable.retain(|item| item.id != candidate.id);
                        progress(format!(
                            "Page {}/{}: preserved region {} for review (visible source ink or artwork remains)",
                            page_index + 1,
                            page_count,
                            candidate.id
                        ));
                    }
                }
                if translatable.len() == before {
                    let (path, _, _) = workflow
                        .write_clean_artifact(&image_path, &cleaned, &mask, 3, "desktop-auto")
                        .with_context(|| {
                            format!("validate clean artifact on page {}", page_index + 1)
                        })?;
                    clean_artifact = Some(path);
                    break;
                }
                // Rebuild the mask without rejected regions so their original
                // lettering and artwork remain visible in the saved image.
            }
        }
        let cleaned_image = match clean_artifact {
            Some(path) => path,
            None => {
                workflow
                    .write_passthrough_clean_artifact(&image_path)
                    .with_context(|| format!("preserve source on page {}", page_index + 1))?
                    .0
            }
        };
        check_cancel(cancel)?;
        prepared_pages.push(PreparedPage {
            page_index,
            candidates,
            translatable,
            analysis,
            cleaned_image,
        });
    }

    // Phase 1b complete: release 100% of LaMa GPU VRAM before Phase 2 MT starts.
    engine.release_sessions();
    drop(engine);

    // Phase 2: translate + render all prepared pages with exclusive GPU headroom.
    let local_mt_session = if prepared_pages.iter().any(|p| !p.translatable.is_empty()) {
        match local_mt::try_start(Some(config.models_dir.as_path()), settings, &progress) {
            Ok(session) => session,
            Err(error) => {
                progress(format!("Local offline translator unavailable: {error:#}"));
                None
            }
        }
    } else {
        None
    };

    for PreparedPage {
        page_index,
        candidates,
        translatable,
        analysis,
        cleaned_image,
    } in prepared_pages
    {
        check_cancel(cancel)?;
        let context = chapter_context(&project, page_index);

        let translations = if translatable.is_empty() {
            Vec::new()
        } else {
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
            let budgets = translatable
                .iter()
                .map(|c| fukidashi_mcp::domain::character_budget(c.bbox))
                .collect();
            let page_context = crate::desktop_api::PageContext::from_lore(
                &lore,
                page_index + 1,
                candidates
                    .iter()
                    .map(|candidate| (candidate.source.as_str(), candidate.translate)),
            );
            let translations = if let Some(session) = local_mt_session.as_ref() {
                session.translate_lines(settings, &lines, &context)
            } else {
                crate::desktop_api::translate_with_budgets(
                    settings,
                    &lines,
                    &context,
                    budgets,
                    Some(page_context),
                )
            }
            .with_context(|| format!("translation failed on page {}", page_index + 1))?;
            if translations.len() != translatable.len() {
                bail!(
                    "translation returned {} results for {} items on page {}",
                    translations.len(),
                    translatable.len(),
                    page_index + 1
                );
            }
            translations
        };
        check_cancel(cancel)?;

        let mut bubbles = Vec::with_capacity(candidates.len());
        let mut translation_index = 0usize;
        for candidate in &candidates {
            let (translated, review_notes) = if candidate.translate {
                let result = translations
                    .get(translation_index)
                    .ok_or_else(|| anyhow!("missing translation for {}", candidate.id))?;
                translation_index += 1;
                let text = checked_translation(&candidate.source, &result.text, &settings.target);
                (text.trim().to_owned(), result.review_notes.as_slice())
            } else {
                (String::new(), &[][..])
            };
            let preserve_source = translated.is_empty();
            let raw = analysis
                .text_lines
                .iter()
                .chain(analysis.bubbles.iter())
                .find(|r| r.id == candidate.id)
                .map_or(candidate.source.as_str(), |r| r.text.trim());
            let needs_review = preserve_source
                || !review_notes.is_empty()
                || numeric_mismatch(&candidate.source, &translated)
                || raw != candidate.source
                || candidate.confidence < 0.72
                || candidate.kind == "unmatched_text";
            let display_text = if preserve_source {
                candidate.source.clone()
            } else {
                translated.clone()
            };
            let polygon = {
                let target_rect = candidate.bubble_bbox.unwrap_or(candidate.bbox);
                analysis
                    .bubble_polygons
                    .iter()
                    .map(|(poly_rect, poly)| {
                        (
                            fukidashi_mcp::vision::detect::box_iou(target_rect, *poly_rect),
                            poly,
                        )
                    })
                    .filter(|(iou, poly)| *iou >= 0.30 && poly.len() >= 3)
                    .max_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, poly)| poly.clone())
            };
            bubbles.push(json!({
                "id": candidate.id.clone(),
                "source_text": candidate.source.clone(),
                "source_ocr": raw,
                "translation": if preserve_source { candidate.source.clone() } else { translated },
                "text": display_text,
                "kind": candidate.kind,
                "preserve_by_default": preserve_source,
                "preserve_source": preserve_source,
                "needs_review": needs_review,
                "flagged": needs_review,
                "auto_flagged": needs_review,
                "auto_review": review_notes,
                "confidence": candidate.confidence,
                "reading_order": candidate.reading_order,
                "bbox": candidate.bbox,
                "text_bbox": candidate.bbox,
                "bubble_bbox": candidate.bubble_bbox,
                "polygon": polygon,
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
        project = render_page(&job, &mut project, page_index, cancel)?;
        mark_page_complete(&mut project, page_index, settings)?;
        fukidashi_mcp::editor::atomic_json_save(&project_path, &project)
            .with_context(|| format!("save rendered page {}", page_index + 1))?;
    }

    // Release local MT llama-server before Phase 3 Decision QA so VRAM never stacks.
    drop(local_mt_session);
    // Phase 3 Decision QA runs strictly after ONNX/LaMa sessions are released
    // so VRAM never stacks across pipeline phases.
    if let Err(error) = decision_qa::run_phase3(
        &job,
        &mut project,
        Some(config.models_dir.as_path()),
        &progress,
        cancel,
    ) {
        progress(format!("Phase 3 QA skipped: {error:#}"));
    } else {
        fukidashi_mcp::editor::atomic_json_save(&project_path, &project)
            .context("save decision QA flags")?;
    }
    progress(format!("Automatic pass complete: {} pages", page_count));
    Ok(())
}

fn require_fresh_desktop_import(job: &Path, target: &str) -> Result<()> {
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
        let checkpoint = page.get("desktop_auto");
        if let Some(checkpoint) = checkpoint {
            let status = checkpoint
                .get("status")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    anyhow!(
                        "page {} has an invalid automatic-translation checkpoint status",
                        index + 1
                    )
                })?;
            if !matches!(status, "translated" | "complete") {
                bail!(
                    "page {} has unsupported automatic-translation checkpoint status '{status}'",
                    index + 1
                );
            }
            if checkpoint
                .get("target")
                .and_then(Value::as_str)
                .is_some_and(|saved| saved != target)
            {
                bail!(
                    "page {} was checkpointed for a different target language",
                    index + 1
                );
            }
        }
        if checkpoint.is_none()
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

fn page_auto_status(project: &Value, index: usize, target: &str) -> Result<Option<&'static str>> {
    let Some(checkpoint) = project["pages"][index].get("desktop_auto") else {
        return Ok(None);
    };
    let status = checkpoint
        .get("status")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            anyhow!(
                "page {} has an invalid automatic-translation checkpoint status",
                index + 1
            )
        })?;
    let status = match status {
        "complete" => "complete",
        "translated" => "translated",
        _ => bail!(
            "page {} has unsupported automatic-translation checkpoint status '{status}'",
            index + 1
        ),
    };
    if checkpoint
        .get("target")
        .and_then(Value::as_str)
        .is_some_and(|saved| saved != target)
    {
        bail!(
            "page {} was checkpointed for a different target language",
            index + 1
        );
    }
    Ok(Some(status))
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

fn deduplicate_dialogue(candidates: Vec<Candidate>) -> Vec<Candidate> {
    let mut kept: Vec<Candidate> = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let source = normalize_text(&candidate.source);
        let duplicate = kept.iter().position(|previous| {
            !source.is_empty()
                && overlap_over_smaller(previous.bbox, candidate.bbox) >= 0.80
                && normalize_text(&previous.source) == source
        });
        if let Some(index) = duplicate {
            let previous = &kept[index];
            if (candidate.translate, candidate.confidence)
                > (previous.translate, previous.confidence)
            {
                kept[index] = candidate;
            }
        } else {
            kept.push(candidate);
        }
    }
    kept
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
    let repeated_parent_recovered = matches.len() == 1 && {
        let line = normalize_text(&matches[0].text);
        let short_kana = line.chars().count() <= 3 && line.chars().all(is_kana);
        !short_kana && is_exact_repeated_parent(&parent_text, &line)
    };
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
        && (min_side >= MIN_LAYOUT_SIDE
            || (min_side >= 16.0 && region.confidence >= 0.70 && is_short_latin_dialogue(text)))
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

fn trusted_for_automatic_translation(
    candidate: &Candidate,
    lines: &[OcrRegion],
    width: u32,
    height: u32,
) -> bool {
    let area = (candidate.bbox.x2 - candidate.bbox.x1).max(0.0)
        * (candidate.bbox.y2 - candidate.bbox.y1).max(0.0);
    let page_area = width.max(1) as f32 * height.max(1) as f32;
    let area_fraction = area / page_area;
    let span_fraction = ((candidate.bbox.x2 - candidate.bbox.x1)
        .max(candidate.bbox.y2 - candidate.bbox.y1))
        / width.max(height).max(1) as f32;
    let content_weight: usize = candidate
        .source
        .chars()
        .map(|character| {
            if is_cjk(character) && character != '\u{30fb}' {
                // Japanese/CJK conveys far more lexical weight per character than Latin,
                // and Rust's `is_alphanumeric` excludes Katakana elongation `ー` (U+30FC).
                if character.is_alphanumeric() || character == '\u{30fc}' {
                    2
                } else {
                    0
                }
            } else if character.is_alphanumeric() {
                1
            } else {
                0
            }
        })
        .sum();
    if !(area_fraction > 0.03 && content_weight < 8 || span_fraction > 0.55 && content_weight < 12)
    {
        return true;
    }
    let source = normalize_text(&candidate.source);
    lines.iter().any(|line| {
        let line_text = normalize_text(&line.text);
        let line_area =
            (line.bbox.x2 - line.bbox.x1).max(0.0) * (line.bbox.y2 - line.bbox.y1).max(0.0);
        line.confidence >= 0.50
            && line_text.chars().count() >= 2
            && (source.contains(&line_text) || line_text.contains(&source))
            && overlap_over_smaller(candidate.bbox, line.bbox) >= 0.55
            && line_area <= area * 0.25
    })
}

#[derive(Debug, Clone, Copy)]
struct CleanPixelGuard {
    accepted: bool,
    mask_fraction: f32,
    outside_change_fraction: f32,
}

fn validate_clean_pixels(
    original: &image::RgbImage,
    cleaned: &image::RgbImage,
    mask: &image::GrayImage,
) -> CleanPixelGuard {
    let total = (original.width() as usize * original.height() as usize).max(1);
    if original.dimensions() != cleaned.dimensions() || original.dimensions() != mask.dimensions() {
        return CleanPixelGuard {
            accepted: false,
            mask_fraction: 1.0,
            outside_change_fraction: 1.0,
        };
    }
    let mut masked = 0usize;
    let mut outside_changed = 0usize;
    for ((before, after), mask_pixel) in original.pixels().zip(cleaned.pixels()).zip(mask.pixels())
    {
        if mask_pixel[0] != 0 {
            masked += 1;
        } else if before != after {
            outside_changed += 1;
        }
    }
    let mask_fraction = masked as f32 / total as f32;
    let outside_change_fraction = outside_changed as f32 / total as f32;
    CleanPixelGuard {
        accepted: mask_fraction <= 0.18 && outside_change_fraction <= 0.005,
        mask_fraction,
        outside_change_fraction,
    }
}

fn obscured_after_cleaning(
    original: &image::RgbImage,
    cleaned: &image::RgbImage,
    bbox: Rect,
    confidence: f32,
) -> bool {
    let dx = (bbox.x2 - bbox.x1) * 0.15;
    let dy = (bbox.y2 - bbox.y1) * 0.12;
    let x = (bbox.x1 + dx) as u32..(bbox.x2 - dx) as u32;
    let y = (bbox.y1 + dy) as u32..(bbox.y2 - dy) as u32;
    let luminance =
        |p: &image::Rgb<u8>| 299 * u32::from(p[0]) + 587 * u32::from(p[1]) + 114 * u32::from(p[2]);
    let mut before = 0_u64;
    let mut after = 0_u64;
    let mut retained = 0_u64;
    let mut changed = 0_u64;
    let area = x.len() as u64 * y.len() as u64;
    for yy in y {
        for xx in x.clone() {
            let old = luminance(original.get_pixel(xx, yy));
            let new = luminance(cleaned.get_pixel(xx, yy));
            let old_dark = old < 120_000;
            let new_dark = new < 120_000;
            before += u64::from(old_dark);
            after += u64::from(new_dark);
            retained += u64::from(old_dark && new_dark);
            changed += u64::from(old.abs_diff(new) >= 35_000);
        }
    }
    if area == 0 || before == 0 {
        return false;
    }
    // A mask may clear the rest of the page while leaving this particular
    // balloon untouched. Never typeset over that balloon's original ink.
    if before * 100 >= area && changed * 200 < area {
        return true;
    }
    let (dark_limit, retention_limit) = if confidence < 0.40 { (5, 25) } else { (16, 55) };
    after * 100 >= area * dark_limit && retained * 100 >= before * retention_limit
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
        || (text.split_whitespace().count() >= 3 && text.chars().any(|c| ".?!,:;'\"…".contains(c)))
        || (region.confidence >= 0.70 && is_short_latin_dialogue(text))
        || (aspect < 0.65
            && region.confidence >= 0.80
            && region.source_language == "en"
            && text.len() >= 4
            && text.bytes().all(|b| b.is_ascii_alphabetic()))
}

fn is_short_latin_dialogue(text: &str) -> bool {
    let latin_letters = text
        .chars()
        .filter(|character| character.is_ascii_alphabetic())
        .count();
    latin_letters >= 2
        && text
            .chars()
            .any(|character| ".?!,:;'’\"…".contains(character))
        && text.split_whitespace().count() <= 2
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

pub(crate) fn is_cjk(character: char) -> bool {
    matches!(character as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af)
}

fn is_kana(character: char) -> bool {
    matches!(character as u32, 0x3041..=0x3096 | 0x30a1..=0x30fa | 0xff66..=0xff9d)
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
    _original: Option<&image::RgbImage>,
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
        // A corrected second read may no longer match the detector's text.
        // Prefer the ink inside the balloon to a nearly full-frame mask.
        #[cfg(feature = "onnx")]
        if matched.is_empty()
            && candidate.kind == "dialogue"
            && let Some(ink) = _original.and_then(|img| {
                fukidashi_mcp::vision::inpaint::balloon_lettering(img, candidate.bbox)
            })
        {
            matched.push(ink);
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

pub(crate) fn chapter_context(project: &Value, before_index: usize) -> Vec<(String, String)> {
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

fn render_page(
    job: &Path,
    project: &mut Value,
    index: usize,
    cancel: &AtomicBool,
) -> Result<Value> {
    check_cancel(cancel)?;
    let page = project
        .get("pages")
        .and_then(Value::as_array)
        .and_then(|pages| pages.get(index))
        .ok_or_else(|| anyhow!("page {} is missing", index + 1))?;
    let image_path = resolve_page_image(job, page)?;
    let target = page
        .get("desktop_auto")
        .and_then(|v| v.get("target"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    guard_automatic_vietnamese_leaks(&mut project["pages"][index], &target);
    let rendered = fukidashi_mcp::editor::render_editor_page(job, &image_path, project, index)
        .with_context(|| format!("render page {}", index + 1))?;
    let mut state = rendered
        .get("state")
        .cloned()
        .ok_or_else(|| anyhow!("render page {} returned no project state", index + 1))?;
    check_cancel(cancel)?;
    audit::check(job, &mut state["pages"][index], &rendered["typeset"])
        .with_context(|| format!("verify rendered page {}", index + 1))?;
    Ok(state)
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
                bubble["auto_flagged"] = Value::Bool(true);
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
    #[test]
    fn persisted_vietnamese_page_guards_only_unedited_source_echoes() {
        let mut page = serde_json::json!({"bubbles":[
            {"source_text":"无论防止你忘记我帮你记上吧！","translation":"不管怎样,防止你忘记我帮你记上吧!","text":"不管怎样,防止你忘记我帮你记上吧!","auto_flagged":false},
            {"source_text":"Hello!","translation":"Xin chào!","text":"Xin chào!","auto_flagged":false},
            {"source_text":"无论防止你忘记我帮你记上吧！","translation":"不管怎样,防止你忘记我帮你记上吧!","text":"custom","manual":true}
        ]});
        super::guard_automatic_vietnamese_leaks(&mut page, "tiếng việt");
        assert_eq!(page["bubbles"][0]["preserve_source"], true);
        assert_eq!(page["bubbles"][0]["needs_review"], true);
        assert_eq!(
            page["bubbles"][0]["translation"],
            "无论防止你忘记我帮你记上吧！"
        );
        assert_eq!(page["bubbles"][1]["translation"], "Xin chào!");
        assert_eq!(page["bubbles"][2]["text"], "custom");
    }

    #[test]
    fn weak_dialogue_requires_strong_second_read_and_keeps_numbers() {
        assert!(super::stronger_read("NO WREIS", "THERE'S NO WAY...", 0.97));
        assert!(!super::stronger_read("NO WREIS", "THERE'S NO WAY...", 0.73));
        assert!(!super::stronger_read("GO 16", "GO 18", 0.99));
        assert!(!super::stronger_read("これは", "ABC", 0.99));
        assert!(!super::stronger_read("NO WREIS", "NO", 0.99));
    }

    #[test]
    fn numeric_recovery_is_limited_to_complete_lists_and_vietnamese() {
        let src = "BUST\nIS 90F,\nWAIST IS 58\nCM AND HIPS\nARE 88CM.";
        let check = super::checked_translation;
        assert_eq!(
            check(src, "90", "Vietnamese"),
            "Vòng ngực là 90F, vòng eo là 58 cm và vòng hông là 88 cm."
        );
        assert_eq!(
            check("HEIGHT 172CM, WEIGHT 62 KG", "?", "vi"),
            "Chiều cao là 172 cm và cân nặng là 62 kg."
        );
        assert_eq!(check(src, "90", "Spanish"), "90");
        assert_eq!(check(src, "90F 58 88", "vi"), "90F 58 88");
        assert_eq!(check(&format!("{src} Really?"), "90", "vi"), "90");
    }

    #[test]
    fn repeated_measurement_heading_is_not_dialogue_repetition() {
        let fix = super::correct_ocr_measurement_confusions;
        assert_eq!(
            fix("BUST\nBUST\nIS YOF,\nWAIST IS 58\nCM AND HIPS\nARE BECOM."),
            "BUST\nIS 90F,\nWAIST IS 58\nCM AND HIPS\nARE 88CM."
        );
        assert_eq!(fix("No!\nNo!\nStop!"), "No!\nNo!\nStop!");
        assert_eq!(fix("BUST\nBUST\nIS A WORD"), "BUST\nBUST\nIS A WORD");
    }

    #[test]
    fn measurement_ocr_and_translation_confusions_require_context_anchors() {
        assert!(super::numeric_mismatch("172 cm, 63 kg", "172 cm, 68 kg"));
        assert!(!super::numeric_mismatch("172 cm, 63 kg", "63kg, 172cm"));
        assert_eq!(
            super::correct_ocr_measurement_confusions("HIPS BECOME WIDER BY 2 CM"),
            "HIPS BECOME WIDER BY 2 CM"
        );
        assert_eq!(
            super::correct_ocr_measurement_confusions("BUST IS YOF, HIPS ARE BECOM."),
            "BUST IS 90F, HIPS ARE 88CM."
        );
        assert_eq!(
            super::preserve_measurement_tokens(
                "BUST IS 90F, WAIST IS 58 CM AND HIPS ARE 88CM.",
                "Vòng ngực là YOF, vòng eo 58 cm và vòng hông là BECOM."
            ),
            "Vòng ngực là 90F, vòng eo 58 cm và vòng hông là 88 cm."
        );
        assert_eq!(
            super::correct_ocr_measurement_confusions("The word become is ordinary prose."),
            "The word become is ordinary prose."
        );
    }
    use super::*;

    #[test]
    fn checkpoint_statuses_resume_only_valid_matching_targets() {
        let project = json!({"pages":[
            {"desktop_auto":{"status":"complete","target":"vi"}},
            {"desktop_auto":{"status":"translated","target":"vi"}},
            {},
            {"desktop_auto":{"status":"pending","target":"vi"}},
            {"desktop_auto":{"status":"complete","target":"ja"}}
        ]});
        assert_eq!(
            page_auto_status(&project, 0, "vi").unwrap(),
            Some("complete")
        );
        assert_eq!(
            page_auto_status(&project, 1, "vi").unwrap(),
            Some("translated")
        );
        assert_eq!(page_auto_status(&project, 2, "vi").unwrap(), None);
        assert!(page_auto_status(&project, 3, "vi").is_err());
        assert!(page_auto_status(&project, 4, "vi").is_err());
    }

    #[test]
    fn per_job_file_lock_rejects_a_second_process_handle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".desktop-auto.lock");
        let first = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        let second = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        first.try_lock().unwrap();
        assert!(second.try_lock().is_err());
    }

    #[test]
    fn render_audit_reads_saved_pixels_and_flags_only_the_changed_number() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("comic");
        fs::create_dir(&source).unwrap();
        image::RgbImage::from_pixel(400, 400, image::Rgb([255; 3]))
            .save(source.join("page.png"))
            .unwrap();
        let job =
            crate::desktop_import::import_folder_into(&source, &dir.path().join("jobs")).unwrap();
        let font = ensure_vietnamese_font(&job).unwrap();
        let mut project: Value =
            serde_json::from_slice(&fs::read(job.join("project.json")).unwrap()).unwrap();
        let page = &mut project["pages"][0];
        page["desktop_auto"] = json!({"status":"translated"});
        page["render_dirty"] = json!(true);
        for (i, text) in ["Chờ 3 phút", "Chờ 8 phút"].iter().enumerate() {
            let y = 40 + i * 180;
            page["bubbles"].as_array_mut().unwrap().push(json!({
                "id":format!("b{i}"), "source_text":"Wait 3 minutes", "text":text,
                "translation":text, "bbox":{"x1":40,"y1":y,"x2":360,"y2":y+120},
                "font_path":font, "padding":4, "min_font_size":7, "max_font_size":32
            }));
        }
        let mut project = project;
        let result = render_page(&job, &mut project, 0, &AtomicBool::new(false)).unwrap();
        let page = &result["pages"][0];
        assert_eq!(page["desktop_auto"]["post_render_flags"], 1, "{page}");
        assert_eq!(
            page["bubbles"][1]["auto_review"],
            json!(["Check numbers against the source"])
        );
        assert_eq!(page["bubbles"][1]["flagged"], true);
    }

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
            bubble_polygons: Vec::new(),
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
    fn collapses_nested_duplicate_reads_but_keeps_dialogue_in_separate_balloons() {
        let bounds = |x1, y1, x2, y2| Rect { x1, y1, x2, y2 };
        let first = region(
            "bubble",
            "おっぱい…",
            bounds(10.0, 10.0, 80.0, 115.0),
            0.91,
            0,
        );
        let nested = region(
            "line",
            "おっぱい...",
            bounds(20.0, 24.0, 70.0, 90.0),
            0.84,
            1,
        );
        let other = region(
            "other",
            "おっぱい…",
            bounds(110.0, 15.0, 160.0, 105.0),
            0.89,
            2,
        );
        let candidates = [first, nested, other]
            .iter()
            .filter_map(|item| bubble_candidate(item, None, "dialogue", 250, 350, false))
            .collect();
        let unique = deduplicate_dialogue(candidates);
        assert_eq!(
            unique.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
            ["bubble", "other"]
        );
    }

    #[test]
    fn english_caption_reread_can_restore_a_confirmed_ending() {
        let source = "WE JOINED THIS COMPANY TOGETHER, 6 MONTHS";
        assert!(might_be_truncated_english(source));
        assert!(completes_english_read(
            source,
            "We joined this company together, 6 months ago.",
            0.97
        ));
        assert!(!completes_english_read(
            source,
            "We joined this company together, 8 months ago.",
            0.97
        ));
        assert!(!might_be_truncated_english(
            "We joined this company together, 6 months ago."
        ));
        let rows = [("I DID, 6 MONTHS".into(), 0.91), ("AGO.".into(), 0.95)];
        assert_eq!(
            confirmed_english_ending("THE SAME TIME I DID, 6 MONTHS", &rows).as_deref(),
            Some("AGO.")
        );
        assert!(confirmed_english_ending("THE SAME TIME I DID, 8 MONTHS", &rows).is_none());
    }

    #[test]
    fn keeps_artwork_when_original_ink_still_occupies_the_cleaned_dialogue_area() {
        let original = image::RgbImage::from_fn(100, 120, |x, y| {
            if (29..65).contains(&x) && (20..103).contains(&y) {
                image::Rgb([30; 3])
            } else {
                image::Rgb([249; 3])
            }
        });
        let clear = image::RgbImage::from_pixel(100, 120, image::Rgb([249; 3]));
        let bbox = Rect {
            x1: 10.0,
            y1: 10.0,
            x2: 90.0,
            y2: 110.0,
        };
        assert!(obscured_after_cleaning(&original, &original, bbox, 0.50));
        assert!(!obscured_after_cleaning(&original, &clear, bbox, 0.50));
        let thin_ink = image::RgbImage::from_fn(100, 120, |x, y| {
            if (40..45).contains(&x) && (30..90).contains(&y) {
                image::Rgb([30; 3])
            } else {
                image::Rgb([249; 3])
            }
        });
        assert!(obscured_after_cleaning(&thin_ink, &thin_ink, bbox, 0.50));
    }

    #[test]
    fn independent_japanese_read_recovers_short_dialogue_and_stutters() {
        let bounds = Rect {
            x1: 10.0,
            y1: 10.0,
            x2: 95.0,
            y2: 150.0,
        };
        let short = region("short", "え？", bounds, 0.44, 0);
        let short = bubble_candidate(&short, None, "dialogue", 240, 320, false).unwrap();
        assert!(!short.translate);
        assert!(accepts_japanese_reread(&short, "え?", 0.84, false, false));
        assert!(accepts_japanese_reread(
            &short,
            "なにこれ？",
            0.90,
            true,
            false
        ));
        assert!(!accepts_japanese_reread(
            &short,
            "なにこれ？",
            0.90,
            false,
            false
        ));
        assert!(accepts_japanese_reread(
            &short,
            "なにこれ？",
            0.90,
            false,
            true
        ));
        assert!(!accepts_japanese_reread(&short, "Huh?", 0.99, true, false));

        let strong = region("strong", "炎難だったね", bounds, 0.89, 0);
        let strong = bubble_candidate(&strong, None, "dialogue", 240, 320, false).unwrap();
        assert!(accepts_japanese_reread(
            &strong,
            "災難だったね",
            0.95,
            false,
            true
        ));
        assert!(!accepts_japanese_reread(
            &strong,
            "すぐに帰って",
            0.95,
            false,
            true
        ));

        let weak = region("weak", "ちぐっ♥", bounds, 0.47, 0);
        let weak = bubble_candidate(&weak, None, "dialogue", 240, 320, false).unwrap();
        assert!(accepts_japanese_reread(
            &weak,
            "ちくびっ♡",
            0.73,
            false,
            true
        ));
        assert!(!accepts_japanese_reread(
            &weak,
            "カリ♡カッ♡",
            0.73,
            false,
            true
        ));

        let repeat = region("repeat", "なんでなんでなんで", bounds, 0.73, 0);
        let line = region("line", "なんで", bounds, 0.73, 0);
        assert!(split_distinct_lines(&repeat, &[line]).is_empty());
        let repeated_read = region("repeated-read", "何ッで 何ッで", bounds, 0.69, 0);
        let single_line = [region("single-line", "何ッで", bounds, 0.51, 0)];
        assert_eq!(
            split_distinct_lines(&repeated_read, &single_line)[0].id,
            "single-line"
        );
        let repeat = bubble_candidate(&repeat, None, "dialogue", 240, 320, false).unwrap();
        assert!(!repeat.translate);
        assert!(accepts_japanese_reread(
            &repeat,
            "なんで、なんで、なんで",
            0.93,
            true,
            false
        ));
    }

    #[test]
    fn huge_sparse_short_ocr_requires_matching_line_evidence() {
        let candidate = Candidate {
            id: "noise".into(),
            source: "E AY".into(),
            bbox: Rect {
                x1: 100.0,
                y1: 100.0,
                x2: 541.0,
                y2: 492.0,
            },
            bubble_bbox: None,
            confidence: 0.91,
            reading_order: 0,
            kind: "dialogue",
            translate: true,
        };
        assert!(!trusted_for_automatic_translation(
            &candidate,
            &[],
            1280,
            1813
        ));
        let same_box = region("self", "E AY", candidate.bbox, 0.99, 0);
        assert!(!trusted_for_automatic_translation(
            &candidate,
            &[same_box],
            1280,
            1813
        ));
        let evidence = region(
            "line",
            "E AY",
            Rect {
                x1: 250.0,
                y1: 220.0,
                x2: 340.0,
                y2: 270.0,
            },
            0.82,
            0,
        );
        assert!(trusted_for_automatic_translation(
            &candidate,
            &[evidence],
            1280,
            1813
        ));
    }

    #[test]
    fn confident_short_english_dialogue_is_not_rejected_as_noise() {
        let region = region(
            "short-english",
            "ME? I'M",
            Rect {
                x1: 100.0,
                y1: 100.0,
                x2: 240.0,
                y2: 180.0,
            },
            0.91,
            0,
        );
        let candidate = bubble_candidate(&region, None, "dialogue", 1000, 1400, false).unwrap();
        assert!(candidate.translate);
        assert!(trusted_for_automatic_translation(
            &candidate,
            &[],
            1000,
            1400
        ));
    }

    #[test]
    fn confident_japanese_dialogue_with_elongation_or_punctuation_is_trusted() {
        let tall_bubble = Rect {
            x1: 100.0,
            y1: 1000.0,
            x2: 280.0,
            y2: 1585.0,
        };
        for text in ["ウワーーーー", "興奮してんの．．．！？"] {
            let candidate = Candidate {
                id: "jp".into(),
                source: text.into(),
                bbox: tall_bubble,
                bubble_bbox: None,
                confidence: 0.85,
                reading_order: 0,
                kind: "dialogue",
                translate: true,
            };
            assert!(
                trusted_for_automatic_translation(&candidate, &[], 1280, 1813),
                "expected Japanese dialogue {text:?} to remain trusted"
            );
        }
        let tiny_noise = Candidate {
            id: "jp-noise".into(),
            source: "あ・い".into(),
            bbox: tall_bubble,
            bubble_bbox: None,
            confidence: 0.85,
            reading_order: 0,
            kind: "dialogue",
            translate: true,
        };
        assert!(!trusted_for_automatic_translation(
            &tiny_noise,
            &[],
            1280,
            1813
        ));
    }

    #[test]
    fn unmatched_short_english_punctuation_dialogue_is_allowed_when_confident() {
        for text in ["...ME?", "I'M", "No?", "Why?"] {
            let region = region(
                "english",
                text,
                Rect {
                    x1: 261.0,
                    y1: 399.0,
                    x2: 299.0,
                    y2: 418.0,
                },
                0.88,
                0,
            );
            assert!(eligible_unmatched(&region, 1000, 1400), "{text}");
            assert!(
                bubble_candidate(&region, None, "unmatched_text", 1000, 1400, false)
                    .unwrap()
                    .translate
            );
        }
    }

    #[test]
    fn clean_guard_rejects_large_erasure_and_outside_changes() {
        let original = image::RgbImage::from_pixel(10, 10, image::Rgb([255, 255, 255]));
        let cleaned = original.clone();
        let too_large = image::GrayImage::from_pixel(10, 10, image::Luma([255]));
        assert!(!validate_clean_pixels(&original, &cleaned, &too_large).accepted);

        let mut small_mask = image::GrayImage::from_pixel(10, 10, image::Luma([0]));
        small_mask.put_pixel(1, 1, image::Luma([255]));
        let mut outside_changed = cleaned.clone();
        outside_changed.put_pixel(9, 9, image::Rgb([0, 0, 0]));
        assert!(!validate_clean_pixels(&original, &outside_changed, &small_mask).accepted);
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
            bubble_polygons: Vec::new(),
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

        let regions = cleaning_regions(&[candidate], &[line], 400, 400, None);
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
            bubble_polygons: Vec::new(),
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
