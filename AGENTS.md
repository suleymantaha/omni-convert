# OmniConvert — Proje Anayasası ve Kalıcı Mühendislik Hafızası

Bu dosya, `C:\Users\baba\omni-convert` deposunda çalışan tüm ajanlar için **tek doğruluk kaynağı ve kalıcı proje hafızasıdır**. Aynı hatalara tekrar düşmemek ve doğrulanmış çözümleri korumak için her değişiklik öncesi dikkate alınır.

---

## 1. Proje Özeti ve Mimari
- **Repo:** `https://github.com/suleymantaha/omni-convert` (MIT, Public, Rust 2021, GUI `eframe/egui` + CLI `clap` + Dahili Mobil PWA `tiny_http`).
- **Tek Binary İlkesi:** Tüm GUI, CLI ve Mobil Web/PWA sunucusu tek `omni-convert.exe` içinde derlenir.
- **Katman Yapısı:**
  - `src/core/`: `types.rs` (formatlar, config, doğrulayıcılar), `router.rs` (akıllı motor yönlendirme), `config.rs` (JSON ayar/geçmiş, UTF-8 BOM korumalı), `sys.rs` (Win32 `ShellExecuteW`, `ChildGuard`, `kill_all_children`, `set_keep_awake`), `watcher.rs`, `context_menu.rs`.
  - `src/converters/`: `pdf_to_pptx.rs`, `ooxml_writer.rs`, `ooxml_reader.rs`, `pdf_tools.rs`, `data_formats.rs`, `image_ops.rs`, `table_extract.rs`.
  - `src/engines/`: `detect.rs` (14 motor algılama), `office_com.rs` (Word/Excel/PowerPoint COM + WinRT PDF), `external.rs` (LibreOffice, Pandoc, Edge Headless, Poppler), `ocr.rs` (Windows WinRT OCR), `vlm.rs` (Ollama `qwen3-vl:8b`), `installer.rs` (isteğe bağlı motor otomatik kurucu).
  - `src/server/`: `mod.rs` (HTTP/API/Auth/shutdown/rotate-token), `jobs.rs` (tek sıralı kuyruk, akıllı uyanık tutma, ZIP paketleme, 24s TTL), `tailscale.rs` (Tailscale/LAN algılama, QR), `http_parse.rs`, `tray.rs` (penceresiz Win32 sistem tepsisi servisi + tekil örnek kilidi), `daemon_client.rs` (GUI ↔ arka plan servisi TCP istemcisi), `mobile_ui.html` (dosya-öncelikli PWA).
  - `src/ui/`: `gui.rs`, `mobile_tab.rs`, `cli.rs`.

---

## 2. 14 Dönüşüm Motoru ve Doğrulanmış Görev Dağılımı
| Motor | Görev | Kritik Not |
|---|---|---|
| **Saf Rust Motoru** | OOXML (DOCX/XLSX/PPTX), PDF (lopdf), Görsel, CSV/TSV/JSON/YAML/TOML/XML/MD/HTML/RTF | Sıfır dış bağımlılık, her zaman aktif |
| **PyMuPDF + Saf Rust OOXML** | `PDF → PPTX` (3 mod: `ImageExact`, `HybridWithNotes`, `EditableText`), `PDF → PNG/JPG` | Birincil PDF render ve blok çıkarım motoru |
| **Microsoft Word COM** | `DOCX/DOC/RTF/ODT ↔ PDF/HTML/DOCX` | HTML export'ta `WebOptions.Encoding = 65001` + Win-1254 fallback |
| **Microsoft Excel COM** | `XLSX/XLSM/XLSB/XLS/ODS → PDF/XLSX` | `$spawnedPid` sonlandırması GC öncesi (`~2s`, 62s hang yok) |
| **Microsoft PowerPoint COM** | `PPTX/PPT/PPSX/ODP → PDF/PNG` | Slayt görsel/PDF export |
| **Edge / Chrome Headless** | `HTML/MD → PDF` | Orijinal dosya adıyla geçici HTML + `<title>` enjeksiyonu |
| **Windows WinRT PDF** | Yedek PDF → PNG render | PyMuPDF/Poppler yoksa devreye girer |
| **Windows Yerel OCR** | Çevrimdışı görsel & taranmış PDF metin çıkarımı (`tr`, `en-US`) | Sıfır internet, ~0.5s |
| **LibreOffice Headless** | `ODT/ODS/ODP`, `PDF → ODT/DOC` köprüsü | Office COM yoksa veya ODF formatlarında |
| **Pandoc** | `MD/HTML/RTF ↔ DOCX/ODT` | Yapısal belge dönüşümü |
| **Poppler (`pdftoppm`)** | Yedek yüksek DPI PDF render | PyMuPDF yoksa devreye girer |
| **Ollama VLM (`qwen3-vl:8b`)** | İsteğe bağlı yerel AI (fiş/el yazısı/tablo → Excel/CSV/Word/MD/JSON) | İş bitince VRAM otomatik boşaltılır |
| **FFmpeg / ImageMagick** | Algılanır ve kurulum yöneticisinde desteklenir | Gelecek medya/ileri görsel rotaları için hazır |

---

## 3. Kesin Kurallar ve Tekrarlanmaması Gereken Tuzaklar (Verified Fixes)

1. **`PDF → PPTX (EditableText)` Altın Kuralları (`pdf_to_pptx.rs`, `ooxml_writer.rs`):**
   - **ASLA metinsiz arka plan olmadan çalıştırma:** Görsel, bayrak, kurum logosu ve vektör diyagramların kaybolmaması için `PyMuPDF` ile metinler okunduktan sonra tek `page.add_redact_annot(page.rect, fill=False)` + `page.apply_redactions(images=PDF_REDACT_IMAGE_NONE, graphics=PDF_REDACT_LINE_ART_NONE)` uygulanıp metinsiz `150 DPI` JPEG (`jpg_quality=90`) arka plan üretilir (`editable_include_background = true` varsayılan).
   - **Mobil VLM varsayılanı:** Görsel → `XLSX/CSV/JSON` için `vlm_recommended = true`; Görsel → `DOCX/TXT/MD` için varsayılan hızlı Windows Yerel OCR (~0.5s), VLM isteğe bağlı.
   - **Seçici PDF OCR (`extract_pdf_text_smart`):** Metin tabanlı büyük PDF'lerde yalnızca `< 20` karakterli sayfa numaraları `ocr_page_spec` olarak render edilir; asla tüm PDF render edilmez.
   - **ASLA PyMuPDF ham bloklarını doğrudan tek kutu yapma:** Yan yana duran diyagram/sütun başlıklarını tek kutuya yığar. Satır-temelli `group_lines_into_boxes` yalnızca yatay çakışması olan, sol hizası ve font/rengi uyumlu dikey paragraf satırlarını birleştirir.
   - **Sıfır kelime kırılması / üst üste binme:** `bodyPr` iç boşlukları `lIns="0" rIns="0" tIns="0" bIns="0"`, kutu genişliği `+%14` (en az `+16 pt`) güvenli marj, tek satır kısa etiketlerde `wrap="none"`, `<a:noAutofit/>` ve satır içi `<a:r>` run stilleri (`bold`/`italic`/`color`) korunur.
   - **Font normalizasyonu:** `ABCDEE+Arial-BoldMT` / `Helvetica` → `Arial`, `TimesNewRomanPSMT` → `Times New Roman`.

2. **Ollama `qwen3-vl:8b` Thinking-Loop & JSON Şeması (`src/engines/vlm.rs`, `router.rs`):**
   - Varsayılan `qwen3-vl:8b` thinking modelidir; `"think": false` veya `/no_think` yok sayar. Çözüm: `/api/show` ile thinking tespiti + `{"role": "assistant", "content": "<think>\n</think>\n"}` prefill (`~80s → ~2–4s`).
   - Ollama `"format": "json"` dilbilgisi üst düzeyde nesne (`{...}`) zorlar; tablo çıkarımında `{"rows": [...]}` istenir ve `unwrap_single_array` ile açılır.

3. **Türkçe CSV / Excel Uyumluluğu (`src/converters/data_formats.rs`):**
   - Tüm CSV/TSV çıktıları `EF BB BF` UTF-8 BOM ile yazılır (Windows Excel'de Türkçe karakterler bozulmaz).
   - `read_text_smart` UTF-16 LE/BE + UTF-8 + Windows-1254 destekler; `detect_csv_delimiter` ilk 10 satıra bakar; `serde_json` `preserve_order` ile sütun sırası korunur.

4. **Office COM Kararlılık Kuralları (`src/engines/office_com.rs`):**
   - **Excel COM:** `EnableEvents=false`, `AskToUpdateLinks=false`, `CheckCompatibility=false` ve `$spawnedPid` sonlandırması `ReleaseComObject` + `[GC]::WaitForPendingFinalizers()` **öncesinde** yapılır (62 sn GC donmasını 2 sn'ye indirir).
   - **Word COM → HTML:** `$doc.WebOptions.Encoding = 65001` + Rust tarafında `Windows-1254 → UTF-8` decode ve `charset=utf-8` normalizasyonu.

5. **Windows Süreç & Dosya Açma Kuralları (`src/core/sys.rs`, `src/ui/gui.rs`):**
   - Windows'ta `open::that()` kullanılmaz (bloklayan PowerShell açar ve çoklu "Birlikte aç" spam'i yapar); doğrudan Win32 `ShellExecuteW` + klasörlerde `explorer.exe` + `open_after_batch` kullanılır.
   - Tüm dış alt süreçler `ChildGuard` / `run_command_output` ile izlenir; `OmniApp::on_exit` içinde `save_config`, `mobile.stop_server()`, `kill_all_children()`, `unload_model_fast` çalıştırılır.

6. **Tailscale Mobil PWA & Hafif Arka Plan Tepsi Servisi (`src/server/`, `src/ui/mobile_tab.rs`, `v1.5.0`):**
   - Varsayılan bind modu `TailscaleOnly` (PC Tailscale IP: `100.86.246.98`, Port `8787`, Windows Firewall kuralı `OmniConvert Mobil` TCP Inbound Allow).
   - **Ayrık Hafif Arka Plan (`omni-convert serve --tray`):** Penceresiz Win32 sistem tepsisi (~3.7 MB özel RAM, %0 CPU, 0 GPU), `Local\OmniConvertMobileTray` tekil örnek kilidi, `HKCU\...\Run\OmniConvertTray` Windows başlangıç kaydı.
   - **Sıfır Port Çakışmalı GUI:** Masaüstü GUI açıldığında `daemon_client.rs` ile çalışan tepsi servisini algılar ve ona bağlanır; pencere kapanınca yalnızca GUI kapanır, tepsi servisi çalışmaya devam eder.
   - **Akıllı Güç Yönetimi:** `keep_awake = false` olsa bile kuyrukta aktif iş varken uyku geçici olarak engellenir, iş bitince serbest bırakılır.
   - İş akışı dosya-önceliklidir: önce dosya/kamera seçimi → `GET /api/targets?exts=...` ile yalnızca geçerli hedefler → tek sıralı asenkron kuyruk → 24s TTL temizlik.
   - `config.json` okunurken UTF-8 BOM temizlenir (`load_config`); PowerShell'den JSON yazarken daima BOM'suz UTF-8 (`[System.Text.UTF8Encoding]::new($false)`) kullanılır.

7. **Derleme & Yayınlama (Windows):**
   - PowerShell PATH öneki: `C:\Users\baba\.cargo\bin` ve WinLibs `mingw64\bin` (`windres` için).
   - GitHub Actions billing kilidi nedeniyle paketleme yerel `scripts\build-release.ps1` + `gh release create` ile yapılır.
   - Her kod değişikliği sonrası `cargo test` + `cargo build --release` + `.cargo\bin\omni-convert.exe` senkronizasyonu zorunludur.
