# Fukidashi Qt desktop

The C++/Qt Quick app runs fukidashi-core as a child process for each operation. Keep the entire portable folder together. On Windows run Fukidashi.exe directly. No local HTTP server or MCP client is needed.

## Build

Use a Qt 6.8 desktop SDK with Widgets, Qml, Quick Controls, Network and WebP support, a matching C++ compiler, CMake and Rust. From the repo root on Windows, in a Qt build shell:

```powershell
cargo build --release --locked --no-default-features --features editor,onnx --bin fukidashi-desktop
cmake -S qt -B build/qt -G Ninja -DCMAKE_BUILD_TYPE=Release "-DFUKIDASHI_CORE=$PWD/target/release/fukidashi-desktop.exe"
cmake --build build/qt
windeployqt --release --qmldir qt build/qt/Fukidashi.exe
```

Place the CPU ONNX Runtime DLLs beside the binary. The WebP plugin and TLS backend should appear under imageformats and tls. The Qt libraries are dynamically linked. For the portable build, ensure the directory is writable. Data and preferences go into data beside the executable. Set FUKIDASHI_MODELS_DIR or choose the installed models root from the Models page. The default on the test machine is E:/Fukidashi/models.

## Usage

Choose an image folder. Translate creates a project and starts automatic translation. Manual Mode imports pages without calling a service. By default OCR sessions stay loaded between pages of the same run. Disable Keep OCR loaded to reduce memory use. CPU threads defaults to the available logical CPUs, capped at 64.

## Opening and resuming projects

Select QA Editor to search local drives. Projects from the last scan appear while two to four background workers check directory modification times. Only new or changed directories need a new listing. The app prioritizes recent projects and its jobs folder. Links pointing at the same project.json share a row. Open a result at any time or use Browse .fuki.

Switching tabs keeps the results, filter and running scan. Refresh checks for changes. Pause saves the work queue. After an interruption the next scan resumes from the last completed checkpoint for the same drive selection. Work after that checkpoint may repeat. Drives controls which volumes are included. Network drives, symbolic links, Windows reparse points and inaccessible folders are skipped.

Settings → Search cache → Clear cache removes the local folder index, cached results, recent search entries and checkpoints. Pause an active scan first. The next visit rebuilds the index. Projects, API settings and models are unaffected.

QA Editor opens a .fuki file. Each import creates one in the source folder and another next to project.json in the job folder. Repeated imports use numbered filenames. A read-only source folder uses the job copy only. The .fuki file links to the job, so keep data/jobs and its assets. Older jobs still open via Open project. You can also pass a .fuki path as the first argument.

Choose Resume to continue an interrupted job. The link and last-job setting are stored before automatic translation. Use the same target language. Completed pages are skipped and saved translations only need rendering. An interrupted request or transient retry can still incur an additional charge before the response is recorded.

## Editing

Use + Segment to draw around lettering on the source page. OCR runs locally and the active service receives the recognized text for that selection. The editor applies the result and LaMa cleans the area before rendering. Resize and retry with OCR & translate selection if needed. + Text places a manual caption without cleaning or API calls. Click a box to edit, drag it to move or use its lower-right handle to resize. The preview is approximate. Rust saves after a 550 ms pause. Wait for Page saved before closing.

Editing a region marked to keep the original now cleans its source lettering on save. If an older saved page already has overlapping text, select that bubble and click **Clean original lettering**. This keeps the current translation and runs locally. To reread incorrect source text and request a new translation for just one bubble, choose **OCR & translate selection** instead.

## Services and models

In API & Models add a service, enter an OpenAI-compatible base URL and key, fetch models or enter an ID and press Enter. Click a selected model to activate it. Optional aliases affect the display only. Save applies the chosen key. Connection settings adjust the translation timeout and retry count. Minimal API fields omits temperature and reasoning options. Key slots can be added after saving the service. Health Check sends one short hi request per checked model, which may cost money.

Windows saves keys in credentials.sqlite using current-user DPAPI. A portable.flag beside the executable selects data/profiles/<profile-id>. Keep this directory when updating. Never distribute the data folder. Other platforms keep keys in memory only.

Choose the parent folder that contains ocr, detection and inpainting in Models. Install the appropriate OCR pack, the Segment text detector, both Detection packs and LaMa under Inpainting for full processing. The app checks download size and SHA-256 before installation. A pre-existing different model is left untouched. Other shows uncatalogued local models. Latin languages share a pack.

Use **Repair** to restore missing pack files. If an existing file differs from the published checksum, move it aside first. The installer keeps unrecognized files intact.

For a local recognizer choose **Models → OCR → Add custom OCR model…**. Select English, Latin languages, Chinese / Japanese or Korean. Choose a PP-OCR compatible ONNX CTC recognizer and its matching UTF-8 dictionary (one character per line). Fukidashi checks the output dimensions at two widths before activating the managed copy. Removing the override restores the standard route if its pack is installed. Detector and inpainting graphs use separate interfaces.

## QA review

Press 1, 2 or 3 for Source, Cleaned or Rendered. Hold Space to peek at Source outside a text field. Select a bubble to review its OCR and add a note. Use **+ Note** and drag to annotate another area. **Chapter review** lists flags and notes across pages. Use **+ Segment** for OCR and translation of a missed region. Adjust **Sensitivity** on Translate for new detections. Higher values can produce more false positives.

## Detector update and OCR performance

If you installed the early comic detector, go to **Models → Detection → Comic text and bubble detector v4 → Repair**. The app replaces only the previously published checksum. Other custom files are left alone.

Baberu uses both balloon and line recognition by default. Set `FUKIDASHI_FAST_BUBBLE_OCR=1` before launching to experiment with skipping the second pass on short, highly confident single-region reads without digits. Compare results before using it for a whole chapter.

## Approve & Export

Choose **CBZ** for the numbered page images, **PDF** for an image-based book, **CBZ + PDF** for both, or **ZIP** to include the project manifest. When saving both, choose a CBZ filename once. The PDF uses the same folder and stem. Pick a new name if either file already exists. Both formats use the saved page order and preserve the rendered image dimensions. Export runs locally without a translation request.
