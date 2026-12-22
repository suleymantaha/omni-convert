<div align="center">

<img src="assets/icon.png" alt="OmniConvert Logo" width="116" />

# OmniConvert

**Hızlı, açık kaynak, çevrimdışı ve Türkçe arayüzlü Ofis · PDF · Görsel · Veri Dönüştürücü**

Tek bir taşınabilir Windows `.exe` dosyası — kurulum gerektirmez, dosyalarınızı hiçbir sunucuya yüklemez.

[![GitHub Release](https://img.shields.io/github/v/release/suleymantaha/omni-convert?style=for-the-badge&color=2563eb&label=Sürüm)](https://github.com/suleymantaha/omni-convert/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/suleymantaha/omni-convert/total?style=for-the-badge&color=0ea5e9&label=İndirme)](https://github.com/suleymantaha/omni-convert/releases)
[![License: MIT](https://img.shields.io/badge/Lisans-MIT-10b981?style=for-the-badge)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-2021-f97316?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078d4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/suleymantaha/omni-convert/releases/latest)
[![Stars](https://img.shields.io/github/stars/suleymantaha/omni-convert?style=for-the-badge&color=eab308&label=Yıldız)](https://github.com/suleymantaha/omni-convert/stargazers)

[**Hemen İndir (.exe)**](https://github.com/suleymantaha/omni-convert/releases/latest) •
[**Özellikler**](#-özellikler) •
[**Format Matrisi**](#-desteklenen-dönüşümler) •
[**CLI Kullanımı**](#-komut-satırı-cli) •
[**Kaynak Koddan Derle**](#-kaynak-koddan-derleme) •
[**Katkıda Bulun**](#-destek-ol-ve-katkıda-bulun)

</div>

---

<p align="center">
  <img src="docs/screenshots/home-dark.png" alt="OmniConvert Koyu Tema Arayüzü" width="90%" />
</p>

---

## ✨ Neden OmniConvert?

- **%100 Yerel ve Gizli:** Dosyalarınız bilgisayarınızdan dışarı çıkmaz; bulut yükleme, üyelik, reklam veya dosya boyutu sınırı yoktur.
- **Çevrimdışı Türkçe OCR + İsteğe Bağlı Yerel AI (`Qwen3-VL-8B`):** Windows 10/11 yerleşik OCR motoru sıfır kurulumla çalışır; 12 GB VRAM'li kartı olanlar **Ayarlar → Yerel AI / VLM** bölümünden Ollama tabanlı **`qwen3-vl:8b`** modelini isteğe bağlı açıp fatura JSON çıkarma, özetleme ve özel istemler kullanabilir (iş bitince VRAM otomatik boşaltılır).
- **Akıllı Tablo Algılama:** PDF ve görsellerdeki sütunları (`|`, sekme, `;`, çoklu boşluk) otomatik tanıyıp gerçek Excel sütunlarına ayırır.
- **Tek Dosya, Kurulumsuz Çalışma:** `.exe` dosyasını indirip çift tıklamanız yeterlidir. Siyah CMD penceresi açılmaz.
- **Akıllı Motor Yönlendirme:** Sistemde kurulu araçları (Microsoft Office, Python + PyMuPDF, Edge/Chrome, LibreOffice, Pandoc, Poppler) otomatik algılar; yoksa **Saf Rust çekirdeği** ile çevrimdışı çalışmaya devam eder.
- **Hem GUI Hem CLI:** Günlük kullanım için modern sürükle-bırak arayüz, otomasyon için tam donanımlı komut satırı.
- **PowerPoint Uyumlu PDF → PPTX:** 3 farklı mod — *Hibrit + Konuşmacı Notları*, *Birebir Görsel* ve *Düzenlenebilir Metin Kutulu*.

---

## 🚀 İndirme ve Kurulum

### Seçenek 1 — Tek Tıkla Taşınabilir EXE (Önerilen)
1. [**Releases (Sürümler)**](https://github.com/suleymantaha/omni-convert/releases/latest) sayfasına gidin.
2. **`OmniConvert-v1.3.3-windows-x64.exe`** dosyasını indirin.
3. Çift tıklayarak doğrudan çalıştırın! *(İsteğe bağlı olarak Windows masaüstü kısayolu ve sağ tık menüsünü uygulama içindeki **Ayarlar & Motorlar** sekmesinden ekleyebilirsiniz.)*

### Seçenek 2 — PowerShell ile Hızlı Kurulum
```powershell
irm https://raw.githubusercontent.com/suleymantaha/omni-convert/main/scripts/install-windows.ps1 | iex
```
> Bu betik son sürümü `%LOCALAPPDATA%\OmniConvert` klasörüne indirir, masaüstü kısayolu oluşturur ve `omni-convert` komutunu kullanıcı `PATH` değişkenine ekler. (Yönetici izni istemez.)

> [!NOTE]
> **Windows SmartScreen uyarısı:** Uygulama açık kaynaklı ve kod imzasız olduğu için ilk çalıştırmada Windows "Ek bilgi → Yine de çalıştır" seçeneğini gösterebilir. İndirdiğiniz dosyanın bütünlüğünü release sayfasındaki `SHA256SUMS.txt` ile doğrulayabilirsiniz.

---

## 🧩 Özellikler

- **Modern Arayüz (GUI):** Koyu/açık tema, sürükle-bırak alanı, hızlı hazır ayarlar (preset), gelişmiş ayarlar paneli ve durum kartları.
- **Akıllı PDF → PPTX Dönüşümü:**
  - `Hibrit + Notlar`: Slayt görünümünü yüksek DPI görsel olarak korur, sayfa metnini konuşmacı notlarına gömer.
  - `Birebir Görsel`: Tasarım ve tipografiyi piksel düzeyinde korur.
  - `Düzenlenebilir Metin`: PowerPoint içinde doğrudan düzenlenebilir metin kutuları üretir.
- **PDF Araç Kutusu:** Birleştirme, sayfa aralığına göre bölme (`1-3, 5, 8-`), döndürme (`90°/180°/270°`), sıkıştırma, görsellerden tek PDF üretme ve meta veri/bilgi görüntüleme.
- **Klasör İzleyici:** Seçtiğiniz klasöre bırakılan yeni dosyaları arka planda otomatik dönüştürür.
- **Geçmiş Kaydı:** Tüm dönüşümlerin tarih, süre, motor ve durum geçmişini saklar (`%APPDATA%\OmniConvert\history.json`).
- **Windows Sağ Tık Menüsü:** Dosyalara sağ tıklayıp doğrudan dönüştürme (`HKCU`, yönetici izni gerektirmez).

---

## 🔄 Desteklenen Dönüşümler

| Kaynak Formatlar | Hedef Formatlar |
| --- | --- |
| **PDF** | PPTX (3 mod), DOCX, RTF, XLSX, CSV, TSV, PNG, JPG, WebP, BMP, TIFF, TXT, MD, HTML, JSON |
| **Word** (`DOCX`, `DOC`, `RTF`, `ODT`) | PDF, DOCX, DOC, RTF, ODT, HTML, MD, TXT, PPTX, PNG, JSON |
| **PowerPoint** (`PPTX`, `PPT`, `PPSX`, `ODP`) | PDF, PPTX, PPT, PPSX, ODP, PNG, JPG, RTF, MD, HTML, TXT, JSON |
| **Excel** (`XLSX`, `XLSM`, `XLSB`, `XLS`, `ODS`) | PDF, XLSX, XLSM, XLS, ODS, CSV, TSV, JSON, YAML, TOML, XML, HTML, MD, TXT, DOCX |
| **Görseller** (`PNG`, `JPG`, `WebP`, `BMP`, `TIFF`, `GIF`, `ICO`) | Birbirine (boyut, döndürme, gri tonlama, kalite), PDF, PPTX + **OCR ile `TXT`, `MD`, `DOCX`, `XLSX`, `HTML`, `JSON`** |
| **SVG** | PDF, PNG, JPG, HTML, TXT |
| **Markdown / HTML / TXT** | PDF, DOCX, PPTX, HTML, MD, RTF, TXT |
| **Veri** (`CSV`, `TSV`, `JSON`, `YAML`, `TOML`, `XML`) | Birbirine, XLSX, HTML, MD, PDF, DOCX |

---

## ⚡ Akıllı Motor Mimarisi

| Motor | Rol | Gereksinim |
| --- | --- | --- |
| **Saf Rust Çekirdeği** | OOXML, PDF araçları, görsel işleme, veri dönüşümleri | Hiçbir şey (yerleşik) |
| **Microsoft Office COM** | Birebir Word / Excel / PowerPoint → PDF ve PDF → DOCX | Office kuruluysa otomatik |
| **PyMuPDF / WinRT PDF** | Yüksek DPI PDF → görsel ve akıllı PDF → PPTX | WinRT yerleşik; PyMuPDF isteğe bağlı |
| **Edge / Chrome Headless** | Markdown, HTML ve SVG → temiz PDF | Windows 10/11'de yerleşik |
| **LibreOffice / Pandoc / Poppler** | Ek dönüşüm motorları ve yedekler | Kuruluysa otomatik algılanır |

Detaylı mimari şema için [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) dosyasına bakabilirsiniz.

---

## 💻 Komut Satırı (CLI)

Aynı `.exe` dosyası argümanlarla çağrıldığında tam donanımlı bir CLI aracı olarak çalışır:

```powershell
# Kurulu motorları listele
omni-convert engines

# PDF -> PPTX (Hibrit + Konuşmacı Notları, 200 DPI)
omni-convert convert "sunum.pdf" --to pptx --pptx-mode hybrid --dpi 200

# PDF -> PPTX (Düzenlenebilir metin kutuları)
omni-convert convert "sunum.pdf" --to pptx --pptx-mode editable

# Office -> PDF
omni-convert convert "rapor.docx" --to pdf

# Klasörü alt klasörleriyle toplu dönüştür
omni-convert batch "C:\Belgeler" --to pdf -r

# PDF araçları
omni-convert merge-pdf a.pdf b.pdf -o birlesik.pdf
omni-convert split-pdf a.pdf --pages "1-3,5" -o secili.pdf
omni-convert rotate-pdf a.pdf --deg 90 -o donmus.pdf
omni-convert compress-pdf a.pdf -o kucuk.pdf
omni-convert images-to-pdf g1.png g2.jpg -o album.pdf
omni-convert info a.pdf

# Opsiyonel motor kurulumu ve Yerel AI / VLM
omni-convert install list
omni-convert install pandoc
omni-convert vlm status
omni-convert convert "fatura.png" --to json --vlm
```

Tüm parametreler ve örnekler için [`docs/USAGE.md`](docs/USAGE.md) belgesine göz atın.

---

## 📁 Proje Klasör Yapısı

```text
omni-convert/
├── .github/                  # CI/Release iş akışları, Issue & PR şablonları, Dependabot
├── assets/                   # Uygulama ikonları (.ico, .png, .rc)
├── docs/                     # Mimari, detaylı kullanım ve ekran görüntüleri
├── scripts/                  # Windows kurulum ve sürüm derleme betikleri
├── src/
│   ├── core/                 # Tipler, ayarlar, geçmiş, yönlendirici, izleyici, sağ tık
│   ├── converters/           # PDF, OOXML, görsel ve veri dönüştürücüleri
│   ├── engines/              # Motor algılama, Office COM ve dış araç köprüleri
│   ├── ui/                   # Masaüstü arayüzü (egui) ve CLI (clap)
│   ├── lib.rs
│   └── main.rs
├── build.rs                  # Windows .exe ikon gömme betiği
├── Cargo.toml
└── LICENSE                   # MIT Lisansı
```

---

## 🛠 Kaynak Koddan Derleme

Gereksinimler: **Rust 1.80+** (`x86_64-pc-windows-gnu` veya `x86_64-pc-windows-msvc`). GNU hedefinde ikon gömme için `windres` (MinGW-w64) otomatik kullanılır.

```powershell
git clone https://github.com/suleymantaha/omni-convert.git
cd omni-convert

# Testleri çalıştır
cargo test

# Release derlemesi
cargo build --release
```

Çıktı dosyası: `target\release\omni-convert.exe`

---

## 🗺 Yol Haritası

- [x] **OCR desteği** (taranmış PDF ve görseller → çevrimdışı Türkçe OCR)
- [x] **Akıllı tablo sütun algılama** (`PDF / Görsel OCR → XLSX / CSV`)
- [ ] Çok dilli arayüz (Türkçe / İngilizce geçişi)
- [ ] Ses & video dönüşüm modülü (FFmpeg entegrasyonu)
- [ ] Linux ve macOS derleme paketleri
- [ ] `winget` paket deposu kaydı

---

## 🤝 Destek Ol ve Katkıda Bulun

OmniConvert ücretsiz ve açık kaynak bir projedir. Büyümesine ve daha fazla insana ulaşmasına yardımcı olabilirsiniz:

- ⭐ **Yıldız (Star) verin:** Projeyi beğendiyseniz sağ üstten yıldız vererek destek olun.
- 🐞 **Hata bildirin:** Karşılaştığınız sorunları [Issues](https://github.com/suleymantaha/omni-convert/issues/new/choose) bölümünden paylaşın.
- 💡 **Öneri gönderin:** Eksik gördüğünüz formatları veya arayüz iyileştirmelerini önerin.
- 🔧 **Pull Request açın:** Kod, test veya dokümantasyon katkıları için [`CONTRIBUTING.md`](CONTRIBUTING.md) rehberini inceleyin.
- 📢 **Paylaşın:** İşine yarayacağını düşündüğünüz arkadaşlarınızla paylaşın.

---

## 📄 Lisans

Bu proje [MIT Lisansı](LICENSE) ile lisanslanmıştır. İstediğiniz gibi kullanabilir, değiştirebilir ve paylaşabilirsiniz.

<div align="center">
  <sub>Rust ile ❤️ geliştirildi · <b>OmniConvert</b></sub>
</div>
