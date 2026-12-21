# Mimari Genel Bakış

OmniConvert, sıfır harici zorunlulukla çalışan ve sistemdeki isteğe bağlı araçlardan akıllıca yararlanan katmanlı bir Rust uygulamasıdır.

## Klasör Katmanları

- **`src/core/`**
  - `types.rs`: Format enum'ları, dönüşüm seçenekleri, yapılandırma, sayfa aralığı ve çakışma çözümü yardımcıları.
  - `config.rs`: Hazır dönüşüm şablonları (`PRESETS`) ve `%APPDATA%\OmniConvert` JSON kalıcılığı.
  - `router.rs`: Kaynak/hedef format ve sistem motorlarına göre en uygun dönüştürücü yolunu seçen ana yönlendirici.
  - `watcher.rs`: Dosya boyutu kararlılık kontrolüyle klasör izleyici.
  - `context_menu.rs`: Yönetici izni gerektirmeyen `HKCU` Windows sağ tık menüsü.
- **`src/converters/`**
  - `pdf_to_pptx.rs`: 3 modlu PDF → PPTX motoru (`ImageExact`, `HybridWithNotes`, `EditableText`).
  - `pdf_tools.rs`: `lopdf` tabanlı saf Rust PDF birleştirme, bölme, döndürme, sıkıştırma ve görselden PDF üretimi.
  - `ooxml_reader.rs` / `ooxml_writer.rs`: Saf Rust OOXML okuma ve PowerPoint 365 uyumlu `.pptx`, `.docx`, `.xlsx` yazıcıları.
  - `image_ops.rs`: Yeniden boyutlandırma, döndürme, gri tonlama ve kalite ayarlı görsel dönüşümleri.
  - `data_formats.rs`: Türkçe kodlama duyarlı (UTF-8 / Windows-1254) CSV, TSV, JSON, YAML, TOML, XML, MD, HTML, TXT, RTF dönüştürücüleri.
- **`src/engines/`**
  - `detect.rs`: Kurulu tüm motorların (Office, PyMuPDF, WinRT, Edge/Chrome, LibreOffice, Pandoc, Poppler) otomatik tespiti.
  - `office_com.rs`: Mutex korumalı Microsoft Office COM köprüsü ve Windows WinRT PDF render yedeği.
  - `external.rs`: Edge/Chrome headless, LibreOffice, Pandoc ve `pdftoppm` adaptörleri.
- **`src/ui/`**
  - `gui.rs`: `eframe`/`egui` tabanlı modern masaüstü arayüzü.
  - `cli.rs`: `clap` tabanlı komut satırı arayüzü.

## Akıllı Yönlendirme Akışı

```mermaid
flowchart TD
    A["Kullanıcı Dosyası (GUI / CLI / İzleyici)"] --> B["router::convert_file"]
    B --> C{"Format Çifti & Algılanan Motorlar"}
    C -->|PDF → PPTX| D["PyMuPDF → WinRT / Poppler → Saf Rust Metin"]
    C -->|Office ↔ PDF| E["Office COM → LibreOffice → Saf Rust"]
    C -->|MD / HTML / SVG → PDF| F["Edge / Chrome Headless → LibreOffice"]
    C -->|Veri & Görsel| G["Saf Rust Motoru"]
    D & E & F & G --> H["Çıktı Dosyası + Geçmiş Kaydı"]
```
