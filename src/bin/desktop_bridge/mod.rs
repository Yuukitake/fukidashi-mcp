use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

type EventSink = Box<dyn FnMut(&Value)>;

thread_local! {
    static EVENT_SINK: std::cell::RefCell<Option<EventSink>> = const { std::cell::RefCell::new(None) };
}

pub fn run() -> i32 {
    let result = handle();
    match result {
        Ok(value) => {
            let _ = writeln!(io::stdout(), "{}", value);
            0
        }
        Err(error) => {
            let _ = writeln!(
                io::stdout(),
                "{}",
                json!({"ok":false,"error":format!("{error:#}")})
            );
            1
        }
    }
}
fn emit(value: &Value) {
    let handled = EVENT_SINK.with(|sink| {
        let mut sink = sink.borrow_mut();
        if let Some(sink) = sink.as_mut() {
            sink(value);
            true
        } else {
            false
        }
    });
    if !handled {
        let _ = writeln!(io::stdout(), "{value}");
        let _ = io::stdout().flush();
    }
}
fn event(status: &str) {
    emit(&json!({"status":status}));
}
fn checkpoint(job: &Path) -> Result<()> {
    let absolute = fs::canonicalize(job).context("resolve imported desktop job")?;
    emit(&json!({"checkpoint": absolute}));
    Ok(())
}
fn handle() -> Result<Value> {
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .context("read bridge request")?;
    handle_input(&input)
}

fn handle_input(input: &str) -> Result<Value> {
    let req: Value = serde_json::from_str(input).context("parse bridge request JSON")?;
    match req["op"].as_str().context("missing operation")? {
        #[cfg(feature = "onnx")]
        "check_ctc" => {
            event("Checking ONNX model and dictionary");
            let config =
                fukidashi_mcp::config::Config::resolve(&fukidashi_mcp::config::ConfigArgs {
                    models_dir: None,
                    ort_dylib: None,
                })?;
            let folder = PathBuf::from(req["folder"].as_str().context("Missing model folder")?);
            fukidashi_mcp::vision::ocr::validate_ctc_import(
                &config,
                &folder.join("model.onnx"),
                &folder.join("dictionary.txt"),
            )?;
            Ok(json!({"ok":true}))
        }
        "prepare" => {
            let folder = PathBuf::from(req["folder"].as_str().context("missing folder")?);
            let job = if folder.join("project.json").is_file() {
                folder
            } else {
                event("Importing pages");
                crate::desktop_import::import_folder(&folder)?
            };
            checkpoint(&job)?;
            if req["automatic"].as_bool().unwrap_or(false) {
                let mut s = crate::desktop_api::Settings::default();
                if let Some(v) = req["endpoint"].as_str() {
                    s.endpoint = v.into()
                }
                if let Some(v) = req["key"].as_str() {
                    s.key = v.into()
                }
                if let Some(v) = req["model"].as_str() {
                    s.model = v.into()
                }
                if let Some(v) = req["target"].as_str() {
                    s.target = v.into()
                }
                if !crate::desktop_auto::local_mt::should_use_local_mt(&s) {
                    crate::desktop_api::validate_api_settings(&s)?;
                }
                event("Running OCR and translation");
                crate::desktop_auto::run(&job, &s, |v| event(&v), &AtomicBool::new(false))?;
            }
            Ok(json!({"ok":true,"job":fs::canonicalize(job)?}))
        }
        "render" => {
            let job = canonical_job(&req)?;
            let mut project: Value = serde_json::from_slice(&fs::read(job.join("project.json"))?)
                .context("parse project")?;
            let index = req["index"].as_u64().context("missing page index")? as usize;
            let pages = project["pages"]
                .as_array_mut()
                .context("project pages missing")?;
            let page = pages.get_mut(index).context("page index out of range")?;
            if let Some(b) = req["bubbles"].as_array() {
                page["bubbles"] = json!(b);
            }
            if let Some(removed) = req.get("removed_bubbles") {
                if !removed.is_array() {
                    bail!("expected an array of removed boxes")
                }
                page["removed_bubbles"] = removed.clone();
            }
            if let Some(s) = req["strokes"].as_array() {
                page["correction_strokes"] = json!(s);
            }
            if let Some(a) = req["annotations"].as_array() {
                page["qa_annotations"] = json!(a);
            }
            page["render_dirty"] = json!(true);
            let image = resolve_job_path(
                &job,
                page["image_path"].as_str().context("page image missing")?,
            )?;
            event("Rendering page");
            let rendered =
                fukidashi_mcp::editor::render_editor_page(&job, &image, &project, index)?;
            let saved = rendered["state"].clone();
            fukidashi_mcp::editor::atomic_json_save(&job.join("project.json"), &saved)?;
            Ok(
                json!({"ok":true,"job":job,"page":index,"rendered_image":rendered["rendered_image_path"]}),
            )
        }
        "region" => {
            let job = canonical_job(&req)?;
            let index = req["index"].as_u64().context("missing page index")? as usize;
            let project: Value = serde_json::from_slice(&fs::read(job.join("project.json"))?)
                .context("parse project")?;
            let page = project["pages"]
                .as_array()
                .and_then(|p| p.get(index))
                .context("page index out of range")?;
            let image = resolve_job_path(
                &job,
                page["image_path"].as_str().context("page image missing")?,
            )?;
            let rect: fukidashi_mcp::domain::Rect =
                serde_json::from_value(req["bbox"].clone()).context("invalid region")?;
            let rect = rect.validate()?;
            let original = fukidashi_mcp::domain::open_image_guessed(&image)?.to_rgb8();
            let x1 = rect.x1.floor().max(0.0) as u32;
            let y1 = rect.y1.floor().max(0.0) as u32;
            let x2 = rect.x2.ceil().min(original.width() as f32) as u32;
            let y2 = rect.y2.ceil().min(original.height() as f32) as u32;
            if x2 <= x1 || y2 <= y1 {
                bail!("selected OCR region is outside the page")
            }
            let crop = image::imageops::crop_imm(&original, x1, y1, x2 - x1, y2 - y1).to_image();
            event("Recognizing selected text");
            let config =
                fukidashi_mcp::config::Config::resolve(&fukidashi_mcp::config::ConfigArgs {
                    models_dir: None,
                    ort_dylib: None,
                })?;
            let mut engine = fukidashi_mcp::vision::ocr::OcrEngine::default();
            #[cfg(feature = "onnx")]
            let recognized = engine.recognize_selection(&config, &crop, &image)?;
            #[cfg(not(feature = "onnx"))]
            let recognized: Vec<fukidashi_mcp::vision::ocr::OcrRegion> =
                anyhow::Result::Err(anyhow::anyhow!("Region OCR requires ONNX support"))?;
            let lines = recognized
                .iter()
                .filter(|r| !r.text.trim().is_empty())
                .collect::<Vec<_>>();
            let source = lines
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            if source.trim().is_empty() {
                bail!("OCR found no text in selected region")
            }
            let raw = source.clone();
            if !req["translate"].as_bool().unwrap_or(true) {
                return Ok(json!({"ok":true,"source":source,"raw":raw,
                "confidence":lines.iter().map(|r|r.confidence).sum::<f32>()/lines.len() as f32}));
            }
            let mut settings = crate::desktop_api::Settings::default();
            if let Some(v) = req["endpoint"].as_str() {
                settings.endpoint = v.into()
            }
            if let Some(v) = req["key"].as_str() {
                settings.key = v.into()
            }
            if let Some(v) = req["model"].as_str() {
                settings.model = v.into()
            }
            if let Some(v) = req["target"].as_str() {
                settings.target = v.into()
            }
            crate::desktop_api::validate_api_settings(&settings)?;
            event("Translating selected text");
            let source = crate::desktop_auto::correct_ocr_measurement_confusions(&raw);
            let context = crate::desktop_auto::chapter_context(&project, index);
            let jobs_root = job
                .parent()
                .context("desktop project has no parent directory")?;
            let workflow = fukidashi_mcp::workflow::Workflow::new(jobs_root.to_path_buf())?;
            let lore = workflow
                .read_desktop_lore(&job)
                .context("read desktop project lore")?;
            let page_context =
                crate::desktop_api::PageContext::from_lore(&lore, index + 1, std::iter::empty());
            let translations = crate::desktop_api::translate_with_budgets(
                &settings,
                std::slice::from_ref(&source),
                &context,
                vec![fukidashi_mcp::domain::character_budget(rect)],
                Some(page_context),
            )?;
            let response = translations
                .first()
                .context("translation returned no text")?;
            let translation =
                crate::desktop_auto::checked_translation(&source, &response.text, &settings.target);
            let mut review_notes = response.review_notes.clone();
            if raw != source {
                review_notes.push("Check OCR against the source".into());
            }
            if crate::desktop_auto::numeric_mismatch(&source, &response.text) {
                review_notes.push("Check numbers against the source".into());
            }
            Ok(
                json!({"ok":true,"source":source,"raw":raw,"review":!review_notes.is_empty(),
                       "review_notes":review_notes,"translation":translation,
                       "confidence":lines.iter().map(|r|r.confidence).sum::<f32>()/lines.len() as f32}),
            )
        }
        "export" => {
            let job = canonical_job(&req)?;
            let destination =
                PathBuf::from(req["destination"].as_str().context("missing destination")?);
            let format = req["format"].as_str().unwrap_or("zip");
            event("Exporting chapter");
            let result = fukidashi_mcp::export::export_named(&job, format, &destination)?;
            Ok(
                json!({"ok":true,"job":job,"export":result["output_path"],"exports":result["output_paths"]}),
            )
        }
        other => bail!("unsupported bridge operation {other}"),
    }
}

/// Execute one bridge request without taking ownership of stdin/stdout.
/// Event and checkpoint objects are sent to `on_event`; absent a callback,
/// the command-line bridge continues writing newline-delimited JSON to stdout.
#[allow(dead_code)]
pub fn handle_json(input: &str, on_event: Option<EventSink>) -> Result<Value> {
    struct SinkGuard(Option<EventSink>);
    impl Drop for SinkGuard {
        fn drop(&mut self) {
            EVENT_SINK.with(|sink| {
                sink.replace(self.0.take());
            });
        }
    }
    let previous = EVENT_SINK.with(|sink| sink.replace(on_event));
    let _guard = SinkGuard(previous);
    handle_input(input)
}
fn canonical_job(req: &Value) -> Result<PathBuf> {
    let p = fs::canonicalize(req["job"].as_str().context("missing job path")?)?;
    if !p.join("project.json").is_file() {
        bail!("job has no project.json")
    }
    Ok(p)
}
fn resolve_job_path(job: &Path, raw: &str) -> Result<PathBuf> {
    let p = Path::new(raw);
    let p = if p.is_absolute() {
        p.to_path_buf()
    } else {
        job.join(p)
    };
    let p = fs::canonicalize(p)?;
    if !p.starts_with(job) || !p.is_file() {
        bail!("image path is outside the job or missing")
    }
    Ok(p)
}
