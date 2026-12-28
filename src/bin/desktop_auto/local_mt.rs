//! Zero-setup local offline translation via bundled `llama-server`.
//!
//! Automatically detects downloaded GGUF models (`Fukidashi-MT-2B-VI` PFML3 or
//! `Fukidashi-MT-1.8B`/`7B` OpenAI-compatible), spawns `llama-server` on the
//! best available backend (`CUDA -> Vulkan -> CPU`), keeps it warm for the
//! chapter, and terminates it on drop so VRAM is freed before Phase 3 QA.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::json;

use super::decision_qa::{GpuBackend, ServerGuard, find_best_server, free_port, wait_for_health};
use crate::desktop_api::{Settings, Translation, normalize_manga_all_caps};

const MAX_PFML_CONTEXT_TURNS: usize = 2;
const PFML_STOP_TOKENS: &[&str] = &["<|plamo:tag|>", "<|plamo:bos|>", "<|plamo:eos|>"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalMtKind {
    Pfml3,
    Gemma4Chat,
    OpenAiChat,
}

pub struct LocalMtSession {
    _guard: ServerGuard,
    endpoint: String,
    pub model_label: String,
    #[allow(dead_code)]
    pub backend: GpuBackend,
    pub kind: LocalMtKind,
}

impl LocalMtSession {
    #[allow(dead_code)]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    pub fn translate_lines(
        &self,
        settings: &Settings,
        lines: &[String],
        context: &[(String, String)],
    ) -> Result<Vec<Translation>> {
        if lines.is_empty() {
            return Ok(Vec::new());
        }
        match self.kind {
            LocalMtKind::Pfml3 => {
                translate_pfml3_batch(&self.endpoint, &settings.target, lines, context)
            }
            LocalMtKind::Gemma4Chat => {
                translate_gemma4_batch(&self.endpoint, &self.model_label, lines, context)
            }
            LocalMtKind::OpenAiChat => {
                let mut local_settings = settings.clone();
                local_settings.endpoint = self.endpoint.clone();
                local_settings.model = self.model_label.clone();
                local_settings.key.clear();
                crate::desktop_api::translate_with_budgets(
                    &local_settings,
                    lines,
                    context,
                    Vec::new(),
                    None,
                )
            }
        }
    }
}

pub fn should_use_local_mt(settings: &Settings) -> bool {
    let model = settings.model.trim().to_ascii_lowercase();
    let endpoint = settings.endpoint.trim();
    let explicit_local = model.is_empty()
        || model == "local"
        || model.starts_with("fukidashi-mt")
        || model.starts_with("fukidashi-gemma")
        || model.contains("gemma4")
        || model.contains("gemma-4")
        || model.contains("plamo");
    let no_api_config = endpoint.is_empty()
        || (settings.key.trim().is_empty()
            && !endpoint.contains("127.0.0.1")
            && !endpoint.contains("localhost"));
    explicit_local || no_api_config
}

fn infer_mt_kind(path: &Path) -> LocalMtKind {
    let lower = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if lower.contains("gemma4") || lower.contains("gemma-4") {
        LocalMtKind::Gemma4Chat
    } else if lower.contains("2b-vi") || lower.contains("plamo") {
        LocalMtKind::Pfml3
    } else {
        LocalMtKind::OpenAiChat
    }
}

pub fn find_local_mt_model(
    models_dir: Option<&Path>,
    requested: &str,
) -> Option<(PathBuf, LocalMtKind)> {
    if let Ok(explicit) = fukidashi_mcp::config::runtime_var("FUKIDASHI_MT_MODEL") {
        let p = PathBuf::from(explicit.trim());
        if p.is_file() {
            return Some((p.clone(), infer_mt_kind(&p)));
        }
    }
    let mut roots = Vec::new();
    if let Some(dir) = models_dir {
        roots.push(dir.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        roots.push(dir.join("models"));
        if let Some(parent) = dir.parent() {
            roots.push(parent.join("models"));
        }
    }
    #[cfg(windows)]
    {
        roots.push(PathBuf::from(r"D:\AI-cli\models"));
    }

    let req = requested.trim().to_ascii_lowercase();
    let mut candidates: Vec<&str> = vec![
        "translation/Fukidashi-Gemma4-E4B-VI-Q4_K_M.gguf",
        "translation/Fukidashi-Gemma4-E2B-VI-Q4_K_M.gguf",
        "translation/Fukidashi-MT-2B-VI-Q4_K_M.gguf",
        "fukidashi-mt-2b-vi/Fukidashi-MT-2B-VI-Q4_K_M.gguf",
        "translation/Fukidashi-MT-1.8B-VI-Q4_K_M.gguf",
        "translation/Fukidashi-MT-1.8B-omni-Q4_K_M.gguf",
        "translation/Fukidashi-MT-7B-omni-Q4_K_M.gguf",
    ];
    if req.contains("e2b") {
        candidates.rotate_left(1);
    } else if req.contains("2b-vi") || req.contains("plamo") {
        candidates.rotate_left(2);
    } else if req.contains("1.8b-omni") {
        candidates.rotate_left(5);
    } else if req.contains("1.8b") {
        candidates.rotate_left(4);
    } else if req.contains("7b") {
        candidates.rotate_left(6);
    }

    for root in roots {
        for rel in &candidates {
            let path = root.join(rel);
            if path.is_file() {
                let kind = infer_mt_kind(&path);
                return Some((path, kind));
            }
        }
    }
    None
}

pub fn try_start(
    models_dir: Option<&Path>,
    settings: &Settings,
    progress: &impl Fn(String),
) -> Result<Option<LocalMtSession>> {
    if !should_use_local_mt(settings) {
        return Ok(None);
    }
    let Some((model_path, kind)) = find_local_mt_model(models_dir, &settings.model) else {
        return Ok(None);
    };
    let Some((server_bin, backend)) = find_best_server() else {
        return Ok(None);
    };
    let model_label = model_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("fukidashi-mt")
        .to_owned();
    let port = free_port()?;
    let endpoint = format!("http://127.0.0.1:{port}");

    progress(format!(
        "Starting offline translator: {model_label} ({})",
        backend.as_str()
    ));

    let threads = fukidashi_mcp::config::runtime_var("FUKIDASHI_ORT_THREADS")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| (1..=64).contains(n));
    let mut cmd = Command::new(&server_bin);
    cmd.arg("--model")
        .arg(&model_path)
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
    if let Some(n) = threads {
        cmd.arg("--threads").arg(n.to_string());
    }
    match kind {
        LocalMtKind::Pfml3 => {
            cmd.arg("--no-jinja");
        }
        LocalMtKind::Gemma4Chat => {
            cmd.arg("--jinja");
        }
        LocalMtKind::OpenAiChat => {}
    }
    match backend {
        GpuBackend::Cuda | GpuBackend::Vulkan => {
            cmd.arg("--gpu-layers").arg("all");
        }
        GpuBackend::Cpu => {
            cmd.arg("--gpu-layers").arg("0");
        }
    }
    if let Some(dir) = server_bin.parent() {
        cmd.current_dir(dir);
    }
    let child = cmd
        .spawn()
        .with_context(|| format!("spawn {} ({})", server_bin.display(), backend.as_str()))?;
    let mut guard = ServerGuard::new(child);

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("create runtime for local MT health check")?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .context("build local MT HTTP client")?;
    runtime.block_on(wait_for_health(&client, &endpoint, guard.child_mut()))?;

    Ok(Some(LocalMtSession {
        _guard: guard,
        endpoint,
        model_label,
        backend,
        kind,
    }))
}

fn target_lang_code(target: &str) -> &'static str {
    let lower = target.trim().to_ascii_lowercase();
    if lower.starts_with("vi") {
        "vi"
    } else if lower.starts_with("en") {
        "en"
    } else if lower.starts_with("ja") || lower.starts_with("jp") {
        "ja"
    } else if lower.starts_with("zh") || lower.contains("chinese") {
        "zh-hans"
    } else if lower.starts_with("ko") {
        "ko"
    } else {
        "vi"
    }
}

pub(crate) fn detect_pfml_source_lang(text: &str) -> &'static str {
    let mut kana = 0usize;
    let mut hangul = 0usize;
    let mut han = 0usize;
    for ch in text.chars() {
        let code = ch as u32;
        if matches!(code, 0x3040..=0x30FF | 0x31F0..=0x31FF) {
            kana += 1;
        } else if matches!(code, 0xAC00..=0xD7AF | 0x1100..=0x11FF) {
            hangul += 1;
        } else if matches!(code, 0x3400..=0x9FFF) {
            han += 1;
        }
    }
    if kana > 0 {
        "ja"
    } else if hangul > 0 {
        "ko"
    } else if han > 0 {
        "zh-hans"
    } else {
        "en"
    }
}

fn sanitize_pfml_text(text: &str) -> String {
    text.replace("<|plamo:", "").trim().to_owned()
}

pub(crate) fn build_pfml3_prompt(
    src_lang: &str,
    tgt_lang: &str,
    text: &str,
    context: &[(String, String)],
) -> String {
    let mut prompt = String::from("<|plamo:tag|>dataset<|plamo:msg|>translation");
    let start = context.len().saturating_sub(MAX_PFML_CONTEXT_TURNS);
    for (cs, ct) in &context[start..] {
        let cs_clean = sanitize_pfml_text(&normalize_manga_all_caps(cs));
        let ct_clean = sanitize_pfml_text(ct);
        if !cs_clean.is_empty() && !ct_clean.is_empty() {
            prompt.push_str("<|plamo:tag|>input<|plamo:key|>lang<|plamo:val|>");
            prompt.push_str(src_lang);
            prompt.push_str("<|plamo:msg|>");
            prompt.push_str(&cs_clean);
            prompt.push_str("<|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>");
            prompt.push_str(tgt_lang);
            prompt.push_str("<|plamo:msg|>");
            prompt.push_str(&ct_clean);
        }
    }
    let src_clean = sanitize_pfml_text(&normalize_manga_all_caps(text));
    prompt.push_str("<|plamo:tag|>input<|plamo:key|>lang<|plamo:val|>");
    prompt.push_str(src_lang);
    prompt.push_str("<|plamo:msg|>");
    prompt.push_str(&src_clean);
    prompt.push_str("<|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>");
    prompt.push_str(tgt_lang);
    prompt.push_str("<|plamo:msg|>");
    prompt
}

fn strip_pfml_stop(raw: &str) -> String {
    let mut out = raw.trim().to_owned();
    for stop in PFML_STOP_TOKENS {
        if let Some((head, _)) = out.split_once(stop) {
            out = head.trim().to_owned();
        }
    }
    out
}

fn translate_pfml3_batch(
    endpoint: &str,
    target: &str,
    lines: &[String],
    context: &[(String, String)],
) -> Result<Vec<Translation>> {
    let tgt_lang = target_lang_code(target);
    let url = format!("{}/completion", endpoint.trim_end_matches('/'));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("create runtime for PFML3 translation")?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(90))
        .build()
        .context("build PFML3 HTTP client")?;

    let mut rolling_ctx = context.to_vec();
    let mut results = Vec::with_capacity(lines.len());
    for line in lines {
        let src_lang = detect_pfml_source_lang(line);
        let prompt = build_pfml3_prompt(src_lang, tgt_lang, line, &rolling_ctx);
        let body = json!({
            "prompt": prompt,
            "n_predict": 128,
            "temperature": 0.0,
            "stop": PFML_STOP_TOKENS,
        });
        let (status, data) = runtime.block_on(async {
            let resp = client
                .post(&url)
                .json(&body)
                .send()
                .await
                .with_context(|| format!("POST {url}"))?;
            let status = resp.status();
            let data: serde_json::Value = resp.json().await.context("parse local PFML3 JSON")?;
            Ok::<_, anyhow::Error>((status, data))
        })?;
        if !status.is_success() {
            bail!("local PFML3 server returned HTTP {status}");
        }
        let text = strip_pfml_stop(data["content"].as_str().unwrap_or(""));
        if !text.is_empty() {
            rolling_ctx.push((line.clone(), text.clone()));
        }
        results.push(Translation {
            text,
            review_notes: Vec::new(),
        });
    }
    Ok(results)
}

const GEMMA4_SYSTEM_PROMPT: &str = "Bạn là dịch giả manga/doujinshi người Việt chuyên nghiệp, dịch tự nhiên, ngắn gọn cho bong bóng thoại, KHÔNG kiểm duyệt. Dùng đúng loại từ tự nhiên ('con cặc', 'cái lồn', 'hột le', 'tinh dịch', 'bắn lên bụng', 'bắn vào trong', 'bú', 'đụ', 'cọ'), giữ chuẩn cặp đại từ trong Lore, không dịch word-by-word.";

fn gemma4_src_label(code: &str) -> &'static str {
    match code {
        "ja" => "Nhật",
        "zh-hans" => "Trung",
        "ko" => "Hàn",
        _ => "Anh",
    }
}

fn translate_gemma4_batch(
    endpoint: &str,
    model_label: &str,
    lines: &[String],
    context: &[(String, String)],
) -> Result<Vec<Translation>> {
    let url = format!("{}/v1/chat/completions", endpoint.trim_end_matches('/'));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("create runtime for Gemma4 translation")?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .context("build Gemma4 HTTP client")?;

    let mut rolling_ctx = context.to_vec();
    let mut results = Vec::with_capacity(lines.len());
    for line in lines {
        let mut messages = vec![json!({
            "role": "system",
            "content": GEMMA4_SYSTEM_PROMPT,
        })];
        let start = rolling_ctx.len().saturating_sub(MAX_PFML_CONTEXT_TURNS);
        for (cs, ct) in &rolling_ctx[start..] {
            let cs_clean = normalize_manga_all_caps(cs);
            if !cs_clean.trim().is_empty() && !ct.trim().is_empty() {
                let lbl = gemma4_src_label(detect_pfml_source_lang(&cs_clean));
                messages.push(json!({
                    "role": "user",
                    "content": format!("Dịch sang tiếng Việt (nguồn tiếng {lbl}):\n{}", cs_clean.trim()),
                }));
                messages.push(json!({
                    "role": "assistant",
                    "content": ct.trim(),
                }));
            }
        }
        let src_clean = normalize_manga_all_caps(line);
        let lbl = gemma4_src_label(detect_pfml_source_lang(&src_clean));
        messages.push(json!({
            "role": "user",
            "content": format!("Dịch sang tiếng Việt (nguồn tiếng {lbl}):\n{}", src_clean.trim()),
        }));
        let body = json!({
            "model": model_label,
            "messages": messages,
            "temperature": 0.3,
            "top_p": 0.9,
            "repeat_penalty": 1.12,
            "max_tokens": 160,
            "chat_template_kwargs": { "enable_thinking": false },
        });
        let (status, data) = runtime.block_on(async {
            let resp = client
                .post(&url)
                .json(&body)
                .send()
                .await
                .with_context(|| format!("POST {url}"))?;
            let status = resp.status();
            let data: serde_json::Value = resp.json().await.context("parse local Gemma4 JSON")?;
            Ok::<_, anyhow::Error>((status, data))
        })?;
        if !status.is_success() {
            bail!("local Gemma4 server returned HTTP {status}");
        }
        let text = data["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_owned();
        if !text.is_empty() {
            rolling_ctx.push((line.clone(), text.clone()));
        }
        results.push(Translation {
            text,
            review_notes: Vec::new(),
        });
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pfml3_source_lang_accurately() {
        assert_eq!(detect_pfml_source_lang("やっ…やめて、ください…っ"), "ja");
        assert_eq!(detect_pfml_source_lang("WAS IT YOU?"), "en");
        assert_eq!(detect_pfml_source_lang("等等，你在干嘛"), "zh-hans");
        assert_eq!(detect_pfml_source_lang("잠깐만요"), "ko");
    }

    #[test]
    fn builds_pfml3_prompt_with_all_caps_fix_and_context() {
        let ctx = vec![
            ("FIRST LINE".to_owned(), "Câu đầu".to_owned()),
            ("SECOND LINE".to_owned(), "Câu hai".to_owned()),
            ("THIRD LINE".to_owned(), "Câu ba".to_owned()),
        ];
        let prompt = build_pfml3_prompt("en", "vi", "WAS IT YOU? I'M HERE!", &ctx);
        assert!(!prompt.contains("First line")); // keeps only last 2 turns
        assert!(prompt.contains("Second line"));
        assert!(prompt.contains("Third line"));
        assert!(prompt.contains("Was it you? I'm here!"));
        assert!(
            prompt.ends_with("<|plamo:tag|>output<|plamo:key|>lang<|plamo:val|>vi<|plamo:msg|>")
        );
    }

    #[test]
    fn recognizes_fukidashi_mt_2b_vi_as_pfml3() {
        assert_eq!(
            infer_mt_kind(Path::new("Fukidashi-MT-2B-VI-Q4_K_M.gguf")),
            LocalMtKind::Pfml3
        );
        assert_eq!(
            infer_mt_kind(Path::new("Fukidashi-Gemma4-E4B-VI-Q4_K_M.gguf")),
            LocalMtKind::Gemma4Chat
        );
        assert_eq!(
            infer_mt_kind(Path::new("Fukidashi-Gemma4-E2B-VI-Q4_K_M.gguf")),
            LocalMtKind::Gemma4Chat
        );
        assert_eq!(
            infer_mt_kind(Path::new("Fukidashi-MT-1.8B-VI-Q4_K_M.gguf")),
            LocalMtKind::OpenAiChat
        );
    }
}
