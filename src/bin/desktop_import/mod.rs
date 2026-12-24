//! Import a plain image folder into a manual native-editor project.
//!
//! This deliberately performs no OCR, translation, or MCP calls. The managed
//! source copies and verified pass-through clean stages let the existing
//! native editor render and export the project without changing the originals.

use anyhow::{Context, Result, anyhow, bail};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp"];

/// Import supported images directly inside `source` into a unique configured
/// jobs directory and return the new project directory.
pub fn import_folder(source: &Path) -> Result<PathBuf> {
    let config = fukidashi_mcp::config::Config::resolve(&fukidashi_mcp::config::ConfigArgs {
        models_dir: None,
        ort_dylib: None,
    })?;
    import_folder_into(source, &config.jobs_dir())
}

pub(crate) fn import_folder_into(source: &Path, jobs_root: &Path) -> Result<PathBuf> {
    let source = fs::canonicalize(source)
        .with_context(|| format!("resolve image folder {}", source.display()))?;
    if !source.is_dir() {
        bail!("image folder is not a directory: {}", source.display());
    }

    let mut images = Vec::new();
    for entry in
        fs::read_dir(&source).with_context(|| format!("read image folder {}", source.display()))?
    {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if !file_type.is_file() {
            continue;
        }
        let path = entry.path();
        let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
            continue;
        };
        let extension = extension.to_ascii_lowercase();
        if !IMAGE_EXTENSIONS.contains(&extension.as_str()) {
            continue;
        }
        let original_name = path
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or_else(|| anyhow!("image filename is not valid UTF-8: {}", path.display()))?
            .to_owned();
        images.push((path, original_name));
    }
    images.sort_by(|left, right| {
        fukidashi_mcp::ingress::natural_cmp(&left.1, &right.1).then_with(|| left.1.cmp(&right.1))
    });
    if images.is_empty() {
        bail!("image folder contains no supported PNG, JPEG, or WebP pages");
    }

    fs::create_dir_all(jobs_root)
        .with_context(|| format!("create jobs directory {}", jobs_root.display()))?;
    let jobs_root = fs::canonicalize(jobs_root)
        .with_context(|| format!("resolve jobs directory {}", jobs_root.display()))?;
    let source_name = source
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("imported-folder");
    let ingress_pages = images
        .iter()
        .map(
            |(path, original_name)| fukidashi_mcp::workflow::IngressPageFile {
                original_name: original_name.clone(),
                path: path.clone(),
            },
        )
        .collect();

    let workflow = fukidashi_mcp::workflow::Workflow::new(jobs_root.clone())?;
    let lore = workflow
        .read_import_lore(&source)
        .context("read import lore")?;
    let registration = workflow.import_ingress_files(
        source_name,
        &source,
        ingress_pages,
        json!({"kind": "desktop_folder_import"}),
    )?;
    let job_dir = registration.job_dir;
    let result = (|| -> Result<()> {
        let mut pages = Vec::with_capacity(registration.expected_pages.len());
        for (index, source_image) in registration.expected_pages.iter().enumerate() {
            // The unchanged clean artifact is explicit and validated by the
            // normal render path. It does not run OCR or alter source pixels.
            let (cleaned_image, _, _) = workflow
                .write_passthrough_clean_artifact(source_image)
                .with_context(|| format!("create pass-through page {}", index + 1))?;
            let source_image = fs::canonicalize(source_image)?;
            let cleaned_image = fs::canonicalize(cleaned_image)?;
            pages.push(json!({
                "id": format!("page-{:04}", index + 1),
                "image_path": source_image,
                "cleaned_image_path": cleaned_image,
                "rendered_image_path": cleaned_image,
                "bubbles": [],
                "issues": [],
                "correction_strokes": [],
                "removed_bubbles": [],
                "render_dirty": false,
                "rendered_state_revision": 0
            }));
        }
        let project = json!({
            "schema_version": 1,
            "state_revision": 0,
            "title": source_name,
            "language": null,
            "glossary": null,
            "pages": pages
        });
        fukidashi_mcp::editor::atomic_json_save(&job_dir.join("project.json"), &project)
            .context("write imported project manifest")?;
        if let Some(lore) = &lore {
            workflow
                .write_lore(&job_dir, lore)
                .context("save imported lore")?;
        }
        Ok(())
    })();

    if let Err(error) = result {
        // Only remove the unique job just published by this import operation.
        if job_dir.parent() == Some(jobs_root.as_path()) {
            let _ = fs::remove_dir_all(&job_dir);
        }
        return Err(error);
    }
    Ok(job_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgb, RgbImage};
    use serde_json::Value;

    #[test]
    fn imports_series_lore_and_prefers_chapter_lore() {
        let temp = tempfile::tempdir().unwrap();
        let series = temp.path().join("series");
        let chapter = series.join("chapter");
        let jobs = temp.path().join("jobs");
        fs::create_dir_all(&chapter).unwrap();
        RgbImage::from_pixel(24, 32, Rgb([255, 255, 255]))
            .save(chapter.join("page.png"))
            .unwrap();
        fs::write(series.join(".fuki-series"), "").unwrap();
        fs::write(
            series.join("lore.json"),
            r#"{"characters":["Yuki"],"page_context":{"1":{"summary":"Another chapter."}}}"#,
        )
        .unwrap();

        let first = import_folder_into(&chapter, &jobs).unwrap();
        let workflow = fukidashi_mcp::workflow::Workflow::new(jobs.clone()).unwrap();
        assert_eq!(
            workflow.read_lore(&first).unwrap()["characters"][0]["id"],
            "yuki"
        );
        assert!(
            workflow
                .read_lore(&first)
                .unwrap()
                .get("page_context")
                .is_none()
        );

        fs::write(
            chapter.join("lore.json"),
            r#"{"characters":["Mika"],"page_context":{"1":{"summary":"At the station."}}}"#,
        )
        .unwrap();
        let second = import_folder_into(&chapter, &jobs).unwrap();
        assert_eq!(
            workflow.read_lore(&second).unwrap()["characters"][0]["id"],
            "mika"
        );
        assert_eq!(
            workflow.read_lore(&second).unwrap()["page_context"]["1"]["summary"],
            "At the station."
        );
        assert_eq!(
            workflow.read_lore(&first).unwrap()["characters"][0]["id"],
            "yuki"
        );
    }

    #[test]
    fn imports_copies_in_natural_order_then_renders_and_exports() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("comic");
        let jobs = temp.path().join("jobs");
        fs::create_dir(&source).unwrap();
        for (name, color) in [
            ("page10.png", [10, 0, 0]),
            ("page2.png", [2, 0, 0]),
            ("page1.png", [1, 0, 0]),
        ] {
            RgbImage::from_pixel(24, 32, Rgb(color))
                .save_with_format(source.join(name), ImageFormat::Png)
                .unwrap();
        }
        fs::write(source.join("notes.txt"), b"ignored").unwrap();
        let original_bytes = fs::read(source.join("page1.png")).unwrap();

        let project_dir = import_folder_into(&source, &jobs).unwrap();
        assert!(
            project_dir
                .canonicalize()
                .unwrap()
                .starts_with(jobs.canonicalize().unwrap())
        );
        let project_path = project_dir.join("project.json");
        let project: Value = serde_json::from_slice(&fs::read(&project_path).unwrap()).unwrap();
        let pages = project["pages"].as_array().unwrap();
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0]["id"], "page-0001");
        assert_eq!(pages[1]["id"], "page-0002");
        assert_eq!(pages[2]["id"], "page-0003");
        assert!(
            pages
                .iter()
                .all(|page| page["bubbles"].as_array().unwrap().is_empty())
        );
        assert_eq!(fs::read(source.join("page1.png")).unwrap(), original_bytes);
        assert!(PathBuf::from(pages[0]["image_path"].as_str().unwrap()).is_file());
        assert_eq!(fs::read(source.join("page1.png")).unwrap(), original_bytes);

        let first_image = PathBuf::from(pages[0]["image_path"].as_str().unwrap());
        let rendered =
            fukidashi_mcp::editor::render_editor_page(&project_dir, &first_image, &project, 0)
                .unwrap();
        let rendered_path = PathBuf::from(rendered["rendered_image_path"].as_str().unwrap());
        assert!(rendered_path.is_file());
        assert!(fukidashi_mcp::export::export_project(&project_dir, "zip").is_ok());
    }

    #[test]
    fn rejects_empty_or_unsupported_folders_without_creating_jobs() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("empty");
        let jobs = temp.path().join("jobs");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("readme.txt"), b"not an image").unwrap();
        assert!(import_folder_into(&source, &jobs).is_err());
        assert!(!jobs.exists());
    }
}
