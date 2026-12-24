//! Native `egui` QA editor for Fukidashi.
//!
//! This is a **separate binary** from the headless MCP server. It reads the same
//! `project.json` the loopback editor produces and writes the same `review.json`
//! that `fukidashi_wait_for_review` consumes, so the two editors are
//! interchangeable from the MCP workflow's point of view.
//!
//! Build: `cargo build --features editor --bin fukidashi-editor`

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::{collections::HashSet, fs};

#[path = "../editor/mod.rs"]
pub(crate) mod editor;

/// Exit codes mirroring the plan's contract.
pub const EXIT_OK: i32 = 0; // approved / wrote approve_export
pub const EXIT_ERROR: i32 = 1; // fatal error
pub const EXIT_CLOSED: i32 = 2; // user closed without approving

fn register_platform_cjk_fallbacks(fonts: &mut egui::FontDefinitions) {
    #[cfg(target_os = "linux")]
    let directories = {
        let mut dirs = fukidashi_mcp::workflow::font_search_dirs();
        dirs.push(PathBuf::from("/usr/share/fonts/opentype/noto"));
        dirs
    };
    #[cfg(not(target_os = "linux"))]
    let directories = fukidashi_mcp::workflow::font_search_dirs();
    let fallback_sets: [(&str, &[&str]); 3] = [
        (
            "PlatformCjkHan",
            &[
                "msyh.ttc",
                "simsun.ttc",
                "mingliu.ttc",
                "msjh.ttc",
                "NotoSansCJK-Regular.ttc",
                "NotoSansCJKsc-Regular.otf",
                "NotoSansCJKtc-Regular.otf",
                "SourceHanSansSC-Regular.otf",
                "SourceHanSansTC-Regular.otf",
            ],
        ),
        (
            "PlatformCjkKorean",
            &[
                "malgun.ttf",
                "NotoSansCJKkr-Regular.otf",
                "SourceHanSansKR-Regular.otf",
            ],
        ),
        (
            "PlatformCjkJapanese",
            &[
                "msgothic.ttc",
                "meiryo.ttc",
                "NotoSansCJKjp-Regular.otf",
                "SourceHanSansJP-Regular.otf",
            ],
        ),
    ];
    let mut loaded_paths = HashSet::new();

    for (font_id, names) in fallback_sets {
        let Some(path) = names
            .iter()
            .flat_map(|name| {
                directories
                    .iter()
                    .map(move |directory| directory.join(name))
            })
            .find(|path| {
                let identity = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
                path.is_file() && !loaded_paths.contains(&identity)
            })
        else {
            continue;
        };
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let identity = fs::canonicalize(&path).unwrap_or(path);
        loaded_paths.insert(identity);

        let mut data = egui::FontData::from_owned(bytes);
        data.index = 0;
        fonts.font_data.insert(font_id.to_owned(), Arc::new(data));
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push(font_id.to_owned());
    }
}

/// Shared exit decision, read after `eframe::run_native` returns.
#[derive(Default, Clone)]
pub(crate) struct ExitState {
    /// Set when the user approves or requests fixes via the inspector buttons.
    action: Option<editor::ExitAction>,
    error: Option<String>,
}

pub(crate) fn show_dialog(title: &str, description: &str, level: rfd::MessageLevel) {
    let _ = rfd::MessageDialog::new()
        .set_title(title)
        .set_description(description)
        .set_level(level)
        .show();
}

pub(crate) fn run_with_cli(
    requested_job_dir: PathBuf,
    review_session_id: Option<String>,
    review_revision: Option<u64>,
    editor_lease: Option<PathBuf>,
    preacquired_lease: Option<fukidashi_mcp::editor::NativeEditorLease>,
) -> i32 {
    let job_dir = match std::fs::canonicalize(&requested_job_dir) {
        Ok(path) => path,
        Err(error) => {
            eprintln!(
                "cannot resolve job directory {}: {error}",
                requested_job_dir.display()
            );
            if crate::STANDALONE {
                show_dialog(
                    "Cannot open project",
                    &format!("Cannot resolve {}: {error}", requested_job_dir.display()),
                    rfd::MessageLevel::Error,
                );
            }
            return EXIT_ERROR;
        }
    };

    let _lease = if preacquired_lease.is_some() {
        preacquired_lease
    } else {
        match (&editor_lease, &review_session_id) {
            (Some(path), Some(session_id)) => {
                let revision = review_revision.or_else(|| {
                    fukidashi_mcp::editor::read_review(&job_dir).map(|review| review.revision)
                });
                let Some(revision) = revision else {
                    eprintln!("cannot adopt native editor lease without a review revision");
                    return EXIT_ERROR;
                };
                match fukidashi_mcp::editor::adopt_editor_lease(path, session_id, revision) {
                    Ok(lease) => Some(lease),
                    Err(error) => {
                        eprintln!("cannot adopt native editor lease: {error}");
                        return EXIT_ERROR;
                    }
                }
            }
            (None, Some(session_id)) => {
                let revision = review_revision.or_else(|| {
                    fukidashi_mcp::editor::read_review(&job_dir).map(|review| review.revision)
                });
                match revision {
                    Some(revision) => match fukidashi_mcp::editor::acquire_native_editor_lease(
                        &job_dir, session_id, revision,
                    ) {
                        Ok(lease) => Some(lease),
                        Err(error) => {
                            eprintln!("cannot acquire native editor lease: {error}");
                            return EXIT_ERROR;
                        }
                    },
                    None => None,
                }
            }
            (None, None) => None,
            (Some(_), None) => {
                eprintln!("--editor-lease requires --review-session-id");
                return EXIT_ERROR;
            }
        }
    };

    fn load_app_icon() -> Option<egui::IconData> {
        let bytes = include_bytes!("../../../assets/fukidashi.png");
        let image = image::load_from_memory(bytes).ok()?.into_rgba8();
        let (width, height) = image.dimensions();
        Some(egui::IconData {
            rgba: image.into_raw(),
            width,
            height,
        })
    }

    let exit_state = Arc::new(Mutex::new(ExitState::default()));

    let app_title = if crate::STANDALONE {
        "Fukidashi Desktop"
    } else {
        "Fukidashi Editor"
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([720.0, 480.0])
        .with_title(app_title);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let run_result = eframe::run_native(
        app_title,
        options,
        Box::new({
            let job_dir = job_dir.clone();
            let session = review_session_id.clone();
            let exit_state = Arc::clone(&exit_state);
            move |cc| {
                // egui's default fonts lack Vietnamese diacritic coverage, so
                // the inspector's text widgets render `□` for `ở`, `ề`, `ắ`,
                // `ị`. Register the bundled Patrick Hand face (full Vietnamese
                // coverage) as a Proportional fallback — egui tries faces
                // left-to-right, so Latin stays on the default fonts and only
                // missing glyphs fall through to Patrick Hand.
                let mut fonts = egui::FontDefinitions::default();
                fonts.font_data.insert(
                    "PatrickHand".to_owned(),
                    std::sync::Arc::new(egui::FontData::from_static(
                        fukidashi_mcp::fonts::PATRICK_HAND_REGULAR.bytes,
                    )),
                );
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .push("PatrickHand".to_owned());
                // egui has no operating-system font fallback of its own.
                // Add the available CJK faces after Latin/Vietnamese so the
                // translation field can display Chinese, Korean, and Japanese
                // instead of tofu without replacing the default UI face.
                register_platform_cjk_fallbacks(&mut fonts);
                cc.egui_ctx.set_fonts(fonts);

                match editor::EditorApp::new(
                    job_dir.clone(),
                    session.clone(),
                    Arc::clone(&exit_state),
                ) {
                    Ok(app) => Ok(Box::new(app)),
                    Err(error) => {
                        eprintln!("failed to start editor: {error}");
                        exit_state.lock().unwrap().error = Some(error.to_string());
                        Err(error.to_string().into())
                    }
                }
            }
        }),
    );

    match run_result {
        Ok(_) => {
            let (action, had_error) = {
                let state = exit_state.lock().unwrap();
                (state.action, state.error.is_some())
            };
            match action {
                Some(editor::ExitAction::Approve) if crate::STANDALONE => {
                    let format = fukidashi_mcp::editor::approved_export_format(&job_dir)
                        .unwrap_or_else(|| "zip".to_owned());
                    match fukidashi_mcp::export::export_project(&job_dir, &format) {
                        Ok(report) => {
                            let output_path = report["output_paths"]
                                .as_array()
                                .map(|paths| {
                                    paths
                                        .iter()
                                        .filter_map(serde_json::Value::as_str)
                                        .collect::<Vec<_>>()
                                        .join("\n")
                                })
                                .filter(|paths| !paths.is_empty())
                                .or_else(|| report["output_path"].as_str().map(str::to_owned))
                                .unwrap_or_else(|| "the export destination".to_owned());
                            show_dialog(
                                "Export complete",
                                &format!("Project exported to:\n{output_path}"),
                                rfd::MessageLevel::Info,
                            );
                            EXIT_OK
                        }
                        Err(error) => {
                            show_dialog(
                                "Export failed",
                                &error.to_string(),
                                rfd::MessageLevel::Error,
                            );
                            EXIT_ERROR
                        }
                    }
                }
                Some(editor::ExitAction::Approve) | Some(editor::ExitAction::RequestFixes) => {
                    EXIT_OK
                }
                None if had_error => EXIT_ERROR,
                None => EXIT_CLOSED,
            }
        }
        Err(error) => {
            eprintln!("editor exited with error: {error}");
            if crate::STANDALONE {
                show_dialog(
                    "Could not open project",
                    &error.to_string(),
                    rfd::MessageLevel::Error,
                );
            }
            EXIT_ERROR
        }
    }
}
