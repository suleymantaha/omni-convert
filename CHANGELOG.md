# Değişiklik Günlüğü (Changelog)

Bu proje [Semantic Versioning](https://semver.org/lang/tr/) ve [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/) kurallarını takip eder.

## [1.3.2] - 2026-12-22

### Düzeltilenler
- **Türkçe CSV/TSV Excel uyumu ve sütun sırası (`src/converters/data_formats.rs`, `Cargo.toml`):**
  - `write_sheet_to_csv` çıktılarının başına **UTF-8 BOM (`EF BB BF`)** eklendi; Türkçe Windows Excel'de çift tıkla açıldığında `ç, ğ, ı, İ, ö, ş, ü` karakterleri bozulmadan görüntülenir.
  - `read_text_smart` için **UTF-16 LE/BE** BOM desteği eklendi (Türkçe Excel/ERP metin dışa aktarımları).
  - `detect_csv_delimiter` ilk 10 boş olmayan satıra bakacak şekilde güçlendirildi.
  - `serde_json` üzerinde `preserve_order` etkinleştirilerek CSV/JSON sütunlarının orijinal belge sırası korundu (`İ` harfinin alfabetik sona düşmesi düzeltildi).

## [1.3.1] - 2026-12-22

### Düzeltilenler
- **Yerel VLM (`qwen3-vl:8b`) boş yanıt ve yavaşlama düzeltmesi (`src/engines/vlm.rs`):**
  - Ollama'daki varsayılan `qwen3-vl:8b` etiketi `thinking` sürümü olduğundan üst seviye `"think": false` ayarını yok sayıp token limitini düşünmeye harcıyordu (55–82 sn sonra boş yanıt → OCR yedeği).
  - `/api/show` üzerinden `thinking` yeteneği algılanıp `assistant` prefill (`<think>\n</think>\n`) gönderilerek yanıt süresi **~2–4,7 saniyeye** indirildi ve el yazısı / buruşuk fiş çıkarımları eksiksiz hale getirildi.
  - Güvenlik ağı olarak `strip_thinking_tags` temizleyicisi ve birim testi eklendi.

## [1.3.0] - 2026-12-21

### Eklenenler
- **Tek Tıkla Opsiyonel Motor Kurulum Sistemi (`src/engines/installer.rs`):**
  - **Ayarlar & Motorlar** sekmesinde her eksik opsiyonel motorun yanında **`Kur`** / **`Başlat`** / **`Ayarları Aç`** düğmesi ve üstte toplu **`Eksikleri Kur`** düğmesi eklendi.
  - Arka planda `winget` ile sessiz kurulum, canlı ilerleme göstergesi ve kurulum bitince otomatik yeniden tarama.
  - **CLI desteği:** `omni-convert install list | all | <libreoffice|pandoc|ffmpeg|imagemagick|poppler|ollama|vlm_model|ocr>`.
  - **Yerel AI / VLM kartı:** `Ollama Kur` ve `Modeli İndir` düğmeleri eklendi.
- **WinGet Dinamik Motor Algılama (`src/engines/detect.rs`):** Yeni kurulan araçlar (`Pandoc`, `Poppler`, `ImageMagick`, `FFmpeg`, `LibreOffice`, `Ollama`) uygulama/bilgisayar yeniden başlatılmadan anında `Aktif` olarak algılanır.

### Düzeltilenler
- **GUI'de `Windows Yerel OCR` "OCR dil paketi yok" hatası:** Konsolsuz GUI modunda PowerShell alt süreçlerine açık `Stdio::null()` stdin verildi (`src/engines/ocr.rs`, `src/engines/office_com.rs`); artık GUI ve CLI aynı anda **`en-US, tr`** OCR dillerini güvenle algılar.

## [1.2.0] - 2026-12-21

### Eklenenler
- **İsteğe Bağlı Yerel AI / VLM (`Qwen3-VL-8B` / Ollama — `src/engines/vlm.rs`):**
  - Sıfır ek bağımlılık (saf Rust `std::net::TcpStream` HTTP istemcisi — `.exe` boyutu şişmez).
  - **Varsayılan olarak kapalıdır**; **Ayarlar & Motorlar → Yerel AI / VLM** kartından isteğe bağlı etkinleştirilir.
  - Sadece OCR değil: **yapılandırılmış fatura/belge JSON çıkarma**, **akıllı tablo (`XLSX`/`CSV`)**, **Markdown/DOCX düzen koruma**, **özetleme ve özel istem (`custom_prompt`)** desteği.
  - **Otomatik VRAM boşaltma (`keep_alive: 0` + `VlmUnloadGuard`):** Her işlem bittiğinde (hata durumunda bile!) model ekran kartından hemen boşaltılır; ayrıca manuel **"VRAM'i Boşalt"** düğmesi ve `omni-convert vlm unload` komutu eklendi.
  - **Otomatik güvenli yedek:** Ollama kapalıysa veya erişilemiyorsa isteğe bağlı olarak yerleşik **Windows WinRT OCR** motoruna düşer.
  - **CLI desteği:** `--vlm`, `--vlm-model`, `--vlm-endpoint`, `--vlm-prompt`, `--vlm-keep-loaded` bayrakları ve `omni-convert vlm status|unload` alt komutu.

## [1.1.1] - 2026-12-21

### Güvenlik ve Bağımlılık Güncellemeleri
- **`zip`:** `2.2.0` → **`9.10.0`** (tüm 4 Dependabot uyarısı kapatıldı — 1 kritik, 2 yüksek, 1 orta; `Cargo.lock` içinde tek `zip 9.x` kaldı).
- **`lopdf`:** `0.34.0` → **`0.48.0`** (derin iç içe PDF nesnelerinde `stack overflow` güvenlik uyarısı kapatıldı).
- **`calamine`:** `0.26.1` → **`0.40.0`** (`zip 9.x` tam uyumu).
- **`rust_xlsxwriter`:** `0.79.4` → **`0.107.0`** (`zip 9.x` tam uyumu).

## [1.1.0] - 2026-12-21

### Eklenenler
- **Çevrimdışı Windows Yerel OCR (`src/engines/ocr.rs`):** Sıfır indirme, sıfır bulut yüklemesi! Windows 10/11 yerleşik `Windows.Media.Ocr.OcrEngine` (Türkçe `tr` + `en-US` otomatik algılama) ile:
  - Görsel (`PNG/JPG/WebP/BMP/TIFF/GIF/ICO`) → **`TXT`, `MD`, `HTML`, `DOCX`, `RTF`, `JSON`, `XLSX`, `CSV`, `TSV`** doğrudan metin okuma ve dönüştürme.
  - **Taranmış PDF otomatik OCR:** Metni boş/çok az olan sayfaları otomatik algılayıp çevrimdışı Türkçe OCR ile okur (`PDF → PPTX` konuşmacı notları dahil!).
  - Yeni hazır ayar (preset): **`Görsel → Metin (Türkçe OCR)`**.
  - Kenar çubuğu ve **Ayarlar & Motorlar** sekmesinde canlı **`Yerel Türkçe OCR`** durum göstergesi.
- **Akıllı Tablo ve Başlık Ayrıştırıcı (`src/converters/table_extract.rs`):**
  - `PDF / Görsel OCR → XLSX / CSV / TSV` dönüşümlerinde `|`, `\t`, `;` ve çoklu boşlukla (`2+ space`) hizalanmış tablo sütunlarını otomatik algılar ve gerçek Excel sütunlarına ayırır.
  - `PDF / Görsel OCR → DOCX / MD / HTML` çıktılarında numaralı başlıklar, büyük harfli başlıklar ve madde işaretleri (`•` → `-`) otomatik yapılandırılır.

## [1.0.1] - 2026-12-21

### Düzeltilenler
- **`PDF → DOCX` donma hatası:** Microsoft Word 365 headless PDF açılışında gizli onay penceresinde askıda kalabiliyordu; artık doğrudan LibreOffice veya hızlı **PyMuPDF / Saf Rust DOCX** motoru kullanılır (`OfficeCom` modu açıkça seçilirse 20 sn zaman aşımı + süreç temizliği uygulanır).
- **Arka plan `WINWORD.EXE` sızıntısı:** Office COM betikleri başlatılan Word/Excel/PowerPoint PID'lerini takip edip işlem bitiminde ve zaman aşımında (`taskkill /T /F`) eksiksiz kapatır.
- **`DOCX / ODT → TXT` Türkçe karakter bozulması:** Saf Rust UTF-8 okuyucu kullanılır; Word COM TXT çıktısı gerekiyorsa Windows-1254 → UTF-8 dönüşümü otomatik yapılır.
- **`JSON dizisi → TOML` hatası:** Kök dizin JSON dizisi veya skaler olduğunda TOML uyumlu tabloya (`rows` / `value`) otomatik sarılır.
- **`SVG / DOCX → PNG/JPG` geçici ad sızıntısı:** Çıktı klasör ve dosya adlarında `omni_svg_<uuid>` yerine gerçek dosya adı (`şekil.png`, `rapor_sayfalar/rapor_s001.png`) korunur.
- **`RTF → TXT/MD/HTML` metin çıkarımı:** HTML soyucu yerine başlık gruplarını atlayan ve Türkçe Unicode çözen özel `strip_rtf_to_text` eklendi.
- **`PDF → PPT` ve LibreOffice yedek yolları:** Hata durumunda sahte `.ppt` dosyası bırakılmaz; LibreOffice çıktıları çakışma politikasına uygun hedef ada taşınır.

## [1.0.0] - 2026-12-21

### Eklenenler
- **Modern Masaüstü Arayüzü (GUI):** `egui` / `eframe` tabanlı koyu ve açık tema destekli, sürükle-bırak özellikli Türkçe arayüz.
- **Özel Uygulama İkonu:** `.exe`, görev çubuğu ve yan menü logosuna gömülü yüksek çözünürlüklü şeffaf ikon (`16–256 px`).
- **Konsolsuz Başlatma:** Çift tıklayarak açıldığında siyah CMD penceresini otomatik gizler; CLI kullanımında normal `stdout`/`stderr` çalışır.
- **Akıllı Motor Yönlendirme:**
  - Saf Rust motoru (çevrimdışı, sıfır bağımlılık)
  - Microsoft Office 16 COM köprüsü (Word / Excel / PowerPoint)
  - Python + PyMuPDF ve Windows WinRT PDF render desteği
  - Edge / Chrome Headless HTML→PDF
  - LibreOffice / Pandoc / Poppler otomatik algılama
- **PDF → PPTX (3 Mod):** Birebir Görsel, Hibrit + Konuşmacı Notları ve Düzenlenebilir Metin Kutulu.
- **PDF Araç Kutusu:** Birleştir, Böl (sayfa aralığı), Döndür (`90°`/`180°`/`270°`), Sıkıştır, Görsellerden Tek PDF ve Bilgi.
- **Klasör İzleyici & Geçmiş:** Yeni atılan dosyaları otomatik dönüştürme ve dönüşüm geçmişi (`%APPDATA%\OmniConvert\history.json`).
- **Windows Sağ Tık Menüsü:** Yönetici izni gerekmeden (`HKCU`) ekleme / kaldırma.
- **CLI Modu:** `convert`, `batch`, `merge-pdf`, `split-pdf`, `rotate-pdf`, `compress-pdf`, `images-to-pdf`, `info`, `engines`, `context-menu`.
- **Modüler Mimari & Açık Kaynak Altyapısı:** `core/`, `converters/`, `engines/`, `ui/` klasör yapısı, GitHub Actions CI/Release ve katkı şablonları.
