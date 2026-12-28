<div align="center">

# 吹 Fukidashi

### Mấy ní cần đọc manga / hentai mà đ có tiếng Việt? Để tôi lo.

**Bấm phát là dịch. Tự xóa chữ gốc, tự nhét chữ Việt vào bong bóng, chạy được trên cả PC lẫn điện thoại Android.**

[![Release: v0.3.1](https://img.shields.io/badge/B%E1%BA%A3n_m%E1%BB%9Bi-v0.3.1-brightgreen.svg)](#-tải-về-v031)
[![Windows](https://img.shields.io/badge/Windows-x64-0078D6.svg)](#-tải-về-v031)
[![Linux](https://img.shields.io/badge/Linux-x86__64-FCC624.svg)](#-tải-về-v031)
[![Android](https://img.shields.io/badge/Android-arm64-3DDC84.svg)](#-có-gì-ngon-trên-bản-android)
[![Offline](https://img.shields.io/badge/Offline-100%25_được_luôn-success.svg)](#-xếp-hạng-ai-dịch-cloud--local)

<br/>

**[🇻🇳 Tiếng Việt (Mặc định)](README.md)** &nbsp;•&nbsp; **[🇬🇧 English (for nerds)](README.en.md)**

<br/>

[Tải về](#-tải-về-v031) • [Dùng sao?](#-cách-dùng-siêu-dễ-không-cần-biết-code) • [Xếp hạng AI](#-xếp-hạng-ai-dịch-cloud--local) • [Bản Android](#-có-gì-ngon-trên-bản-android) • [Tốc độ thật](#-tốc-độ-thực-tế-test-thật-không-chém) • [Dành cho dev](README.en.md)

</div>

---

## 👋 Cái này làm được gì?

Nói ngắn gọn cho dễ hiểu: mấy ní vứt nguyên 1 folder truyện tiếng Nhật / Anh / Trung / Hàn vô đây. Nó tự làm hết từ A tới Z:

1. **Tự tìm bong bóng thoại** (cả bong bóng méo/hẹp, có thêm gói `Fukidashi-Bubble-Seg` để chữ khỏi tràn viền).
2. **Tự tẩy sạch chữ cũ** (bóng trắng xóa cái rụp `<0.05s`, chỗ có nền hoa văn thì AI tự vá lại).
3. **Tự đọc chữ trong ảnh (OCR)** rồi đưa cho AI dịch sang tiếng Việt.
4. **Tự xếp chữ tiếng Việt vô bóng** bằng font đẹp đủ dấu (*Patrick Hand*, *Comic Neue*).
5. **Mở cửa sổ xem lại** — thích sửa câu nào, kéo bóng nào, xuất CBZ/PDF/ZIP đều bấm tay được hết.

Không cần Photoshop. Không cần biết code. Không cần thuê bao tháng cho phần xóa chữ/nhận diện.

<div align="center">
  <img src="assets/pipeline-preview.png" alt="Trước, sau khi xóa chữ, và sau khi dịch tiếng Việt" width="100%">
  <p><i>Ảnh gốc ➔ Tự dò &amp; xóa sạch chữ ➔ Dịch sang tiếng Việt và tự nhét lại vô bong bóng.</i></p>
</div>

---

## 📦 Tải về (`v0.3.1`)

Vào thẳng [GitHub Releases](https://github.com/Yuukitake/fukidashi-mcp/releases) tải đúng bản máy mấy ní dùng:

### 🖥️ Bản Standalone có giao diện (người thường tải cái này)

| Bản tải | Dùng cho | Ghi chú |
| :--- | :--- | :--- |
| **`fukidashi-desktop-v0.3.1-windows-x86_64.zip`** | PC Windows 64-bit | App GUI đầy đủ **`Fukidashi.exe`** (kèm `fukidashi-core.exe`, Qt 6.8, `onnxruntime.dll`, `llama-cpp/` Vulkan/CPU). Giải nén bấm `Fukidashi.exe` là xài! |
| **`fukidashi-desktop-v0.3.1-linux-x86_64.tar.gz`** | PC Linux 64-bit | App GUI đầy đủ **`run-fukidashi.sh` / `Fukidashi`** (kèm `fukidashi-core`, Qt 6.8, `libonnxruntime.so`, `llama-cpp/` Vulkan/CPU). |
| **`fukidashi-android-v0.3.1-arm64-v8a.apk`** | Điện thoại Android (arm64) | Bản ký release (`0.3.1+9`), đóng gói sẵn `libllama_server.so` offline bên trong + menu tải `E4B-VI` / `E2B-VI` mới! |

### 🛠️ Bản MCP Server / CLI (cho dev & AI agent)

| Bản tải | Dùng cho | Ghi chú |
| :--- | :--- | :--- |
| **`fukidashi-mcp-v0.3.1-windows-x86_64.zip`** | PC Windows 64-bit | Bản nhẹ không kèm Qt: `fukidashi-mcp.exe`, `fukidashi-editor.exe`, `fukidashi-desktop.exe` (CLI/backend) |
| **`fukidashi-mcp-v0.3.1-linux-x86_64.tar.gz`** | PC Linux 64-bit | Bản nhẹ không kèm Qt: `fukidashi-mcp`, `fukidashi-editor`, `fukidashi-desktop` |

> Mỗi file trên Releases đều có kèm `.sha256` để mấy ní kiểm tra nếu thích.  
> Bản `v0.3.1` sửa luôn lỗi thiếu GUI Qt trên bản `v0.3.0`, thêm `Fukidashi-Gemma4-E4B-VI` & `E2B-VI`, và bổ sung nhận diện gói cập nhật Linux.

---

## ⚡ Cách dùng siêu dễ (không cần biết code)

### Trên PC (Windows / Linux)
1. Tải bản **`fukidashi-desktop-v0.3.1-...`** rồi giải nén vào ổ nào còn dư chỗ.
2. Windows: mở **`Fukidashi.exe`** · Linux: chạy **`./run-fukidashi.sh`** (hoặc `./Fukidashi`).
3. Lần đầu app sẽ hỏi tải model cần thiết (~470 MB) — bấm **tải** rồi ngồi chơi 1–2 phút.
4. Chọn **1 trong 2 kiểu dịch**:
   - **Dùng API Cloud** (nhanh nhất): dán API key, bấm nút lấy danh sách model rồi chọn model ngon (xem bảng rank bên dưới).
   - **Chạy Offline 100%** (khỏi cần mạng/key): tải **`Fukidashi-Gemma4-E4B-VI`** hoặc **`E2B-VI`** trong mục quản lý model rồi chạy thẳng (đã kèm sẵn `llama-cpp/` Vulkan/CPU).
5. Bấm **OCR + translate** → ngồi đợi → mở editor duyệt lại rồi xuất **CBZ / PDF / ZIP**.

### Trên Điện thoại Android
1. Cài file **`fukidashi-android-v0.3.1-arm64-v8a.apk`** (cài đè thẳng lên `v0.3.0` không mất dữ liệu).
2. Mở app, bấm tải model khi nó nhắc (có nút tải thêm model offline nếu muốn).
3. Bấm **`Pick from Gallery (Easy)`** để chọn ảnh truyện cho lẹ (vẫn có nút chọn folder tay bên dưới nếu mấy ní thích tự quản lý).
4. Muốn dùng Offline? Trong menu **`Active Model`**, đổi thẳng qua **`Offline · Fukidashi-MT-2B-VI-Q4_K_M`** (API key cũ vẫn được giữ nguyên, thích lúc nào đổi lại lúc đó).
5. Xong thì nó tự lưu file `.fuki` luôn — lần sau bấm `Open → Browse .fuki` mở lại coi tiếp.

> **Xài với AI agent (Codex, Claude Code, Antigravity, Cline, OpenCode...)?**  
> Nó vẫn là MCP server đầy đủ — chạy `fukidashi-mcp install` là tự nối vô hết các client. Chi tiết kỹ thuật mấy ní bấm qua [**English (for nerds)**](README.en.md).

---

## 🏆 Xếp hạng AI dịch (Cloud + Local)

Phần dò bóng, xóa chữ, OCR, xếp chữ là **chạy 100% trên máy mấy ní**. Còn phần dịch thì mấy ní tự chọn não — đây là bảng xếp hạng thực tế sau khi đè truyện ra test:

### ☁️ Cloud AI (nhanh, khôn, cần API key)

| Hạng | Model | Đánh giá thật |
| :---: | :--- | :--- |
| **S** | **Gemini 4 Hydrogen** | **Best of both worlds** cho cả manga lẫn hentai, không bị chặn vớ vẩn. Dịch ngon, nhanh, ít drama. |
| **S-** | **Grok 4.6** | **Plap-able.** Rất ngon cho hentai — thoại bạo, tự nhiên, không né tránh. |
| **A** | **DeepSeek v4.1 Flash (`v1214`)** | **Ổn áp, ngon đủ dùng.** Kèo kinh tế để cày chapter hàng ngày. |
| **B** | **GPT 6.1 – 6.3** | **Tạm chấp nhận được.** Chuẩn chỉ kỹ thuật, nhưng mấy đoạn cay/nóng thì hơi cứng. |
| **C** | **Claude 5.6** | **Không khuyến khích lắm.** Rule mới thỉnh thoảng bay màu/nuke mấy ní nếu đụng vô mấy kèo 18-. |

### 🦙 Dàn Model Local của nhà mình (100% Offline, khỏi API, khỏi mạng)

App tự chạy sẵn `llama-server` đi kèm (`CUDA → Vulkan → CPU` trên PC; tích hợp sẵn `libllama_server.so` trong APK trên Android). Không cần cài Termux, Ollama hay PocketPal gì hết:

| Hạng Local | Model | Dung lượng | Dùng khi nào? |
| :---: | :--- | ---: | :--- |
| **#1 (MỚI)** | **`Fukidashi-Gemma4-E4B-VI`** *(apache-2.0)* | **4.94 GB** (`~3.2 GB` VRAM) | **Trùm local mới của nhà!** Fine-tune `4,438` câu sạch + `Lore:` (`val 0.8820`) — vừa khít **GTX 1060 6GB**, dịch EN/JA/R18 mượt như scanlator thật! |
| **#2 (MỚI)** | **`Fukidashi-Gemma4-E2B-VI`** *(apache-2.0)* | **3.18 GB** (`~1.7 GB` RAM/VRAM) | **Chân ái điện thoại & máy 4GB!** Fine-tune cùng bộ `4,438` câu (`val 1.0318`), chạy **`1.3–3.7s/câu`** trên CPU 8 nhân! |
| **#3** | `Fukidashi-MT-7B-omni` | 4.62 GB | Bản dự phòng đa ngôn ngữ đời cũ. |
| **#4** | `Fukidashi-MT-2B-VI` | 1.81 GB | Siêu nhẹ (`PFML3`, tự chạy `--no-jinja`) cho máy cực ít dung lượng. |
| **#5** | `Fukidashi-MT-1.8B-VI` / `1.8B-omni` | 1.13 GB | Siêu nhẹ nhất cho dàn máy khoai tây. |
| **Soi lỗi (tùy chọn)** | **Intern-Decision-0.8B / 2B** | 1.02 / 2.68 GB | Phụ tá tự soát lỗi ảnh sau khi render (sót chữ, cắt chữ) — thích thì tải, không bắt buộc. |

---

## 📱 Có gì ngon trên bản Android?

- **Chọn ảnh kiểu người thường:** Nút **`Pick from Gallery (Easy)`** để lên đầu tiên, khỏi phải mò đường dẫn thư mục.
- **Offline thật 100%:** Engine `libllama_server.so` arm64 đóng gói thẳng vô APK. Tải `MT-2B-VI` xong tắt Wi-Fi/4G vẫn dịch ngon.
- **Chuyển mode 1 chạm:** Đổi qua lại giữa Gemini/Cloud API và `Offline · MT-2B-VI` ngay trong dropdown `Active Model`.
- **Tự ăn đa nhân:** Tự đẩy lên tới 8 nhân (`Auto (7)` trên máy 8 nhân) thay vì bị bó 4 nhân như bản cũ.
- **Bơm tốc độ xóa chữ:** Bóng thoại nền trơn tô phát ăn ngay; chỗ nào lấm chấm nền mới cắt miếng nhỏ cho LaMa vá — **nhanh gấp 12.7×** so với bản cũ.
- **Hỗ trợ `.fuki`:** Tự lưu tiến độ theo từng chap để mở lại sửa tiếp.

---

## ⏱️ Tốc độ thực tế (test thật, không chém)

Tất cả số dưới đây là đo full từ lúc bỏ ảnh vào tới lúc ra trang dịch hoàn chỉnh:

| Máy / Chế độ | Chế độ dịch | Cấu hình | Số trang | Thời gian | Ghi chú |
| :--- | :---: | :--- | :---: | ---: | :--- |
| **Windows Standalone (CUDA)** | ☁️ **Có API AI** | i5-4590 / GTX 1060 6GB | 3 trang | **99.43s** | OCR/xóa chữ local, dịch qua API. Nhanh gấp **4.68×** bản CPU cũ (465s), 0 leak VRAM |
| **Windows bản Release `.zip`** | ☁️ **Có API AI** | i5-4590 / GTX 1060 6GB | 2 trang | **155.95s** | OCR/xóa chữ local, dịch qua API. 0 leak VRAM, 15 bóng *(xem lưu ý Pascal bên dưới)* |
| **Linux Native (CPU)** | 🟢 **100% Offline** | Colab CPU + `MT-2B-VI` | 2 trang | **26s** (`13s/trang`) | Không API, không mạng. Bộ ONNX gọn (không Baberu), có polygon bóng + `llama-server` |
| **Android `v11` (API)** | ☁️ **Có API AI** | **Nubia Neo 2 5G** *(máy giá rẻ, 8 nhân, **không NPU**, `Auto 7`)* | 2 trang | **99.1s** | OCR/xóa chữ local, dịch qua API. Nhanh gấp **3.2×** bản cũ (~300s); xóa chữ **221s → 17.4s** (**12.7×**) |
| **Android `v11` (Offline)** | 🟢 **100% Offline** | **Nubia Neo 2 5G** *(máy giá rẻ, 8 nhân, **không NPU**, `Auto 7`)* | 2 trang | **~4m 22s** | Không API, không mạng: OCR ~48s, xóa chữ ~20s, nạp `MT-2B-VI` 6.5s, dịch 15 bóng ~161s, render ~27s |

> Máy test Android là **Nubia Neo 2 5G** (budget phone, không có NPU) — tức là điện thoại tầm trung/cận cao cấp trở lên sẽ còn chạy nhanh hơn nữa.

> **Lưu ý nhỏ trên GTX 1060 (Pascal):** Mấy crop nhỏ xíu ném vào LaMa CUDA trên đời Pascal hay khiến cuDNN compile lại kernel nên bản zip 2 trang mất `155.95s` thay vì dưới `80s`. Còn trên CPU và Android thì y chang code đó chạy **nhanh gấp 12.7×**. Sẽ vá fix crop cố định cho Pascal ở `v0.3.1`.

---

## 🔗 Model phụ & ghi công

| Gói | Link HuggingFace | Ghi chú / License |
| :--- | :--- | :--- |
| **Fukidashi-Gemma4-E4B-VI** | [Yuukitake/Fukidashi-Gemma4-E4B-VI](https://huggingface.co/Yuukitake/Fukidashi-Gemma4-E4B-VI) (4.94 GiB) | `apache-2.0` · Fine-tune từ `llmfan46/gemma-4-E4B-it-ultra-uncensored-heretic` (`val 0.8820`) |
| **Fukidashi-Gemma4-E2B-VI** | [Yuukitake/Fukidashi-Gemma4-E2B-VI](https://huggingface.co/Yuukitake/Fukidashi-Gemma4-E2B-VI) (3.18 GiB) | `apache-2.0` · Fine-tune từ `llmfan46/gemma-4-E2B-it-ultra-uncensored-heretic` (`val 1.0318`) |
| **Fukidashi-MT-2B-VI** | [Yuukitake/Fukidashi-MT-2B-VI](https://huggingface.co/Yuukitake/Fukidashi-MT-2B-VI) (1.81 GB) | `plamo-community-license` (phi thương mại, OSS); xem `NOTICE.txt` đi kèm |
| **Fukidashi-Bubble-Seg-ONNX** | [Yuukitake/Fukidashi-Bubble-Seg-ONNX](https://huggingface.co/Yuukitake/Fukidashi-Bubble-Seg-ONNX) (41.7 MB) | `license: other` · Credit: `mayocream/koharu-yolo26s` & `ShadowB/Manga109-panel-balloon-text-yolov26-segmentation` |
| **Intern-Decision-0.8B / 2B** | `bombdefuser-124/Intern-Decision-0.8B-GGUF` & `2B-GGUF` | Model soi lỗi ảnh tùy chọn (`Q8_0` + `mmproj`) |

- **License mã nguồn:** [Apache-2.0](LICENSE)
- **Gốc tiền xử lý & model vision:** [Comic Translate](https://github.com/ogkalu2/comic-translate) (Apache-2.0)
- **Font đi kèm:** *Patrick Hand*, *Comic Neue*, *Noto Sans Symbols 2* (SIL OFL 1.1 — đủ dấu tiếng Việt)

---

<div align="center">
  <i>Muốn đọc tài liệu kỹ thuật đầy đủ (MCP config cho Cline/OpenCode, sơ đồ hệ thống, biến môi trường, tự build từ source, cấu trúc thư mục <code>models/</code>)?</i><br/><br/>
  <a href="README.en.md"><b>➡️ Mở README.en.md (English · for nerds)</b></a>
</div>
