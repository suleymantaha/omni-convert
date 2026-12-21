# Değişiklik Günlüğü (Changelog)

Bu proje [Semantic Versioning](https://semver.org/lang/tr/) ve [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/) kurallarını takip eder.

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
