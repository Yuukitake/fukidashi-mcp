//! Optional Phase 3 multimodal Decision QA pass using `llama-server` with
//! Intern-Decision (2B or 0.8B) GGUF models.
//!
//! Runs strictly *after* OCR/inpainting sessions have been released so VRAM
//! never stacks across pipeline phases. Automatically picks the best available
//! `llama-server` backend in order: CUDA -> Vulkan -> CPU, and terminates the
//! spawned server on drop so VRAM is freed immediately even on cancel/error.

use std::collections::HashMap;
use std::io::Cursor;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use image::RgbImage;
use serde_json::{Value, json};

use fukidashi_mcp::domain::Rect;

const TEMP_2B: f64 = 2.100_509_348_278;
const TEMP_0_8B: f64 = 2.747_760_550_703;
const SYMBOLS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const SYSTEM_PROMPT: &str = "You are a careful decision assistant. Use the state and decision schema in the user message to make the requested decisions. For every field, choose exactly one answer symbol (e.g. A, B, C, ...) from its listed options and return one valid JSON object mapping each field name to its chosen symbol. Use the field names and symbols exactly as given. Do not include explanations, Markdown, or extra text.";

const FLAG_BAD_CLEAN_THRESHOLD: f64 = 0.55;
const FLAG_OVERFLOW_THRESHOLD: f64 = 0.55;
const FLAG_MISMATCH_THRESHOLD: f64 = 0.55; // P(accurate == no)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuBackend {
    Cuda,
    Vulkan,
    Cpu,
}

impl GpuBackend {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cuda => "cuda",
            Self::Vulkan => "vulkan",
            Self::Cpu => "cpu",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedDecisionConfig {
    pub external_endpoint: Option<String>,
    pub server_bin: Option<PathBuf>,
    pub backend: GpuBackend,
    pub model_path: Option<PathBuf>,
    pub mmproj_path: Option<PathBuf>,
    pub model_label: String,
    pub temperature: f64,
}

#[derive(Debug, Default, Clone)]
pub struct QaSummary {
    pub backend: String,
    pub model: String,
    pub checked: usize,
    pub flagged: usize,
}

pub(crate) struct ServerGuard {
    child: Child,
}

impl ServerGuard {
    pub(crate) fn new(child: Child) -> Self {
        Self { child }
    }

    pub(crate) fn child_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}

impl Drop for ServerGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn env_disabled() -> bool {
    fukidashi_mcp::config::runtime_var("FUKIDASHI_DECISION_QA")
        .ok()
        .is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "off" | "no"
            )
        })
}

fn infer_temp_and_label(model_path: &Path) -> (String, f64) {
    let name = model_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("intern-decision");
    let lower = name.to_ascii_lowercase();
    let temp = if lower.contains("0.8b") || lower.contains("0_8b") {
        TEMP_0_8B
    } else {
        TEMP_2B
    };
    (name.to_owned(), temp)
}

fn has_file_in_dir(dir: &Path, candidates: &[&str]) -> bool {
    candidates.iter().any(|name| dir.join(name).is_file())
}

pub fn detect_backend_for_server(server_bin: &Path) -> GpuBackend {
    let lower_name = server_bin
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if let Some(dir) = server_bin.parent() {
        if has_file_in_dir(dir, &["ggml-cuda.dll", "libggml-cuda.so"]) {
            return GpuBackend::Cuda;
        }
        if has_file_in_dir(dir, &["ggml-vulkan.dll", "libggml-vulkan.so"]) {
            return GpuBackend::Vulkan;
        }
    }
    if lower_name.contains("cuda") {
        GpuBackend::Cuda
    } else if lower_name.contains("vulkan") {
        GpuBackend::Vulkan
    } else {
        GpuBackend::Cpu
    }
}

fn server_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(explicit) = fukidashi_mcp::config::runtime_var("FUKIDASHI_LLAMA_SERVER") {
        let path = PathBuf::from(explicit.trim());
        if !path.as_os_str().is_empty() {
            out.push(path);
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for name in [
            "llama-server-cuda.exe",
            "llama-server.exe",
            "llama-server-vulkan.exe",
            "llama-server-cuda",
            "llama-server",
            "llama-server-vulkan",
        ] {
            out.push(dir.join(name));
            out.push(dir.join("llama-cpp").join(name));
        }
    }
    if let Ok(found) = which::which("llama-server") {
        out.push(found);
    }
    #[cfg(windows)]
    {
        out.push(PathBuf::from(r"D:\AI-cli\llama-cpp\llama-server.exe"));
    }
    out
}

pub(crate) fn find_best_server() -> Option<(PathBuf, GpuBackend)> {
    let mut best: Option<(PathBuf, GpuBackend, u8)> = None;
    for path in server_candidates() {
        if !path.is_file() {
            continue;
        }
        let backend = detect_backend_for_server(&path);
        let rank = match backend {
            GpuBackend::Cuda => 3,
            GpuBackend::Vulkan => 2,
            GpuBackend::Cpu => 1,
        };
        if best.as_ref().is_none_or(|(_, _, r)| rank > *r) {
            best = Some((path, backend, rank));
        }
    }
    best.map(|(p, b, _)| (p, b))
}

fn detect_total_vram_mib() -> Option<u64> {
    let out = Command::new("nvidia-smi")
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().next()?.trim().parse::<u64>().ok()
}

fn find_decision_model(models_dir: Option<&Path>) -> Option<(PathBuf, PathBuf)> {
    if let (Ok(model), Ok(mmproj)) = (
        fukidashi_mcp::config::runtime_var("FUKIDASHI_DECISION_MODEL"),
        fukidashi_mcp::config::runtime_var("FUKIDASHI_DECISION_MMPROJ"),
    ) {
        let m = PathBuf::from(model.trim());
        let mm = PathBuf::from(mmproj.trim());
        if m.is_file() && mm.is_file() {
            return Some((m, mm));
        }
    }
    let mut roots = Vec::new();
    if let Some(dir) = models_dir {
        roots.push(dir.to_path_buf());
    }
    #[cfg(windows)]
    {
        roots.push(PathBuf::from(r"D:\AI-cli\models"));
    }
    let small_vram = detect_total_vram_mib().is_some_and(|mib| mib <= 6500);
    let pairs = if small_vram {
        [
            (
                "decision/intern-decision-0.8b/intern-decision-0.8b-q8_0.gguf",
                "decision/intern-decision-0.8b/mmproj-f16.gguf",
            ),
            (
                "decision/intern-decision-0.8b-q8_0.gguf",
                "decision/intern-decision-0.8b-mmproj-f16.gguf",
            ),
            (
                "intern-decision-0.8b/intern-decision-0.8b-q8_0.gguf",
                "intern-decision-0.8b/mmproj-f16.gguf",
            ),
            (
                "decision/intern-decision-2b/intern-decision-2b-q8_0.gguf",
                "decision/intern-decision-2b/mmproj-f16.gguf",
            ),
            (
                "decision/intern-decision-2b-q8_0.gguf",
                "decision/mmproj-f16.gguf",
            ),
            (
                "intern-decision-2b/intern-decision-2b-q8_0.gguf",
                "intern-decision-2b/mmproj-f16.gguf",
            ),
        ]
    } else {
        [
            (
                "decision/intern-decision-2b/intern-decision-2b-q8_0.gguf",
                "decision/intern-decision-2b/mmproj-f16.gguf",
            ),
            (
                "decision/intern-decision-2b-q8_0.gguf",
                "decision/mmproj-f16.gguf",
            ),
            (
                "intern-decision-2b/intern-decision-2b-q8_0.gguf",
                "intern-decision-2b/mmproj-f16.gguf",
            ),
            (
                "decision/intern-decision-0.8b/intern-decision-0.8b-q8_0.gguf",
                "decision/intern-decision-0.8b/mmproj-f16.gguf",
            ),
            (
                "decision/intern-decision-0.8b-q8_0.gguf",
                "decision/intern-decision-0.8b-mmproj-f16.gguf",
            ),
            (
                "intern-decision-0.8b/intern-decision-0.8b-q8_0.gguf",
                "intern-decision-0.8b/mmproj-f16.gguf",
            ),
        ]
    };
    for root in roots {
        for (model_rel, mm_rel) in pairs {
            let m = root.join(model_rel);
            let mm = root.join(mm_rel);
            if m.is_file() && mm.is_file() {
                return Some((m, mm));
            }
        }
    }
    None
}

pub fn resolve_config(models_dir: Option<&Path>) -> Option<ResolvedDecisionConfig> {
    if env_disabled() {
        return None;
    }
    if let Ok(endpoint) = fukidashi_mcp::config::runtime_var("FUKIDASHI_DECISION_ENDPOINT") {
        let ep = endpoint.trim().trim_end_matches('/').to_owned();
        if !ep.is_empty() {
            return Some(ResolvedDecisionConfig {
                external_endpoint: Some(ep),
                server_bin: None,
                backend: GpuBackend::Cpu,
                model_path: None,
                mmproj_path: None,
                model_label: "external-decision".to_owned(),
                temperature: TEMP_2B,
            });
        }
    }
    let (model_path, mmproj_path) = find_decision_model(models_dir)?;
    let (server_bin, backend) = find_best_server()?;
    let (model_label, temperature) = infer_temp_and_label(&model_path);
    Some(ResolvedDecisionConfig {
        external_endpoint: None,
        server_bin: Some(server_bin),
        backend,
        model_path: Some(model_path),
        mmproj_path: Some(mmproj_path),
        model_label,
        temperature,
    })
}

pub(crate) fn free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0").context("bind ephemeral port")?;
    Ok(listener.local_addr()?.port())
}

fn crop_padded_png_b64(img: &RgbImage, bbox: Rect, pad: f32) -> Result<String> {
    let w = img.width() as f32;
    let h = img.height() as f32;
    let x1 = (bbox.x1 - pad).clamp(0.0, w).floor() as u32;
    let y1 = (bbox.y1 - pad).clamp(0.0, h).floor() as u32;
    let x2 = (bbox.x2 + pad).clamp(0.0, w).ceil() as u32;
    let y2 = (bbox.y2 + pad).clamp(0.0, h).ceil() as u32;
    if x2 <= x1 || y2 <= y1 {
        bail!("empty crop region");
    }
    let cropped = image::imageops::crop_imm(img, x1, y1, x2 - x1, y2 - y1).to_image();
    let mut bytes = Vec::new();
    cropped.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Temperature-scaled softmax over the returned candidate symbol logprobs.
pub fn score_symbol_logprobs(
    top_logprobs: &[Value],
    sym_map: &HashMap<char, &'static str>,
    temperature: f64,
) -> HashMap<&'static str, f64> {
    let mut logits: HashMap<&'static str, f64> = HashMap::new();
    for item in top_logprobs {
        let token = item["token"].as_str().unwrap_or("").trim();
        let mut chars = token.chars();
        let (Some(ch), None) = (chars.next(), chars.next()) else {
            continue;
        };
        let Some(&label) = sym_map.get(&ch) else {
            continue;
        };
        if let Some(lp) = item["logprob"].as_f64()
            && lp.is_finite()
        {
            logits.entry(label).or_insert(lp);
        }
    }
    if logits.is_empty() {
        return HashMap::new();
    }
    let temp = if temperature.is_finite() && temperature > 0.0 {
        temperature
    } else {
        1.0
    };
    let max_val = logits
        .values()
        .map(|v| v / temp)
        .fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<(&'static str, f64)> = logits
        .into_iter()
        .map(|(k, v)| (k, ((v / temp) - max_val).exp()))
        .collect();
    let sum: f64 = exps.iter().map(|(_, v)| *v).sum();
    if sum <= 0.0 {
        return HashMap::new();
    }
    exps.into_iter().map(|(k, v)| (k, v / sum)).collect()
}

fn format_schema(
    field: &str,
    instructions: &str,
    options: &[(&'static str, &str)],
) -> (String, HashMap<char, &'static str>) {
    let mut lines = vec![format!("{field}: {instructions}")];
    let mut sym_map = HashMap::new();
    for (i, &(value, desc)) in options.iter().enumerate() {
        let sym = SYMBOLS[i] as char;
        sym_map.insert(sym, value);
        lines.push(format!("    {sym} = {value}: {desc}"));
    }
    (lines.join("\n"), sym_map)
}

#[allow(clippy::too_many_arguments)]
async fn ask_decision(
    client: &reqwest::Client,
    base_url: &str,
    image_b64: &str,
    state: &str,
    field: &str,
    instructions: &str,
    options: &[(&'static str, &str)],
    temperature: f64,
) -> Result<HashMap<&'static str, f64>> {
    let (schema, sym_map) = format_schema(field, instructions, options);
    let state_json = serde_json::to_string(state)?;
    let user_text = format!(
        "Return one answer for every field using the supplied answer symbols.\n\n## State\n{state_json}\n## Decision schema\n{schema}"
    );
    let payload = json!({
        "messages": [
            { "role": "system", "content": SYSTEM_PROMPT },
            {
                "role": "user",
                "content": [
                    { "type": "image_url", "image_url": { "url": image_b64 } },
                    { "type": "text", "text": user_text }
                ]
            }
        ],
        "temperature": 0,
        "max_tokens": 1,
        "logprobs": true,
        "top_logprobs": 8,
        "chat_template_kwargs": { "enable_thinking": false }
    });
    let resp = client
        .post(format!("{base_url}/v1/chat/completions"))
        .json(&payload)
        .send()
        .await?
        .error_for_status()?;
    let data: Value = resp.json().await?;
    let top_lp = data["choices"][0]["logprobs"]["content"][0]["top_logprobs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut probs = score_symbol_logprobs(top_lp, &sym_map, temperature);
    if probs.is_empty() {
        let raw = data["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .trim();
        if let Some(ch) = raw.chars().next()
            && let Some(&label) = sym_map.get(&ch)
        {
            probs.insert(label, 1.0);
        }
    }
    Ok(probs)
}

pub(crate) async fn wait_for_health(
    client: &reqwest::Client,
    base_url: &str,
    child: &mut Child,
) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait()? {
            bail!("llama-server exited early with {status}");
        }
        if let Ok(resp) = client.get(format!("{base_url}/health")).send().await
            && resp.status().is_success()
        {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
    }
    bail!("llama-server did not become ready within 60s")
}

fn spawn_server(cfg: &ResolvedDecisionConfig, port: u16) -> Result<ServerGuard> {
    let bin = cfg
        .server_bin
        .as_ref()
        .context("missing llama-server path")?;
    let model = cfg
        .model_path
        .as_ref()
        .context("missing decision model path")?;
    let mmproj = cfg
        .mmproj_path
        .as_ref()
        .context("missing decision mmproj path")?;
    let mut cmd = Command::new(bin);
    cmd.arg("--model")
        .arg(model)
        .arg("--mmproj")
        .arg(mmproj)
        .arg("--host")
        .arg("127.0.0.1")
        .arg("--port")
        .arg(port.to_string())
        .arg("--ctx-size")
        .arg("4096")
        .arg("--parallel")
        .arg("1")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cfg.backend {
        GpuBackend::Cuda => {
            cmd.arg("--gpu-layers")
                .arg("all")
                .arg("--flash-attn")
                .arg("on");
        }
        GpuBackend::Vulkan => {
            cmd.arg("--gpu-layers").arg("all");
        }
        GpuBackend::Cpu => {
            cmd.arg("--gpu-layers").arg("0");
        }
    }
    if let Some(dir) = bin.parent() {
        cmd.current_dir(dir);
    }
    let child = cmd
        .spawn()
        .with_context(|| format!("spawn {} ({})", bin.display(), cfg.backend.as_str()))?;
    Ok(ServerGuard { child })
}

fn resolve_job_image(job: &Path, page: &Value, keys: &[&str]) -> Option<PathBuf> {
    for key in keys {
        if let Some(raw) = page.get(*key).and_then(Value::as_str) {
            let candidate = job.join(raw);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn push_flag(bubble: &mut Value, message: String) {
    bubble["flagged"] = json!(true);
    bubble["auto_flagged"] = json!(true);
    bubble["needs_review"] = json!(true);
    let mut notes = bubble["auto_review"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !notes.iter().any(|n| n.as_str() == Some(&message)) {
        notes.push(json!(message));
    }
    bubble["auto_review"] = Value::Array(notes);
}

/// Run Phase 3 Decision QA over every rendered page in `project` if configured
/// (or installed locally). Returns `Ok(None)` when no decision model is found
/// or when disabled via `FUKIDASHI_DECISION_QA=0`.
pub fn run_phase3(
    job: &Path,
    project: &mut Value,
    models_dir: Option<&Path>,
    progress: &impl Fn(String),
    cancel: &AtomicBool,
) -> Result<Option<QaSummary>> {
    let Some(cfg) = resolve_config(models_dir) else {
        return Ok(None);
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("build decision QA runtime")?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .context("build decision QA HTTP client")?;

    let (base_url, _guard) = if let Some(ep) = &cfg.external_endpoint {
        (ep.clone(), None)
    } else {
        let port = free_port()?;
        let base_url = format!("http://127.0.0.1:{port}");
        progress(format!(
            "Phase 3 QA: starting {} ({})",
            cfg.model_label,
            cfg.backend.as_str()
        ));
        let mut guard = spawn_server(&cfg, port)?;
        runtime.block_on(wait_for_health(&client, &base_url, &mut guard.child))?;
        (base_url, Some(guard))
    };

    let page_count = project["pages"].as_array().map(Vec::len).unwrap_or(0);
    let mut summary = QaSummary {
        backend: cfg.backend.as_str().to_owned(),
        model: cfg.model_label.clone(),
        checked: 0,
        flagged: 0,
    };
    let yes_no = [("no", "The answer is no."), ("yes", "The answer is yes.")];

    for page_index in 0..page_count {
        super::check_cancel(cancel)?;
        let clean_path = resolve_job_image(
            job,
            &project["pages"][page_index],
            &[
                "corrected_cleaned_image_path",
                "cleaned_image_path",
                "image_path",
            ],
        );
        let rendered_path = resolve_job_image(
            job,
            &project["pages"][page_index],
            &[
                "rendered_image_path",
                "corrected_cleaned_image_path",
                "image_path",
            ],
        );
        let (Some(clean_path), Some(rendered_path)) = (clean_path, rendered_path) else {
            continue;
        };
        let clean_img = fukidashi_mcp::domain::open_image_guessed(&clean_path)?.into_rgb8();
        let rendered_img = if rendered_path == clean_path {
            clean_img.clone()
        } else {
            fukidashi_mcp::domain::open_image_guessed(&rendered_path)?.into_rgb8()
        };

        let Some(bubbles) = project["pages"][page_index]
            .get_mut("bubbles")
            .and_then(Value::as_array_mut)
        else {
            continue;
        };
        let mut page_checked = 0usize;
        let mut page_flagged = 0usize;
        progress(format!(
            "Phase 3 QA: checking page {}/{}",
            page_index + 1,
            page_count
        ));

        for bubble in bubbles.iter_mut() {
            super::check_cancel(cancel)?;
            if bubble["preserve_source"] == true {
                continue;
            }
            let Some(bbox) = bubble
                .get("bbox")
                .and_then(|v| serde_json::from_value::<Rect>(v.clone()).ok())
            else {
                continue;
            };
            let source = bubble["source_text"]
                .as_str()
                .or_else(|| bubble["source_ocr"].as_str())
                .unwrap_or("")
                .trim()
                .to_owned();
            let translation = bubble["translation"]
                .as_str()
                .or_else(|| bubble["text"].as_str())
                .unwrap_or("")
                .trim()
                .to_owned();
            if source.is_empty() && translation.is_empty() {
                continue;
            }
            let Ok(clean_b64) = crop_padded_png_b64(&clean_img, bbox, 8.0) else {
                continue;
            };
            let Ok(rendered_b64) = crop_padded_png_b64(&rendered_img, bbox, 8.0) else {
                continue;
            };
            page_checked += 1;
            summary.checked += 1;
            let mut bubble_flagged = false;

            // 1. Smudge / leftover text on cleaned bubble
            if let Ok(probs) = runtime.block_on(ask_decision(
                &client,
                &base_url,
                &clean_b64,
                "Check cleaned manga speech bubble before typesetting.",
                "bad_clean",
                "Does this speech bubble look smudged, blurry, or partially erased with leftover garbled text?",
                &yes_no,
                cfg.temperature,
            )) && let Some(&p_yes) = probs.get("yes")
                && p_yes >= FLAG_BAD_CLEAN_THRESHOLD
            {
                push_flag(
                    bubble,
                    format!("Decision QA: possible bad clean/smudge ({:.0}%)", p_yes * 100.0),
                );
                bubble_flagged = true;
            }

            // 2. Overflow / clipped lettering on rendered bubble
            if let Ok(probs) = runtime.block_on(ask_decision(
                &client,
                &base_url,
                &rendered_b64,
                "Rendered translated manga speech bubble.",
                "layout_error",
                "Is the translated text clipped at the edges, overflowing outside the speech bubble, or badly formatted?",
                &yes_no,
                cfg.temperature,
            )) && let Some(&p_yes) = probs.get("yes")
                && p_yes >= FLAG_OVERFLOW_THRESHOLD
            {
                push_flag(
                    bubble,
                    format!("Decision QA: possible overflow/layout issue ({:.0}%)", p_yes * 100.0),
                );
                bubble_flagged = true;
            }

            // 3. Semantic translation check (source vs translated)
            if !source.is_empty()
                && !translation.is_empty()
                && let Ok(probs) = runtime.block_on(ask_decision(
                    &client,
                    &base_url,
                    &rendered_b64,
                    &format!("Source: {source}\nTranslation: {translation}"),
                    "accurate_translation",
                    "Does the translation accurately preserve the meaning and tone of the source text?",
                    &yes_no,
                    cfg.temperature,
                ))
                && let Some(&p_no) = probs.get("no")
                && p_no >= FLAG_MISMATCH_THRESHOLD
            {
                push_flag(
                    bubble,
                    format!("Decision QA: check translation meaning ({:.0}% mismatch)", p_no * 100.0),
                );
                bubble_flagged = true;
            }

            if bubble_flagged {
                page_flagged += 1;
                summary.flagged += 1;
            }
        }

        project["pages"][page_index]["desktop_auto"]["decision_qa"] = json!({
            "backend": summary.backend,
            "model": summary.model,
            "checked": page_checked,
            "flagged": page_flagged,
        });
    }

    // `_guard` drops right here and kills llama-server, freeing all VRAM.
    drop(_guard);
    if summary.checked > 0 || summary.flagged > 0 {
        progress(format!(
            "Phase 3 QA done ({}): checked {} bubbles, flagged {}",
            summary.backend, summary.checked, summary.flagged
        ));
    }
    Ok(Some(summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn softmax_scales_symbol_logprobs_and_ignores_noise() {
        let mut sym_map = HashMap::new();
        sym_map.insert('A', "no");
        sym_map.insert('B', "yes");
        let top_lp = vec![
            json!({"token": " B", "logprob": -0.2}),
            json!({"token": "A", "logprob": -2.0}),
            json!({"token": "\n", "logprob": -5.0}),
        ];
        let probs = score_symbol_logprobs(&top_lp, &sym_map, TEMP_2B);
        assert!(probs["yes"] > probs["no"]);
        assert!((probs["yes"] + probs["no"] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn backend_detection_prefers_cuda_then_vulkan_then_cpu() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("llama-server.exe");
        std::fs::write(&bin, b"").unwrap();
        assert_eq!(detect_backend_for_server(&bin), GpuBackend::Cpu);
        std::fs::write(dir.path().join("ggml-vulkan.dll"), b"").unwrap();
        assert_eq!(detect_backend_for_server(&bin), GpuBackend::Vulkan);
        std::fs::write(dir.path().join("ggml-cuda.dll"), b"").unwrap();
        assert_eq!(detect_backend_for_server(&bin), GpuBackend::Cuda);
    }

    #[test]
    fn model_label_selects_matching_temperature() {
        let (_, t2) = infer_temp_and_label(Path::new("intern-decision-2b-q8_0.gguf"));
        let (_, t08) = infer_temp_and_label(Path::new("intern-decision-0.8b-q8_0.gguf"));
        assert!((t2 - TEMP_2B).abs() < 1e-9);
        assert!((t08 - TEMP_0_8B).abs() < 1e-9);
    }
}
