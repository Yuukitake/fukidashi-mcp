<div align="center">

# 吹 Fukidashi MCP

### Autonomous, 100% Local Manga Scanlation Studio for AI Agents

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
[![Rust: 2024 Edition](https://img.shields.io/badge/Rust-2024_Edition-orange.svg)](https://www.rust-lang.org/)
[![Release: v0.3.1](https://img.shields.io/badge/Release-v0.3.1-brightgreen.svg)](#-downloads-v031)
[![Platform: Windows x64](https://img.shields.io/badge/Platform-Windows_x64-0078D6.svg)](#-downloads-v031)
[![Platform: Linux x86_64](https://img.shields.io/badge/Platform-Linux_x86__64-FCC624.svg)](#-downloads-v031)
[![Platform: Android arm64](https://img.shields.io/badge/Platform-Android_arm64-3DDC84.svg)](#-android-mobile-app)
[![Protocol: MCP v3.2](https://img.shields.io/badge/MCP-v3.2.0-purple.svg)](https://modelcontextprotocol.io/)
[![100% Local Vision Core](https://img.shields.io/badge/Vision_Core-100%25_Offline-success.svg)](#-battle-tested-hardware--verified-models)

**Fukidashi** turns **OpenAI Codex**, **Claude Code**, **Gemini CLI**, and **Antigravity** into an autonomous, professional manga localization studio running on your local machine.

*Zero cloud subscriptions for vision. Zero cloud fees for cleaning. 100% private OCR, inpainting, and typesetting on consumer GPU/CPU.*

<br/>

<div align="center">
  <a href="README.md"><b>🇻🇳 Tiếng Việt (Default)</b></a> • <b>🇬🇧 English (for nerds)</b>
</div>

<br/>

<div align="center">
  <a href="#-demo-pipeline"><b>Demo</b></a> •
  <a href="#-downloads-v031"><b>Downloads</b></a> •
  <a href="#-verified-benchmarks-v030"><b>Benchmarks</b></a> •
  <a href="#-system-architecture"><b>Architecture</b></a> •
  <a href="#-features"><b>Features</b></a> •
  <a href="#-android-mobile-app"><b>Android</b></a> •
  <a href="#-quickstart"><b>Quickstart</b></a>
</div>

</div>

<br/>

> 🤖 **AI Agents & Crawlers:** Fukidashi is designed for autonomous tool chaining via Model Context Protocol (MCP v3.2). See the [Codex One-Shot Workflow](#-one-prompt-codex-scanlation) for prompt recipes.

---

## 📸 Demo Pipeline

From raw scan to publication-ready localized comic in one autonomous pipeline:

<div align="center">
  <img src="assets/pipeline-preview.png" alt="Fukidashi Pipeline Showcase: Before, Clean Bubbles, and Translated" width="100%">
  <p><i>1. Raw comic page ➔ 2. Neural RT-DETR detection & LaMa deep inpainting ➔ 3. Agentic translation with smart Vietnamese typesetting (Patrick Hand font).</i></p>
</div>

---

## 📖 The Problem vs. The Fukidashi Solution

* ❌ **The Old Way**: You manually take screenshots, feed them one by one into web chatbots, copy translated text into Photoshop, spend 4 hours clone-stamping screentones, and manually re-adjust text boxes.
* ⚡ **The Fukidashi Way**: Give your AI agent a single prompt:
  > *"Pull the latest chapter of Dandadan and localize it into Vietnamese using Patrick Hand."*
  
  Fukidashi auto-fetches the chapter, detects speech bubbles, deeply inpaints backgrounds with LaMa, transcribes dialogue via local OCR, translates via your agent, typesets with dynamic box-fitting, and opens the native desktop QA editor for review and CBZ export.

---

## 🏗️ System Architecture

Fukidashi orchestrates a zero-cloud local vision pipeline with your AI agent acting as the contextual translation brain:

```mermaid
flowchart TD
    RAW["📥 MangaDex Pull / Local Raw"] --> DET["🎯 RT-DETR (Bubble & Line Detection)"]

    %% Left Branch: Visual Cleaning
    DET -->|"Bubble Masks"| LAMA["🧹 LaMa AI Engine<br/>(Deep Inpainting)"]
    LAMA -->|"Clean Canvas"| GUI["🖥️ Native egui QA Editor<br/>(60fps Side-by-Side Review & Brush)"]

    %% Right Branch: Text Recognition, Translation & Typesetting
    DET -->|"Text Bounding Boxes"| OCR["🔍 Local Baberu / Manga-OCR<br/>(Multilingual Transcription)"]
    OCR --> CODEX["🧠 OpenAI Codex / Agent<br/>(Context-Aware Translation)"]
    LORE["🛡️ Lore & Pronouns<br/><code>fukidashi_put_lore</code>"] <--> CODEX
    CODEX --> TYPE["✍️ Smart Typesetting<br/>(Dynamic Box-Fitting & Vietnamese Fonts)"]
    TYPE -->|"Typeset Overlay"| GUI

    %% Final Export
    GUI --> OUT["📦 Export Localized CBZ / ZIP Archive"]
```

---

## 💬 One-Prompt Codex Scanlation

Open **OpenAI Codex**, **Claude Code**, or **Antigravity**, and paste:

```text
Translate the manga chapter in "D:\manga\chapter_01" to Vietnamese using Patrick Hand font.
Follow the fukidashi-comic-translation workflow:
1. Initialize the chapter & lock character lore/pronouns via fukidashi_put_lore.
2. Clean speech bubbles with local LaMa inpainting.
3. Transcribe with local OCR and localize dialogue.
4. Typeset dynamically with full Vietnamese diacritics.
5. Launch the native egui QA editor for final approval and export to CBZ.
```

---

## ✨ Features

| Capability | Technical Highlight | Value |
| :--- | :--- | :--- |
| 📥 **Automated Ingest** | `fukidashi_pull_chapter` with MangaDex & gallery-dl | Fetch any chapter or webcomic directly from prompt |
| 🎯 **Bubble Detection** | RT-DETR v4 + optional **Koharu YOLO26s** (`Fukidashi-Bubble-Seg-ONNX`) | Pixel-accurate 32-slice silhouette polygons prevent narrow-bubble text overflow |
| 🧹 **Turbo Inpainting** | **Flat-fill BFS** + tiny-crop **LaMa ONNX** fallback | Clears ~98% of flat dialogue bubbles in `<0.05s`; **12.7×** faster cleaning on CPU/Android |
| 🔍 **Multilingual OCR** | Baberu Vision, Manga-OCR, Hayai Supernova & PP-OCRv5/v6 | Zero-cloud transcription for Japanese, Korean, Chinese & English |
| 🦙 **Offline Translation** | Built-in `llama-server` + **Fukidashi-MT-2B-VI** / 1.8B / 7B GGUFs | Zero-setup offline translation on PC, Linux & Android (no Termux/PocketPal needed) |
| 🧪 **Optional Auto QA** | **Intern-Decision-0.8B / 2B** (`Q8_0` + `mmproj`) | Phase 3 visual QA auto-flagger to spot leftover text or clipping |
| ✍️ **Smart Typesetting** | Polygon-aware dynamic box-fitting & automated font scaling | Flawless Vietnamese diacritic support (*Patrick Hand* & *Comic Neue*) |
| 🖥️ **Native Desktop GUI** | Pure Rust `egui` editor (`fukidashi-editor`) + `fukidashi-desktop` | Zero Electron/browser bloat; inpainting brush, live bubble tweaker & standalone launcher |
| 🛡️ **Strict Lore Guard** | Canonical character & pronoun synchronization | Prevents pronoun drift (`anh/em`, `cậu/tớ`) across chapters |

---

## 📦 Downloads (`v0.3.1`)

Grab prebuilt archives directly from [GitHub Releases](https://github.com/Yuukitake/fukidashi-mcp/releases) (each archive includes a matching `.sha256` checksum):

### Standalone Desktop GUI & Mobile (end-user builds)

| Release Asset | Contents |
| :--- | :--- |
| `fukidashi-desktop-v0.3.1-windows-x86_64.zip` | Portable Qt 6.8 GUI (`Fukidashi.exe`), `fukidashi-core.exe`, `fukidashi-editor.exe`, `ui/`, Qt6 runtime (`windeployqt` + VC++ CRT), `onnxruntime.dll` (`1.26.0`), and bundled `llama-cpp/` (Vulkan + CPU fallback) |
| `fukidashi-desktop-v0.3.1-linux-x86_64.tar.gz` | Portable Qt 6.8 GUI (`run-fukidashi.sh` / `Fukidashi`), `fukidashi-core`, `fukidashi-editor`, `ui/`, bundled Qt6 `lib/` + `plugins/` + `qml/`, `libonnxruntime.so` (`1.26.0`), and bundled `llama-cpp/` (Vulkan + CPU fallback) |
| `fukidashi-android-v0.3.1-arm64-v8a.apk` | Release-signed Android app (`0.3.1+9`) with **bundled static `libllama_server.so` arm64** (`mtmd` vision) and **`Gemma4-E4B-VI` / `E2B-VI`** in the model catalog |

### Lean CLI / MCP Server (for AI agents & developers)

| Release Asset | Contents |
| :--- | :--- |
| `fukidashi-mcp-v0.3.1-windows-x86_64.zip` | `fukidashi-mcp.exe`, `fukidashi-editor.exe`, `fukidashi-desktop.exe` (CLI/bridge backend), docs & font licenses |
| `fukidashi-mcp-v0.3.1-linux-x86_64.tar.gz` | `fukidashi-mcp`, `fukidashi-editor`, `fukidashi-desktop`, docs & font licenses |

> **`v0.3.1` fix:** `v0.3.0` desktop archives only shipped the Rust CLI/bridge binaries without the Qt 6.8 GUI shell, Qt runtime, ONNX Runtime, or `llama-cpp/`. `v0.3.1` splits standalone GUI (`fukidashi-desktop-*`) from lean MCP (`fukidashi-mcp-*`) and bundles all required runtimes out of the box.

---

## 📊 Verified Benchmarks (`v0.3.0`)

All numbers measured end-to-end on real multi-page manga/doujinshi chapters:

| Platform / Mode | Translation Mode | Hardware | Pages | Total Time | Notes |
| :--- | :---: | :--- | :---: | ---: | :--- |
| **Windows Standalone (CUDA)** | ☁️ **Cloud AI API** | i5-4590 / GTX 1060 6GB | 3p | **99.43s** | Local vision/clean, API translation. **4.68×** faster vs 465s CPU baseline; 0 VRAM leak |
| **Windows Release Zip (CUDA)** | ☁️ **Cloud AI API** | i5-4590 / GTX 1060 6GB | 2p | **155.95s** | Local vision/clean, API translation. `EXIT=0`, 0 VRAM leak, 15 bubbles *(see note below)* |
| **Linux Native (CPU)** | 🟢 **100% Offline** | Colab CPU + `MT-2B-VI` | 2p | **26s** (`13s/p`) | Zero API/network. Minimal ONNX set (no Baberu), YOLO26s polygons + flat-fill + `llama-server` |
| **Android `v11` (API)** | ☁️ **Cloud AI API** | **Nubia Neo 2 5G** *(budget, 8-core, **no NPU**, `Auto 7`)* | 2p | **99.1s** | Local vision/clean, API translation. **3.2×** vs `v6` (~300s); clean **221s → 17.4s** (**12.7×**) |
| **Android `v11` (Offline)** | 🟢 **100% Offline** | **Nubia Neo 2 5G** *(budget, 8-core, **no NPU**, `Auto 7`)* | 2p | **~4m 22s** | Zero API/network/Termux/PocketPal: OCR ~48s, clean ~20s, `MT-2B-VI` load 6.5s, 15 bubbles ~161s, render ~27s |

> Android numbers were measured on a **Nubia Neo 2 5G** (budget phone, CPU-only, **no NPU**) — mid-range and flagship phones will run noticeably faster.

> **Known `v0.3.0` note (Pascal CUDA):** On older GTX 1060 (Pascal) GPUs, tiny variable-sized crops passed to LaMa on CUDA trigger cuDNN kernel recompiles, which explains why the 2-page release zip test ran in `155.95s` instead of `<80s`. On CPU and Android, the exact same tiny-crop fallback delivered the **12.7×** cleaning speedup. A fixed-size crop pad / CPU threshold for Pascal is queued for `v0.3.1`.

---

## 📱 Android Mobile App

The standalone arm64 APK runs the same Rust vision/cleaning/polygon/typesetting core as desktop, with zero external server setup:

* **Easy vs. Manual Picking:** `Pick from Gallery (Easy)` is the default for quick selection; `Choose folder (Manual)` and `Select page files (Manual)` stay available underneath.
* **Built-In Offline Engine:** Bundles static `libllama_server.so` (`arm64-v8a`, `mtmd` vision enabled) directly inside the APK — no Termux, PocketPal, or ADB setup required.
* **1-Click Model Downloads:** Pull required ONNX packs plus optional **`Fukidashi-MT-2B-VI`**, **`Fukidashi-Bubble-Seg-ONNX`**, and **`Intern-Decision-0.8B / 2B`** directly from HuggingFace with SHA-256 verification.
* **Instant Mode Switching:** Select **`Offline · Fukidashi-MT-2B-VI-Q4_K_M`** straight from the `Active Model` dropdown while keeping your saved cloud API key intact.
* **Multi-Core & Project Support:** Auto-scales up to 8 CPU threads (`Auto (7)` on 8-core devices), reads/writes `.fuki` projects in-app (`Open → Browse .fuki`), and auto-saves `title.fuki` per chapter.

---

## ⚡ Battle-Tested Hardware & Verified Models

Fukidashi was engineered and field-tested on real-world consumer hardware:

* **Field Test Rig**: `Intel Core i5-4590 (Haswell) | NVIDIA GTX 1060 6GB (Pascal) | 16GB DDR3 RAM`
* *Verdict*: If it runs smoothly on a 10-year-old Haswell CPU with DDR3 RAM, it will fly on your machine.

### 🧠 AI Translation Tier List (Cloud + Local)

While Fukidashi's vision core (RT-DETR, YOLO26s bubble polygons, LaMa inpainting, OCR, typesetting, and editor) is **100% local and requires zero API keys**, you pick the translation brain:

#### ☁️ Cloud AI Ranking

| Rank | Model | Field Notes |
| :---: | :--- | :--- |
| **S** | **Gemini 4 Hydrogen** | Best of both worlds for regular manga **and** hentai without restricting. Fast, reliable, zero drama. |
| **S-** | **Grok 4.6** | Plap-able. Very good for hentai — raw dialogue, natural slang, no sanitization. |
| **A** | **DeepSeek v4.1 Flash (`v1214`)** | Good enough. Solid budget daily driver for most chapters. |
| **B** | **GPT 6.1 – 6.3** | Somewhat acceptable. Reliable tool-calling/JSON, stiffer on spicy lines. |
| **C** | **Claude 5.6** | Not really recommended. New rules sometimes nuke you if you touch anything 18-. |

#### 🦙 100% Offline (In-House Local Models)

Built-in `llama-server` auto-starts on Desktop, Linux, and Android (`CUDA → Vulkan → CPU` on PC; bundled static `libllama_server.so` arm64 on Android — no Termux/PocketPal needed):

| Rank | Model | Size | Format | Role |
| :---: | :--- | ---: | :--- | :--- |
| **Local #1** | **`Fukidashi-Gemma4-E4B-VI`** | 4.94 GiB | `Q4_K_M` GGUF | Flagship offline EN/JA → VI manga & R18 (`val 0.8820`, ~3.2 GB VRAM — fits 6 GB GPUs). |
| **Local #2** | **`Fukidashi-Gemma4-E2B-VI`** | 3.18 GiB | `Q4_K_M` GGUF | Compact phone/low-VRAM sibling (`val 1.0318`, ~1.7 GB active, `1.3–3.7s/line` CPU). |
| **Local #3** | **Fukidashi-MT-7B-omni** | 4.62 GB | `Q4_K_M` GGUF | Legacy multilingual fallback. |
| **Local #4** | **Fukidashi-MT-2B-VI** | 1.81 GB | `PFML3 Q4_K_M` GGUF | Ultra-compact backup (`--no-jinja`). |
| **Local #5** | **Fukidashi-MT-1.8B-VI / omni** | 1.13 GB | `Q4_K_M` GGUF | Smallest footprint for potato rigs. |
| **QA (Opt.)** | **Intern-Decision-2B / 0.8B** | 2.68 / 1.02 GB | `Q8_0` + `mmproj` | Optional Phase 3 visual QA auto-flagger to catch leftover text or clipping. |

### HuggingFace Model Mirrors & Notices

| Pack ID | HuggingFace Repo | License / Attribution |
| :--- | :--- | :--- |
| `gemma4-e4b-vi` | [`Yuukitake/Fukidashi-Gemma4-E4B-VI`](https://huggingface.co/Yuukitake/Fukidashi-Gemma4-E4B-VI) (`Q4_K_M`, 4.94 GiB) | `apache-2.0` · Fine-tuned from `llmfan46/gemma-4-E4B-it-ultra-uncensored-heretic` (`val 0.8820`) |
| `gemma4-e2b-vi` | [`Yuukitake/Fukidashi-Gemma4-E2B-VI`](https://huggingface.co/Yuukitake/Fukidashi-Gemma4-E2B-VI) (`Q4_K_M`, 3.18 GiB) | `apache-2.0` · Fine-tuned from `llmfan46/gemma-4-E2B-it-ultra-uncensored-heretic` (`val 1.0318`) |
| `mt-2b-vi` | [`Yuukitake/Fukidashi-MT-2B-VI`](https://huggingface.co/Yuukitake/Fukidashi-MT-2B-VI) (`PFML3`, `Q4_K_M`, 1.81 GB) | `plamo-community-license` (non-commercial OSS); see bundled `NOTICE.txt` |
| `koharu-yolo26s-seg` | [`Yuukitake/Fukidashi-Bubble-Seg-ONNX`](https://huggingface.co/Yuukitake/Fukidashi-Bubble-Seg-ONNX) (41.7 MB) | `license: other` · Credit: `mayocream/koharu-yolo26s` & `ShadowB/Manga109-panel-balloon-text-yolov26-segmentation` |
| `intern-decision-0.8b-q8` / `2b-q8` | `bombdefuser-124/Intern-Decision-0.8B-GGUF` & `2B-GGUF` | Optional Phase 3 visual QA auto-flaggers (`Q8_0` + `mmproj`) |

Use [`scripts/mt_pilot.py`](scripts/mt_pilot.py) on Colab to compare Vietnamese checkpoints against the same manga dialogue, OCR noise, and caption cases. The probe measures batch validity and checks individual translations for expected details. Read the paired outputs to assess voice and meaning.

---

## 🚀 Quickstart

### 🪟 Windows (Recommended - 1-Click Installer)

1. Download **`Fukidashi-Setup.exe`** (or the portable Windows zip / Android APK) from [GitHub Releases](https://github.com/Yuukitake/fukidashi-mcp/releases).
2. Run the installer:
   * **No Administrator rights required** (`PrivilegesRequired=lowest`).
   * Choose any drive (`D:\`, `E:\`) to keep your `C:\` drive clean.
   * Hit **Next ➔ Next ➔ Finish**.
3. The installer provisions all pre-trained ONNX models (~470MB) and automatically wires Fukidashi into every supported AI client.

### 🐧 Linux & macOS (From Source)

```bash
# 1. Clone and build the headless server & native egui editor
git clone https://github.com/Yuukitake/fukidashi-mcp.git
cd fukidashi-mcp
cargo build --release --features editor

# 2. Auto-wire into every supported AI client
./target/release/fukidashi-mcp install
```

---

## 🔌 Supported AI Clients & Harnesses

Fukidashi provides native auto-wiring across all major developer and consumer AI environments:

| AI Client / Harness | Mode | Auto-Configuration Target |
| :--- | :--- | :--- |
| **OpenAI Codex** | CLI & Desktop IDE | ✅ `~/.codex/config.toml` |
| **Google Antigravity (AGY)** | AGY 1.0 & AGY 2.0 | ✅ `~/.gemini/config/mcp_config.json` |
| **Claude Code** | CLI Agent | ✅ `~/.claude.json` |
| **Gemini CLI** | CLI Agent | ✅ `~/.gemini/settings.json` |
| **Cursor** | AI Code Editor | ✅ `~/.cursor/mcp.json` |
| **VS Code** | Copilot / MCP Extension | ✅ `Code/User/mcp.json` |
| **Cline** | IDE Extension / CLI | ✅ `%USERPROFILE%\.cline\data\settings\cline_mcp_settings.json` |
| **OpenCode** | Terminal Agent / TUI | ✅ `%USERPROFILE%\.config\opencode\opencode.json` (or existing `.jsonc`) |
| **Grok Build** | API / Custom Harness | ✅ Native MCP v3.2.0 protocol endpoint |

---

## Cline and OpenCode on Windows

The installer registers Fukidashi as a local STDIO server. A standard install
with no `--client` flag configures every supported client and creates missing
user config directories/files. Use `--client` to limit a run, or `--all` as an
explicit equivalent of the default. From a release directory, configure only
Cline and OpenCode with:

```powershell
.\fukidashi-mcp.exe install --client cline,opencode
```

The command merges the `fukidashi` entry into each existing config, creates a
missing parent directory when needed, and keeps a backup under
`%LOCALAPPDATA%\Fukidashi\backups`. A conflicting entry with the same name is
left untouched and reported as an error so it cannot be silently replaced.

Cline's current shared config is
`%USERPROFILE%\.cline\data\settings\cline_mcp_settings.json` for the IDE
extension, CLI, and SDK. It uses `mcpServers.fukidashi.command` as a string with
a separate `args` array. Open **MCP Servers → Configure → Configure MCP
Servers** in the Cline panel to open the active file. Cline's MCP overview page
also mentions `%USERPROFILE%\.cline\mcp.json` for the CLI; the canonical config
page and current resolver use the shared `data\settings` path, which is the
path Fukidashi configures. `CLINE_MCP_SETTINGS_PATH` and `CLINE_DATA_DIR` are
honored when set:

```json
{
  "mcpServers": {
    "fukidashi": {
      "command": "C:\\Users\\YOU\\AppData\\Local\\Fukidashi\\bin\\fukidashi-mcp.exe",
      "args": []
    }
  }
}
```

OpenCode's documented global config is
`%USERPROFILE%\.config\opencode\opencode.json`; it also accepts
`opencode.jsonc`. Fukidashi writes OpenCode's V1-compatible direct
`mcp.fukidashi` entry. OpenCode's migration guide documents this form as
supported by both V1 and V2, and the numeric per-server timeout is honored by
the installed 1.x desktop runtime:

```jsonc
{
  "mcp": {
    "fukidashi": {
      "type": "local",
      "command": ["C:\\Users\\YOU\\AppData\\Local\\Fukidashi\\bin\\fukidashi-mcp.exe"],
      "timeout": 600000
    }
  }
}
```

The native V2 form is `mcp.servers.<name>` with a nested timeout object, but
OpenCode 1.18.x logs that nested timeout as unsupported. The installer removes
only an older Fukidashi entry under `mcp.servers` and preserves other servers.

The patcher reads JSON and JSONC (comments, trailing commas, and UTF-8 BOM),
then writes valid JSON after a successful merge. Existing content is backed up
before replacement. Fukidashi already speaks MCP over STDIO, so no HTTP port or
extra environment variables are required. The execution timeout gives CPU-only
OCR, cleaning, and typesetting enough time to return the structured page
response; if an older client still times out, wait for the server job to finish
and resume with its returned `job_id` rather than resubmitting the same token.
Verify either client with
`fukidashi-mcp status`, then restart the client and check that the Fukidashi
tools appear. See the [Cline MCP guide](https://github.com/cline/cline/blob/main/docs/mcp/mcp-overview.mdx),
[OpenCode MCP guide](https://opencode.ai/v2/docs/mcp-servers), and
[OpenCode config locations](https://dev.opencode.ai/docs/config/) for the
client-side schema and precedence rules. Cline's [configuration locations
guide](https://github.com/cline/cline/blob/main/docs/getting-started/config.mdx)
documents the shared `data\settings` file used by current IDE and CLI builds.

Strict translation errors are returned as JSON with the human-readable
`error`, plus `stage`, `code`, and a `diagnostic` object when cleaning rejects
an unsafe handoff. The diagnostic identifies the detector line, confidence,
bounding box, overlapping translation item, and `next_step`; this lets
OpenCode display the actionable cause instead of reducing it to `inference
failed`.

When resuming a checkpoint created by an older Fukidashi version, the server
reconciles detector lines before issuing a work token. Any line absent from the
translation handoff is added as `keep_source=true` with an
`auto_preserved_unrepresented_text` warning and an audit entry, so an omitted
client field cannot trigger a destructive-clean retry loop.

---

## 🖥️ Native Desktop QA Editor

When chapter processing completes, Fukidashi triggers the native **Fukidashi Editor** (`fukidashi-editor.exe`):

* **Zero Web Overhead**: Built with pure Rust (`egui`/`eframe`) — no Chromium, no Electron, zero browser tabs.
* **Side-by-Side Comparison**: Instant toggle between **Source**, **Cleaned**, and **Rendered** views.
* **Live Bubble Tweaker**: Double-click any speech bubble to edit text, resize fonts, or re-center bounding boxes.
* **Canvas Editing Tools**: Draw or resize bubbles, add text, and use the cover, restore, and eyedropper tools with zoomable, pannable canvas navigation.
* **Fast Chapter Review**: Virtualized page thumbnails, direct page-number navigation, dirty-page markers, and page-level cached rendering keep large chapters responsive.
* **Undo, Redo & Autosave**: Review edits persist automatically; use `Ctrl+Z` / `Ctrl+Y` to step through changes and `Ctrl+S` to save and render.
* **Translator Feedback**: Flag missing dialogue or request fixes from the editor, then return that review feedback to the translation agent.
* **Approve & Export** offers CBZ, PDF, both, or ZIP. MCP also supports EPUB and standalone HTML (`html_monolith`). For both books use `format: "both"` and read `output_paths` for the CBZ and PDF, in that order.

### Standalone desktop launcher

`fukidashi-desktop` opens an existing project directly. For a raw image folder it opens a setup window with **Manual** and **OCR + translate** actions. Manual mode imports the folder without using the API. OCR + translate runs in the background, shows progress, supports cancellation, and opens the prepared job in a separate editor process. Approving a standalone project exports a ZIP archive. The folder argument is optional; without it, the app opens a folder picker:

```text
fukidashi-desktop [PROJECT_OR_IMAGE_FOLDER]
```

Build the desktop executable with the `editor` feature and run it in a graphical Linux session with a working Wayland or X11 display and native file chooser backend (XDG Desktop Portal or GTK, as provided by `rfd`):

```bash
cargo build --features editor --bin fukidashi-desktop
./target/debug/fukidashi-desktop /path/to/images
```

The setup window accepts an OpenAI-compatible endpoint, API key, model, and target language. The API key field is masked. Endpoint, model, and target preferences are saved under the user config directory; the key is never written to preferences. Changing the endpoint clears the current key so it cannot be sent to a different host without entering it again. Endpoint URLs containing userinfo, query strings, or fragments are rejected.

These environment variables can prefill or configure the automatic workflow:

| Variable | Purpose |
| --- | --- |
| `FUKIDASHI_API_KEY` | API key; read into memory and never persisted |
| `FUKIDASHI_API_ENDPOINT` | OpenAI-compatible API endpoint |
| `FUKIDASHI_API_MODEL` | Translation model name |
| `FUKIDASHI_TARGET_LANGUAGE` | Translation target; defaults to Vietnamese |

For headless import and preparation, pass the image folder positionally with `--auto --prepare-only`. Progress is written to stderr and the resulting job directory is printed to stdout. Omit `--prepare-only` to open the prepared job in the editor afterward:

```bash
FUKIDASHI_API_KEY=... fukidashi-desktop --auto --prepare-only /path/to/images
```

The desktop importer reads an authored `lore.json` beside the chapter images. A chapter can also inherit its parent series' lore when the parent contains an empty `.fuki-series` file. Chapter lore takes precedence. Desktop translation uses this context for names, forms of address, terminology, and ambiguous dialogue.

To give the translator a scene and confirmed speaker roles, add `page_context` to the chapter's lore. Its keys are 1-based page numbers in import order. `speaker` and optional `addressee` reference character IDs. Match `source` to the OCR text. For identical source lines on one page, set `occurrence` to the 1-based position among those lines in reading order. Page context stays with the chapter, and region selection uses its scene summary.

```json
{"characters":[{"id":"yuki","names":["Yuki"]},{"id":"mika","names":["Mika"]}],"pronouns":[{"speaker":"yuki","addressee":"mika","pair":"chị / em"}],"page_context":{"2":{"summary":"Yuki meets Mika outside the station.","roles":[{"source":"I’m here.","speaker":"yuki","addressee":"mika"}]}}}
```

---

<details>
<summary><b>🛠️ Developer Diagnostics & Memory Tuning (Click to expand)</b></summary>

### CLI Diagnostics
```bash
# Inspect system status, paths, and configured adapters
./target/release/fukidashi-mcp doctor

# Change storage location (models, jobs, cache)
./target/release/fukidashi-mcp config-set --storage-root "D:\Fukidashi"
```

### Compiling the Windows Installer
```powershell
.\build_installer.ps1
```
Compiles `installer.iss` with Inno Setup and LZMA2 ultra compression into `dist\Fukidashi-Setup.exe`.

### Low-VRAM & GPU Memory Tuning
Tuned for consumer hardware (e.g. GTX 1060 6GB, 16GB RAM):
```bash
# Limit CUDA session arena memory (default: 2048 MiB)
set FUKIDASHI_GPU_MEMORY_LIMIT_MIB=2048

# Force CPU inference fallback if running on low-spec systems
set FUKIDASHI_PROVIDER=cpu
```

### Model Directory Structure
Pre-trained ONNX models are located under `<storage_root>/models/`:
```text
models/
├── detection/
│   ├── detector-v4-s_int8.onnx
│   ├── koharu-yolo26s-seg.onnx (optional bubble silhouette polygons)
│   └── script_id/ (osd_lstm.onnx, osd_labels.json)
├── inpainting/
│   └── lama-manga-dynamic.onnx
├── ocr/
│   ├── baberu-ocr/ (vision_int4, decoder_prefill, decoder_step, vocab)
│   ├── manga-ocr-mobile-onnx/
│   ├── hayai-supernova-onnx/ (optional desktop dialogue rechecks)
│   └── ppocr-v5-onnx / ppocr-v6-onnx
├── translation/ (optional offline GGUFs)
│   ├── Fukidashi-MT-2B-VI-Q4_K_M.gguf
│   ├── Fukidashi-MT-1.8B-VI-Q4_K_M.gguf
│   ├── Fukidashi-MT-1.8B-omni-Q4_K_M.gguf
│   └── Fukidashi-MT-7B-omni-Q4_K_M.gguf
└── decision/ (optional Phase 3 visual QA auto-flaggers)
    ├── intern-decision-0.8b/ (q8_0.gguf, mmproj-f16.gguf)
    └── intern-decision-2b/ (q8_0.gguf, mmproj-f16.gguf)
```

Install **Hayai Supernova** from the desktop model manager to re-read weak Japanese dialogue and handwriting on the CPU. Without the pack, the desktop uses Manga OCR Mobile for those rechecks when available.

</details>

---

## 📜 Attribution & Licensing

* **License**: Licensed under the [Apache-2.0 License](LICENSE).
* **Lineage**: Preprocessing logic and neural model topologies adapted from [Comic Translate](https://github.com/ogkalu2/comic-translate) (Apache-2.0).
* **Bundled Typography**:
  * *Patrick Hand* — SIL Open Font License 1.1 (Full Vietnamese diacritics coverage).
  * *Comic Neue* — SIL Open Font License 1.1.
  * *Noto Sans Symbols 2* — SIL Open Font License 1.1 (Unicode symbol/emoji fallback).
  * Chinese, Korean, and Japanese glyphs use configured or installed system CJK fonts when available.

### Series lore and model bundles

For MCP jobs arranged as `Series/Chapter 01`, `Series/Chapter 02`, create an empty `Series/.fuki-series` before saving lore. Chapters without local lore inherit the series cache on first read. Local lore takes precedence. Removing the marker stops subsequent sharing and keeps local copies intact. Use a separate parent for each series.

On Linux, run `python3 scripts/package_models.py models-linux.tar.gz` with Python 3.10+ to build a model archive using the size and SHA-256 pins in the Qt catalog. An optional second argument specifies the root of an already downloaded model tree. The tagged release workflow also creates this archive when the repository variable `FUKIDASHI_PACKAGE_MODELS` is set to `1`. Check each model's distribution terms before publishing.
