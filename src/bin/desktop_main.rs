//! Standalone desktop entry point for opening or preparing Fukidashi projects.

use std::path::PathBuf;

use clap::Parser;

mod desktop_api;
mod desktop_auto;
mod desktop_bridge;
#[path = "desktop_import/mod.rs"]
mod desktop_import;
mod desktop_launcher;
mod desktop_tui;
mod editor_startup;
pub(crate) use editor_startup::ExitState;
pub(crate) const STANDALONE: bool = true;

#[derive(Debug, Parser)]
#[command(
    name = "fukidashi-desktop",
    version,
    about = "Open or prepare a Fukidashi project"
)]
struct DesktopCli {
    /// Existing project directory or folder of images to prepare.
    project_dir: Option<PathBuf>,
    /// Run OCR and translation for the positional folder.
    #[arg(long)]
    auto: bool,
    /// Configure a chapter in the terminal before opening the visual editor.
    #[arg(long, conflicts_with = "auto")]
    tui: bool,
    /// Run the newline-delimited JSON desktop bridge.
    #[arg(long)]
    bridge: bool,
    /// Print the prepared job path and exit after --auto completes.
    #[arg(long, requires = "auto")]
    prepare_only: bool,
    /// Run Phase 3 Decision QA auto-flagging on an existing project directory.
    #[arg(long, conflicts_with_all = ["auto", "tui", "bridge"])]
    qa: bool,
}

fn main() -> std::process::ExitCode {
    if std::env::args_os().any(|arg| arg == "--bridge") {
        return std::process::ExitCode::from(desktop_bridge::run() as u8);
    }
    let cli = DesktopCli::parse();
    let code = if cli.qa {
        run_headless_qa(cli.project_dir)
    } else if cli.auto {
        run_headless_auto(cli.project_dir, cli.prepare_only)
    } else {
        run_standalone(cli.project_dir, cli.tui)
    };
    std::process::ExitCode::from(code as u8)
}

fn run_headless_qa(project_dir: Option<PathBuf>) -> i32 {
    let Some(folder) = project_dir else {
        eprintln!("--qa requires a project directory containing project.json");
        return editor_startup::EXIT_ERROR;
    };
    let job = match std::fs::canonicalize(&folder) {
        Ok(path) if path.join("project.json").is_file() => path,
        Ok(path) => {
            eprintln!("{} does not contain project.json", path.display());
            return editor_startup::EXIT_ERROR;
        }
        Err(error) => {
            eprintln!("cannot resolve {}: {error}", folder.display());
            return editor_startup::EXIT_ERROR;
        }
    };
    let project_path = job.join("project.json");
    let mut project: serde_json::Value = match std::fs::read(&project_path).and_then(|b| {
        serde_json::from_slice(&b).map_err(std::io::Error::other)
    }) {
        Ok(v) => v,
        Err(error) => {
            eprintln!("cannot read {}: {error}", project_path.display());
            return editor_startup::EXIT_ERROR;
        }
    };
    let models_dir = fukidashi_mcp::config::Config::resolve(&fukidashi_mcp::config::ConfigArgs {
        models_dir: None,
        ort_dylib: None,
    })
    .ok()
    .map(|c| c.models_dir);
    let cancel = std::sync::atomic::AtomicBool::new(false);
    match desktop_auto::decision_qa::run_phase3(
        &job,
        &mut project,
        models_dir.as_deref(),
        &|msg| eprintln!("{msg}"),
        &cancel,
    ) {
        Ok(Some(summary)) => {
            if let Err(error) = fukidashi_mcp::editor::atomic_json_save(&project_path, &project) {
                eprintln!("cannot save {}: {error:#}", project_path.display());
                return editor_startup::EXIT_ERROR;
            }
            println!(
                "{}",
                serde_json::json!({
                    "backend": summary.backend,
                    "model": summary.model,
                    "checked": summary.checked,
                    "flagged": summary.flagged,
                })
            );
            editor_startup::EXIT_OK
        }
        Ok(None) => {
            eprintln!("No decision model found (or disabled via FUKIDASHI_DECISION_QA=0).");
            editor_startup::EXIT_ERROR
        }
        Err(error) => {
            eprintln!("Decision QA failed: {error:#}");
            editor_startup::EXIT_ERROR
        }
    }
}

fn run_standalone(project_dir: Option<PathBuf>, tui: bool) -> i32 {
    let selected = match project_dir {
        Some(path) => path,
        None => match rfd::FileDialog::new()
            .set_title("Open Fukidashi project or image folder")
            .pick_folder()
        {
            Some(path) => path,
            None => return editor_startup::EXIT_CLOSED,
        },
    };
    let selected = if tui && !selected.join("project.json").is_file() {
        match desktop_tui::launch(selected) {
            Ok(Some(job)) => job,
            Ok(None) => return editor_startup::EXIT_CLOSED,
            Err(error) => {
                eprintln!("Fukidashi: {error:#}");
                return editor_startup::EXIT_ERROR;
            }
        }
    } else {
        selected
    };
    let selected = match std::fs::canonicalize(&selected) {
        Ok(path) if path.is_dir() => path,
        Ok(path) => {
            editor_startup::show_dialog(
                "Cannot open folder",
                &format!("{} is not a directory.", path.display()),
                rfd::MessageLevel::Error,
            );
            return editor_startup::EXIT_ERROR;
        }
        Err(error) => {
            editor_startup::show_dialog(
                "Cannot open folder",
                &format!("Cannot resolve {}: {error}", selected.display()),
                rfd::MessageLevel::Error,
            );
            return editor_startup::EXIT_ERROR;
        }
    };

    if !selected.join("project.json").is_file() {
        return match desktop_launcher::launch(selected, desktop_launcher::load_settings()) {
            Ok(()) => editor_startup::EXIT_OK,
            Err(error) => {
                editor_startup::show_dialog(
                    "Desktop setup failed",
                    &format!("{error:#}"),
                    rfd::MessageLevel::Error,
                );
                editor_startup::EXIT_ERROR
            }
        };
    }

    let project_path = selected.join("project.json");
    match std::fs::read(&project_path).and_then(|bytes| {
        serde_json::from_slice::<serde_json::Value>(&bytes).map_err(std::io::Error::other)
    }) {
        Ok(value)
            if value
                .get("pages")
                .and_then(serde_json::Value::as_array)
                .and_then(|pages| pages.first())
                .and_then(|page| page.get("image_path"))
                .and_then(serde_json::Value::as_str)
                .is_some() => {}
        Ok(_) => {
            editor_startup::show_dialog(
                "Invalid Fukidashi project",
                &format!(
                    "{} must contain a non-empty pages array with an image_path on its first page.",
                    project_path.display()
                ),
                rfd::MessageLevel::Error,
            );
            return editor_startup::EXIT_ERROR;
        }
        Err(error) => {
            editor_startup::show_dialog(
                "Invalid Fukidashi project",
                &format!("Could not read {}: {error}", project_path.display()),
                rfd::MessageLevel::Error,
            );
            return editor_startup::EXIT_ERROR;
        }
    }

    let (review, lease) = match ensure_desktop_review(&selected) {
        Ok(review) => review,
        Err(error) => {
            editor_startup::show_dialog(
                "Cannot initialize review",
                &error.to_string(),
                rfd::MessageLevel::Error,
            );
            return editor_startup::EXIT_ERROR;
        }
    };
    editor_startup::run_with_cli(
        selected,
        Some(review.review_session_id),
        Some(review.revision),
        None,
        Some(lease),
    )
}

fn run_headless_auto(folder: Option<PathBuf>, prepare_only: bool) -> i32 {
    let Some(folder) = folder else {
        eprintln!("--auto requires an image folder as the positional argument");
        return editor_startup::EXIT_ERROR;
    };
    let folder = match std::fs::canonicalize(&folder) {
        Ok(path) if path.is_dir() => path,
        Ok(path) => {
            eprintln!("{} is not a directory", path.display());
            return editor_startup::EXIT_ERROR;
        }
        Err(error) => {
            eprintln!("cannot resolve {}: {error}", folder.display());
            return editor_startup::EXIT_ERROR;
        }
    };
    let job = if folder.join("project.json").is_file() {
        folder
    } else {
        match desktop_import::import_folder(&folder) {
            Ok(job) => job,
            Err(error) => {
                eprintln!("cannot import image folder: {error:#}");
                return editor_startup::EXIT_ERROR;
            }
        }
    };

    let mut settings = desktop_api::Settings::default();
    if let Ok(value) = std::env::var("FUKIDASHI_API_ENDPOINT") {
        settings.endpoint = value;
    }
    if let Ok(value) = std::env::var("FUKIDASHI_API_MODEL") {
        settings.model = value;
    }
    settings.target =
        std::env::var("FUKIDASHI_TARGET_LANGUAGE").unwrap_or_else(|_| "Vietnamese".to_owned());

    let cancel = std::sync::atomic::AtomicBool::new(false);
    if let Err(error) =
        desktop_auto::run(&job, &settings, |message| eprintln!("{message}"), &cancel)
    {
        eprintln!("automatic preparation failed: {error:#}");
        return editor_startup::EXIT_ERROR;
    }
    if prepare_only {
        println!("{}", job.display());
        return editor_startup::EXIT_OK;
    }

    let executable = match std::env::current_exe() {
        Ok(executable) => executable,
        Err(error) => {
            eprintln!("cannot resolve desktop executable: {error}");
            return editor_startup::EXIT_ERROR;
        }
    };
    match std::process::Command::new(executable)
        .arg(&job)
        .env_remove("FUKIDASHI_API_KEY")
        .spawn()
    {
        Ok(_) => editor_startup::EXIT_OK,
        Err(error) => {
            eprintln!(
                "prepared {}, but could not open the editor: {error}",
                job.display()
            );
            editor_startup::EXIT_ERROR
        }
    }
}

fn read_review_strict(
    job_dir: &std::path::Path,
) -> anyhow::Result<Option<fukidashi_mcp::editor::ReviewState>> {
    let path = fukidashi_mcp::editor::resolved_review_file(job_dir);
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(&path)
        .map_err(|error| anyhow::anyhow!("read {}: {error}", path.display()))?;
    let review = serde_json::from_slice(&bytes)
        .map_err(|error| anyhow::anyhow!("parse {}: {error}", path.display()))?;
    Ok(Some(review))
}

fn ensure_desktop_review(
    job_dir: &std::path::Path,
) -> anyhow::Result<(
    fukidashi_mcp::editor::ReviewState,
    fukidashi_mcp::editor::NativeEditorLease,
)> {
    use fukidashi_mcp::editor::ReviewState;

    let Some(existing) = read_review_strict(job_dir)? else {
        let initial = ReviewState {
            review_session_id: uuid::Uuid::new_v4().simple().to_string(),
            revision: 0,
            status: "awaiting_review".to_owned(),
            action: None,
            feedback: Vec::new(),
            approved_pages: Vec::new(),
            consumed: false,
            audit: vec![
                serde_json::json!({"event": "desktop_review_cycle_started", "revision": 0}),
            ],
        };
        let lease = fukidashi_mcp::editor::acquire_native_editor_lease(
            job_dir,
            &initial.review_session_id,
            initial.revision,
        )?;
        let review_path = fukidashi_mcp::editor::resolved_review_file(job_dir);
        anyhow::ensure!(
            !review_path.exists(),
            "review appeared while acquiring the initial desktop lease; reopen the project"
        );
        fukidashi_mcp::editor::write_review(job_dir, &initial)?;
        let persisted = read_review_strict(job_dir)?
            .ok_or_else(|| anyhow::anyhow!("review file disappeared after initialization"))?;
        anyhow::ensure!(
            persisted.review_session_id == initial.review_session_id
                && persisted.revision == initial.revision,
            "review changed during initialization; reopen the project"
        );
        return Ok((persisted, lease));
    };

    if existing.action.as_deref() == Some("request_fixes") || existing.status == "fixes_requested" {
        anyhow::bail!(
            "this review has a pending request_fixes action; resolve the MCP review before opening it in the desktop editor"
        );
    }

    let previous_lease = fukidashi_mcp::editor::acquire_native_editor_lease(
        job_dir,
        &existing.review_session_id,
        existing.revision,
    )
    .map_err(|error| anyhow::anyhow!("cannot open review while another editor owns it: {error}"))?;
    let latest = read_review_strict(job_dir)?
        .ok_or_else(|| anyhow::anyhow!("review file disappeared while acquiring its lease"))?;
    anyhow::ensure!(
        serde_json::to_value(&latest)? == serde_json::to_value(&existing)?,
        "review changed while opening the desktop editor; reopen the project"
    );

    let completed = existing.action.is_some()
        || existing.consumed
        || matches!(existing.status.as_str(), "approved" | "consumed");
    if !completed {
        return Ok((latest, previous_lease));
    }

    let revision = existing.revision.saturating_add(1);
    let review_session_id = uuid::Uuid::new_v4().simple().to_string();
    let mut audit = existing.audit.clone();
    audit.push(serde_json::json!({
        "event": "desktop_review_cycle_started",
        "previous_review_session_id": existing.review_session_id,
        "previous_revision": existing.revision,
        "previous_action": existing.action,
        "previous_feedback": existing.feedback,
        "previous_approved_pages": existing.approved_pages,
        "revision": revision,
    }));
    let next = ReviewState {
        review_session_id,
        revision,
        status: "awaiting_review".to_owned(),
        action: None,
        feedback: Vec::new(),
        approved_pages: Vec::new(),
        consumed: false,
        audit,
    };
    fukidashi_mcp::editor::write_review(job_dir, &next)?;
    drop(previous_lease);
    let lease = fukidashi_mcp::editor::acquire_native_editor_lease(
        job_dir,
        &next.review_session_id,
        next.revision,
    )?;
    let persisted = read_review_strict(job_dir)?
        .ok_or_else(|| anyhow::anyhow!("review file disappeared after starting a new cycle"))?;
    anyhow::ensure!(
        persisted.review_session_id == next.review_session_id
            && persisted.revision == next.revision,
        "review changed while starting a new desktop cycle; reopen the project"
    );
    Ok((persisted, lease))
}

#[cfg(test)]
mod tests {
    use super::DesktopCli;
    use clap::Parser;

    #[test]
    fn desktop_path_is_optional_and_flags_are_rejected() {
        assert!(DesktopCli::try_parse_from(["fukidashi-desktop"]).is_ok());
        assert!(DesktopCli::try_parse_from(["fukidashi-desktop", "/tmp/project"]).is_ok());
        assert!(
            DesktopCli::try_parse_from(["fukidashi-desktop", "--review-session-id", "id"]).is_err()
        );
        assert!(DesktopCli::try_parse_from(["fukidashi-desktop", "--prepare-only"]).is_err());
        assert!(
            DesktopCli::try_parse_from([
                "fukidashi-desktop",
                "--auto",
                "--prepare-only",
                "/tmp/images"
            ])
            .is_ok()
        );
    }

    #[test]
    fn fresh_job_persists_review_before_editor_startup() {
        let dir = tempfile::tempdir().unwrap();
        let (review, lease) = super::ensure_desktop_review(dir.path()).unwrap();
        let persisted = super::read_review_strict(dir.path()).unwrap().unwrap();
        drop(lease);
        assert_eq!(persisted.review_session_id, review.review_session_id);
        assert_eq!(persisted.revision, 0);
        assert_eq!(persisted.status, "awaiting_review");
        assert!(persisted.action.is_none());
    }

    #[test]
    fn completed_review_starts_new_cycle_and_preserves_audit() {
        use fukidashi_mcp::editor::ReviewState;
        let dir = tempfile::tempdir().unwrap();
        let previous = ReviewState {
            review_session_id: "mcp-session".to_owned(),
            revision: 6,
            status: "consumed".to_owned(),
            action: Some("approve_export".to_owned()),
            feedback: vec![serde_json::json!({"note": "mcp feedback"})],
            approved_pages: vec![0],
            consumed: true,
            audit: vec![serde_json::json!({"event": "mcp_approval"})],
        };
        fukidashi_mcp::editor::write_review(dir.path(), &previous).unwrap();
        let (next, lease) = super::ensure_desktop_review(dir.path()).unwrap();
        let persisted = super::read_review_strict(dir.path()).unwrap().unwrap();
        drop(lease);
        assert_ne!(persisted.review_session_id, previous.review_session_id);
        assert_eq!(persisted.revision, 7);
        assert_eq!(persisted.status, "awaiting_review");
        assert!(persisted.action.is_none());
        assert!(!persisted.consumed);
        assert_eq!(persisted.audit[0]["event"], "mcp_approval");
        assert_eq!(persisted.audit[1]["previous_action"], "approve_export");
        assert_eq!(persisted.review_session_id, next.review_session_id);
    }

    #[test]
    fn pending_request_fixes_is_not_replaced() {
        use fukidashi_mcp::editor::ReviewState;
        let dir = tempfile::tempdir().unwrap();
        let pending = ReviewState {
            review_session_id: "pending-session".to_owned(),
            revision: 2,
            status: "fixes_requested".to_owned(),
            action: Some("request_fixes".to_owned()),
            feedback: vec![serde_json::json!({"note": "preserve request"})],
            approved_pages: Vec::new(),
            consumed: false,
            audit: vec![serde_json::json!({"event": "mcp_request_fixes"})],
        };
        fukidashi_mcp::editor::write_review(dir.path(), &pending).unwrap();
        let before =
            serde_json::to_value(super::read_review_strict(dir.path()).unwrap().unwrap()).unwrap();
        assert!(super::ensure_desktop_review(dir.path()).is_err());
        let after =
            serde_json::to_value(super::read_review_strict(dir.path()).unwrap().unwrap()).unwrap();
        assert_eq!(after, before);
    }

    #[test]
    fn corrupt_review_is_rejected_without_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = fukidashi_mcp::editor::resolved_review_file(dir.path());
        std::fs::write(&path, b"not-json").unwrap();
        assert!(super::ensure_desktop_review(dir.path()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"not-json");
    }
}
