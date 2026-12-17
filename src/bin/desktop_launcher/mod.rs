//! Setup window for importing a raw image folder and optionally preparing it.

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

use crate::{desktop_api::Settings, desktop_auto};
use eframe::egui;

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct SavedPreferences {
    endpoint: String,
    model: String,
    target: String,
}

pub fn load_settings() -> Settings {
    let mut settings = Settings::default();
    let environment_endpoint = std::env::var("FUKIDASHI_API_ENDPOINT").ok();
    let environment_model = std::env::var("FUKIDASHI_API_MODEL").ok();
    let environment_target = std::env::var("FUKIDASHI_TARGET_LANGUAGE").ok();
    if let Some(value) = &environment_endpoint {
        settings.endpoint = value.clone();
    }
    if let Some(value) = &environment_model {
        settings.model = value.clone();
    }
    if let Some(value) = &environment_target {
        settings.target = value.clone();
    }

    if let Some(path) = preferences_path()
        && let Ok(bytes) = std::fs::read(path)
        && let Ok(saved) = serde_json::from_slice::<SavedPreferences>(&bytes)
    {
        if environment_endpoint.is_none() && !saved.endpoint.is_empty() {
            if settings.endpoint != saved.endpoint {
                // Environment credentials are scoped to the default endpoint.
                settings.key.clear();
            }
            settings.endpoint = saved.endpoint;
        }
        if environment_model.is_none() && !saved.model.is_empty() {
            settings.model = saved.model;
        }
        if environment_target.is_none() && !saved.target.is_empty() {
            settings.target = saved.target;
        }
    }
    settings
}

fn preferences_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("fukidashi").join("desktop.json"))
}

fn validate_api_settings(settings: &Settings) -> anyhow::Result<()> {
    let endpoint = settings.endpoint.trim();
    let (scheme, remainder) = endpoint
        .split_once("://")
        .ok_or_else(|| anyhow::anyhow!("Endpoint must start with http:// or https://"))?;
    anyhow::ensure!(
        scheme == "http" || scheme == "https",
        "Endpoint must use http or https"
    );
    anyhow::ensure!(
        !endpoint.contains('?') && !endpoint.contains('#'),
        "Endpoint cannot contain a query string or fragment"
    );
    let authority = remainder.split('/').next().unwrap_or_default();
    anyhow::ensure!(
        !authority.is_empty() && !authority.contains('@'),
        "Endpoint must not include URL userinfo or embedded credentials"
    );
    anyhow::ensure!(
        !authority.chars().any(char::is_whitespace),
        "Endpoint host cannot contain whitespace"
    );
    anyhow::ensure!(!settings.model.trim().is_empty(), "Model name is required");
    anyhow::ensure!(
        settings.model.len() <= 256 && !settings.model.chars().any(char::is_control),
        "Model name is invalid"
    );
    Ok(())
}

fn save_preferences(settings: &Settings) -> anyhow::Result<()> {
    let Some(path) = preferences_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let saved = SavedPreferences {
        endpoint: settings.endpoint.clone(),
        model: settings.model.clone(),
        target: settings.target.clone(),
    };
    std::fs::write(path, serde_json::to_vec_pretty(&saved)?)?;
    Ok(())
}

pub fn launch(folder: PathBuf, settings: Settings) -> anyhow::Result<()> {
    let (tx, rx) = mpsc::channel();
    let endpoint_at_key_entry = settings.endpoint.clone();
    let app = LauncherApp {
        folder,
        settings,
        endpoint_at_key_entry,
        key_reentry_required: false,
        job: None,
        status: "Choose Manual or OCR + translate to prepare this folder.".to_owned(),
        progress: String::new(),
        running: false,
        cancel: None,
        tx,
        rx,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([600.0, 500.0])
            .with_min_inner_size([560.0, 440.0])
            .with_title("Fukidashi | Prepare a chapter"),
        ..Default::default()
    };
    eframe::run_native(
        "Fukidashi | Prepare a chapter",
        options,
        Box::new(|_| Ok(Box::new(app))),
    )
    .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    Ok(())
}

struct LauncherApp {
    folder: PathBuf,
    settings: Settings,
    endpoint_at_key_entry: String,
    key_reentry_required: bool,
    job: Option<PathBuf>,
    status: String,
    progress: String,
    running: bool,
    cancel: Option<Arc<AtomicBool>>,
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
}

enum WorkerEvent {
    Progress(String),
    Finished {
        job: Option<PathBuf>,
        result: Result<(), String>,
    },
}

impl LauncherApp {
    fn start(&mut self, auto: bool) {
        if self.running {
            return;
        }
        if auto {
            if let Err(error) = validate_api_settings(&self.settings) {
                self.status = error.to_string();
                return;
            }
            if let Err(error) = save_preferences(&self.settings) {
                self.status = format!("Could not save preferences: {error}");
                return;
            }
        }

        let folder = self.folder.clone();
        let mut job = self.job.clone();
        let settings = auto.then(|| self.settings.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(Arc::clone(&cancel));
        let tx = self.tx.clone();
        self.running = true;
        self.status = if auto {
            "Importing folder and starting OCR + translate...".to_owned()
        } else {
            "Importing folder...".to_owned()
        };
        self.progress.clear();

        std::thread::spawn(move || {
            let result = (|| -> anyhow::Result<()> {
                if job.is_none() {
                    job = Some(crate::desktop_import::import_folder(&folder)?);
                }
                let job_path = job
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("desktop import did not return a job path"))?;
                if cancel.load(Ordering::Acquire) {
                    anyhow::bail!("Operation cancelled");
                }
                if auto {
                    let progress_tx = tx.clone();
                    desktop_auto::run(
                        job_path,
                        settings
                            .as_ref()
                            .ok_or_else(|| anyhow::anyhow!("API settings are unavailable"))?,
                        move |message| {
                            let _ = progress_tx.send(WorkerEvent::Progress(message));
                        },
                        &cancel,
                    )?;
                }
                Ok(())
            })();
            let result = result.map_err(|error| format!("{error:#}"));
            let _ = tx.send(WorkerEvent::Finished { job, result });
        });
    }

    fn poll_worker(&mut self) {
        loop {
            match self.rx.try_recv() {
                Ok(WorkerEvent::Progress(message)) => self.progress = message,
                Ok(WorkerEvent::Finished {
                    job: Some(job),
                    result: Ok(()),
                }) => {
                    self.running = false;
                    self.cancel = None;
                    self.job = Some(job.clone());
                    match open_job_in_child(&job) {
                        Ok(()) => {
                            self.status =
                                format!("Prepared {} and opened the editor.", job.display())
                        }
                        Err(error) => {
                            self.status = format!(
                                "Prepared {}, but could not open the editor: {error}",
                                job.display()
                            )
                        }
                    }
                }
                Ok(WorkerEvent::Finished {
                    job,
                    result: Err(error),
                }) => {
                    self.running = false;
                    self.cancel = None;
                    self.job = job;
                    self.status = if let Some(job) = &self.job {
                        format!(
                            "{error}\nImported job kept at {}. Retry OCR + translate to resume it.",
                            job.display()
                        )
                    } else {
                        error
                    };
                }
                Ok(WorkerEvent::Finished {
                    job: None,
                    result: Ok(()),
                }) => {
                    self.running = false;
                    self.cancel = None;
                    self.status = "Operation completed without a job path.".to_owned();
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.running = false;
                    self.cancel = None;
                    self.status = "The background worker stopped unexpectedly.".to_owned();
                    break;
                }
            }
        }
    }
}

impl eframe::App for LauncherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        if self.running {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(8.0);
            ui.heading("Prepare a chapter");
            ui.label("Choose how Fukidashi should prepare this image folder.");
            ui.add_space(14.0);

            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new("IMAGE FOLDER").strong());
                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(self.folder.display().to_string()).truncate());
                    if ui
                        .add_enabled(!self.running, egui::Button::new("Browse..."))
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new().pick_folder()
                    {
                        self.folder = path;
                        self.job = None;
                    }
                });
            });
            ui.add_space(12.0);

            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new("OCR + TRANSLATION API").strong());
                ui.add_space(6.0);
                ui.label("Endpoint");
                let endpoint = ui.add_enabled(
                    !self.running,
                    egui::TextEdit::singleline(&mut self.settings.endpoint)
                        .hint_text("https://api.example/v1"),
                );
                if endpoint.changed() {
                    self.key_reentry_required |= !self.settings.key.is_empty();
                    self.settings.key.clear();
                    self.endpoint_at_key_entry = self.settings.endpoint.clone();
                }
                ui.add_space(4.0);
                ui.label("API key");
                let key = ui.add_enabled(
                    !self.running,
                    egui::TextEdit::singleline(&mut self.settings.key)
                        .password(true)
                        .hint_text("Sent only to endpoint; not saved"),
                );
                if key.changed() {
                    self.endpoint_at_key_entry = self.settings.endpoint.clone();
                    self.key_reentry_required = false;
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Model");
                    ui.add_enabled(
                        !self.running,
                        egui::TextEdit::singleline(&mut self.settings.model)
                            .hint_text("Model name"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Target language");
                    ui.add_enabled(
                        !self.running,
                        egui::TextEdit::singleline(&mut self.settings.target)
                            .hint_text("Vietnamese"),
                    );
                });
            });
            ui.add_space(16.0);

            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.running,
                        egui::Button::new("Manual").min_size(egui::vec2(150.0, 42.0)),
                    )
                    .clicked()
                {
                    self.start(false);
                }
                if ui
                    .add_enabled(
                        !self.running,
                        egui::Button::new(egui::RichText::new("OCR + translate").strong())
                            .min_size(egui::vec2(190.0, 42.0)),
                    )
                    .clicked()
                {
                    if self.endpoint_at_key_entry != self.settings.endpoint {
                        self.settings.key.clear();
                        self.status =
                            "Endpoint changed. Re-enter the API key before continuing.".to_owned();
                    } else if self.key_reentry_required {
                        self.status =
                            "Re-enter the API key for this endpoint before continuing.".to_owned();
                    } else {
                        self.start(true);
                    }
                }
                if self.running
                    && ui.button("Cancel").clicked()
                    && let Some(cancel) = &self.cancel
                {
                    cancel.store(true, Ordering::Release);
                    self.status = "Cancelling after the current step...".to_owned();
                }
            });
            ui.add_space(10.0);
            ui.label(&self.status);
            if !self.progress.is_empty() {
                ui.add_space(4.0);
                ui.label(egui::RichText::new(&self.progress).weak());
            }
        });
    }
}

fn open_job_in_child(job: &Path) -> anyhow::Result<()> {
    let executable = std::env::current_exe()?;
    Command::new(executable)
        .arg(job)
        .env_remove("FUKIDASHI_API_KEY")
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{SavedPreferences, validate_api_settings};
    use crate::desktop_api::Settings;

    #[test]
    fn endpoint_rejects_embedded_credentials_and_query_values() {
        let settings = Settings {
            endpoint: "https://user:secret@example.test/v1".to_owned(),
            ..Settings::default()
        };
        assert!(validate_api_settings(&settings).is_err());
        let settings = Settings {
            endpoint: "https://example.test/v1?key=secret".to_owned(),
            ..Settings::default()
        };
        assert!(validate_api_settings(&settings).is_err());
    }

    #[test]
    fn saved_preferences_exclude_the_api_key() {
        let saved = SavedPreferences {
            endpoint: "https://example.test/v1".to_owned(),
            model: "model-a".to_owned(),
            target: "Vietnamese".to_owned(),
        };
        let value = serde_json::to_value(saved).unwrap();
        assert!(value.get("key").is_none());
    }
}
