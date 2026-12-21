# Değişiklik Günlüğü (Changelog)

Bu proje [Semantic Versioning](https://semver.org/lang/tr/) ve [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/) kurallarını takip eder.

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
