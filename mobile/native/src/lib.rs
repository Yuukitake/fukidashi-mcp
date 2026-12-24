//! Mobile C ABI around the existing standalone desktop JSON bridge.
//!
//! A call is serialized because the existing JSON bridge has shared mutable
//! runtime state; config overrides themselves remain thread-local.
//! `_env` changes are restricted to documented runtime knobs and restored
//! before returning. No API credentials are accepted through `_env`.

use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

#[path = "../../../src/bin/desktop_api/mod.rs"]
mod desktop_api;
#[path = "../../../src/bin/desktop_auto/mod.rs"]
mod desktop_auto;
#[path = "../../../src/bin/desktop_bridge/mod.rs"]
mod desktop_bridge;
#[path = "../../../src/bin/desktop_import/mod.rs"]
mod desktop_import;

static CALL_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

const ENV_WHITELIST: &[&str] = &[
    "FUKIDASHI_STORAGE_ROOT",
    "FUKIDASHI_MODELS_DIR",
    "FUKIDASHI_JOBS_ROOT",
    "FUKIDASHI_JOBS_DIR",
    "FUKIDASHI_CACHE_DIR",
    "FUKIDASHI_TEMP_DIR",
    "FUKIDASHI_RUNTIME_DIR",
    "FUKIDASHI_EXPORTS_DIR",
    "ORT_DYLIB_PATH",
    "ORT_GPU_DEPS_DIR",
    "FUKIDASHI_ORT_THREADS",
    "FUKIDASHI_PROVIDER",
    "FUKIDASHI_TARGET_LANGUAGE",
    "FUKIDASHI_SESSION_RECYCLE_PAGES",
    "FUKIDASHI_GPU_MEMORY_LIMIT_MIB",
    "FUKIDASHI_RETAIN_STAGE_SESSIONS",
    "FUKIDASHI_FONT_DIRS",
    "FUKIDASHI_FONT_PATH",
    "FUKIDASHI_OCR_CUSTOM_EN_MODEL",
    "FUKIDASHI_OCR_CUSTOM_EN_DICT",
    "FUKIDASHI_OCR_CUSTOM_LATIN_MODEL",
    "FUKIDASHI_OCR_CUSTOM_LATIN_DICT",
    "FUKIDASHI_OCR_CUSTOM_HAN_MODEL",
    "FUKIDASHI_OCR_CUSTOM_HAN_DICT",
    "FUKIDASHI_OCR_CUSTOM_KO_MODEL",
    "FUKIDASHI_OCR_CUSTOM_KO_DICT",
    "FUKIDASHI_OCR_SENSITIVITY",
    "FUKIDASHI_FAST_BUBBLE_OCR",
    "FUKIDASHI_API_TIMEOUT",
    "FUKIDASHI_API_RETRIES",
    "FUKIDASHI_API_MINIMAL",
    "FUKIDASHI_LLAMA_SERVER",
    "FUKIDASHI_MT_MODEL",
    "FUKIDASHI_DECISION_QA",
];

/// Run one desktop bridge JSON operation. Returns an owned UTF-8 JSON string;
/// release it with [`fuki_free`]. The result envelope matches the CLI bridge.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fuki_run(input: *const c_char) -> *mut c_char {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if input.is_null() {
            return failure("request pointer is null");
        }
        // SAFETY: the ABI contract requires a valid NUL-terminated string for
        // the duration of this call.
        let input = unsafe { CStr::from_ptr(input) };
        if input.to_bytes().len() > 8 * 1024 * 1024 {
            return failure("request exceeds the 8 MiB limit");
        }
        let Ok(input) = input.to_str() else {
            return failure("request is not valid UTF-8");
        };
        run_request(input)
    }))
    .unwrap_or_else(|_| failure("native bridge panicked"));
    CString::new(result.to_string())
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// Release a string returned by [`fuki_run`]. Null is accepted.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fuki_free(value: *mut c_char) {
    if !value.is_null() {
        // SAFETY: pointer is exclusively returned by CString::into_raw above.
        drop(unsafe { CString::from_raw(value) });
    }
}

fn failure(message: &str) -> Value {
    json!({"ok": false, "error": message})
}

fn run_request(input: &str) -> Value {
    let lock = CALL_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let request: Value = match serde_json::from_str(input) {
        Ok(value) => value,
        Err(error) => return failure(&format!("parse bridge request JSON: {error}")),
    };
    let env_changes = match read_env_changes(&request) {
        Ok(changes) => changes,
        Err(error) => return failure(&error),
    };
    let event_path = match request.get("_events") {
        None | Some(Value::Null) => None,
        Some(Value::String(path)) => match validate_event_path(Path::new(path)) {
            Ok(path) => Some(path),
            Err(error) => return failure(&error),
        },
        _ => return failure("_events must be an absolute local file path"),
    };

    fukidashi_mcp::config::with_runtime_overrides(env_changes, || {
        desktop_bridge::handle_json(
            input,
            event_path.map(|path| {
                Box::new(move |event: &Value| {
                    let _ = append_event(&path, event);
                }) as Box<dyn FnMut(&Value)>
            }),
        )
        .unwrap_or_else(|error| failure(&format!("{error:#}")))
    })
}

fn read_env_changes(request: &Value) -> Result<Vec<(String, Option<std::ffi::OsString>)>, String> {
    let Some(value) = request.get("_env") else {
        return Ok(Vec::new());
    };
    let object = value.as_object().ok_or("_env must be an object")?;
    let mut changes = Vec::with_capacity(object.len());
    for (key, value) in object {
        if !ENV_WHITELIST.contains(&key.as_str()) {
            return Err(format!("runtime environment key is not allowed: {key}"));
        }
        let value = match value {
            Value::String(value) if !value.contains('\0') && value.len() <= 4096 => {
                Some(value.clone())
            }
            Value::Null => None,
            _ => return Err(format!("_env.{key} must be a string or null")),
        };
        changes.push((key.clone(), value.map(std::ffi::OsString::from)));
    }
    Ok(changes)
}

fn validate_event_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err("_events must be an absolute path without parent traversal".to_owned());
    }
    if path.to_string_lossy().starts_with("\\\\") {
        return Err("network event paths are not allowed".to_owned());
    }
    let parent = path
        .parent()
        .ok_or("_events path has no parent directory")?;
    let name = path.file_name().ok_or("_events path has no file name")?;
    let parent =
        fs::canonicalize(parent).map_err(|error| format!("resolve _events parent: {error}"))?;
    let resolved = parent.join(name);
    if let Ok(metadata) = fs::symlink_metadata(&resolved) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err("_events target must be a regular local file".to_owned());
        }
    }
    Ok(resolved)
}

fn append_event(path: &Path, event: &Value) -> std::io::Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    serde_json::to_writer(&mut file, event).map_err(std::io::Error::other)?;
    file.write_all(b"\n")?;
    file.flush()
}
