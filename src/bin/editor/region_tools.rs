//! Asynchronous OCR helpers for operator-drawn regions.
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use egui::Ui;
use fukidashi_mcp::domain::Rect;

#[derive(Debug)]
struct OcrResult {
    page: usize,
    issue: usize,
    result: anyhow::Result<String>,
}

#[derive(Debug, Clone)]
pub enum RegionAction {
    SaveOcr {
        page: usize,
        issue: usize,
        text: String,
    },
    Inpaint {
        page: usize,
        issue: usize,
        bbox: Rect,
    },
}

#[derive(Default)]
pub struct RegionTools {
    receiver: Option<Receiver<OcrResult>>,
    active: Option<(usize, usize)>,
    message: Option<String>,
}

impl RegionTools {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        page: usize,
        issue: usize,
        bbox: &Rect,
        source_image: &Path,
    ) -> Option<RegionAction> {
        if let Some(receiver) = self.receiver.as_ref() {
            match receiver.try_recv() {
                Ok(result) => {
                    self.receiver = None;
                    self.active = None;
                    match result.result {
                        Ok(text) => {
                            self.message = Some(if text.is_empty() {
                                "OCR found no text in this rectangle".into()
                            } else {
                                "OCR complete".into()
                            });
                            if !text.is_empty() {
                                return Some(RegionAction::SaveOcr {
                                    page: result.page,
                                    issue: result.issue,
                                    text,
                                });
                            }
                        }
                        Err(error) => self.message = Some(format!("OCR failed: {error:#}")),
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.receiver = None;
                    self.active = None;
                    self.message = Some("OCR worker stopped unexpectedly".into());
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let running = self.active.is_some();
        let mut inpaint = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!running, egui::Button::new("Run OCR"))
                .clicked()
            {
                self.start_ocr(
                    ui.ctx().clone(),
                    page,
                    issue,
                    *bbox,
                    source_image.to_path_buf(),
                );
            }
            if ui
                .add_enabled(!running, egui::Button::new("Clean / Inpaint"))
                .clicked()
            {
                inpaint = true;
            }
        });
        if running {
            ui.spinner();
            ui.label("Reading selected rectangle…");
        } else if let Some(message) = &self.message {
            ui.weak(message);
        }
        inpaint.then_some(RegionAction::Inpaint {
            page,
            issue,
            bbox: *bbox,
        })
    }

    fn start_ocr(
        &mut self,
        repaint: egui::Context,
        page: usize,
        issue: usize,
        bbox: Rect,
        source: PathBuf,
    ) {
        if self.active.is_some() || bbox.validate().is_err() {
            return;
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        self.receiver = Some(receiver);
        self.active = Some((page, issue));
        self.message = None;
        if let Err(error) = std::thread::Builder::new()
            .name("fukidashi-region-ocr".into())
            .spawn(move || {
                let result = recognize(&source, bbox);
                let _ = sender.send(OcrResult {
                    page,
                    issue,
                    result,
                });
                repaint.request_repaint();
            })
        {
            self.receiver = None;
            self.active = None;
            self.message = Some(format!("Could not start OCR: {error}"));
        }
    }
}

fn recognize(path: &Path, bbox: Rect) -> anyhow::Result<String> {
    use fukidashi_mcp::config::{Config, ConfigArgs};
    use fukidashi_mcp::vision::ocr::OcrEngine;
    let config = Config::resolve(&ConfigArgs {
        models_dir: None,
        ort_dylib: None,
    })?;
    let image = fukidashi_mcp::domain::open_image_guessed(path)?.to_rgb8();
    let clipped = bbox
        .clip(image.width() as f32, image.height() as f32)
        .ok_or_else(|| anyhow::anyhow!("selected rectangle is outside the page"))?;
    let x1 = clipped.x1.floor() as u32;
    let y1 = clipped.y1.floor() as u32;
    let x2 = clipped.x2.ceil().min(image.width() as f32) as u32;
    let y2 = clipped.y2.ceil().min(image.height() as f32) as u32;
    if x2 <= x1 || y2 <= y1 || (x2 - x1) as u64 * (y2 - y1) as u64 > 16_000_000 {
        anyhow::bail!("selected rectangle is empty or exceeds the 16 megapixel limit");
    }
    let crop = image::imageops::crop_imm(&image, x1, y1, x2 - x1, y2 - y1).to_image();
    let mut engine = OcrEngine::default();
    let lines = engine.recognize_selection(&config, &crop, path)?;
    Ok(lines
        .into_iter()
        .map(|line| line.text.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_retains_the_page_and_issue_indices() {
        let result = OcrResult {
            page: 4,
            issue: 2,
            result: Ok("hello".to_owned()),
        };
        assert_eq!(
            (result.page, result.issue, result.result.unwrap()),
            (4, 2, "hello".to_owned())
        );
    }

    #[test]
    fn invalid_region_does_not_start_a_worker() {
        let mut tools = RegionTools::default();
        let bbox = Rect {
            x1: 4.0,
            y1: 4.0,
            x2: 3.0,
            y2: 9.0,
        };
        tools.start_ocr(
            egui::Context::default(),
            1,
            0,
            bbox,
            PathBuf::from("missing.png"),
        );
        assert!(tools.receiver.is_none());
        assert!(tools.active.is_none());
    }
}
