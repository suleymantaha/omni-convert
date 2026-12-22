# Değişiklik Günlüğü (Changelog)

Bu proje [Semantic Versioning](https://semver.org/lang/tr/) ve [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/) kurallarını takip eder.

## [1.5.0] - 2026-12-22

### Eklenenler
- **Hafif Arka Plan Sistem Tepsisi Servisi (`omni-convert serve --tray`, `src/server/tray.rs`):**
  - Penceresiz, GPU/egui yüklemeyen olay güdümlü Win32 sistem tepsisi arka plan modu (**~10–15 MB RAM**, **%0 CPU**).
  - Tekil örnek kilidi (`Local\OmniConvertMobileTray`), sağ tık menüsü (*OmniConvert'i Aç*, *Mobil Giriş Linkini Kopyala*, *Tarayıcıda Test Et*, *Windows Başlangıcında Başlat*, *Arka Planı Durdur ve Çık*) ve tepsi ikonuna çift tıkla anında GUI açılışı.
  - **Windows Başlangıç Desteği (`src/core/sys.rs`):** Yönetici yetkisi gerektirmeden `HKCU\...\Run` üzerinden PC açılışında sessiz otomatik başlatma.
- **Sıfır Port Çakışmalı Akıllı GUI Bağlantısı (`src/server/daemon_client.rs`, `src/ui/mobile_tab.rs`):**
  - Masaüstü GUI açıldığında çalışan arka plan servisini otomatik algılar ve ona bağlanır; pencere (`X`) kapatıldığında yalnızca GUI kapanır (RAM/GPU serbest kalır), arka plan servisi telefondan gelecek işler için çalışmaya devam eder.
  - Uzaktan yönetim uç noktaları eklendi (`POST /api/shutdown`, `POST /api/rotate-token`, `GET /api/status` içinde `mode` alanı).
- **Akıllı Güç Yönetimi (`src/server/jobs.rs`):** Sürekli uyanık tutma kapalıyken bile telefondan iş geldiğinde dönüşüm süresince PC uykusu geçici olarak engellenir, kuyruk boşalınca serbest bırakılır.

## [1.4.4] - 2026-12-22

### Performans & Hata Düzeltmeleri
- **Büyük PDF → TXT/MD/HTML/XLSX 50x Hızlandı (`src/converters/pdf_to_pptx.rs`):** `extract_pdf_text_smart` içinde tek bir boş/kapak sayfası (`< 20` karakter) bulunduğunda tüm PDF'i 200 DPI PNG'ye render eden performans hatası giderildi; artık yalnızca gerçekten boş/taranmış sayfa numaraları (`ocr_page_spec`) render edilip WinRT OCR'a verilir.

## [1.4.3] - 2026-12-22

### Performans İyileştirmeleri
- **Görsel → Word (`DOCX`) 100x Hızlandı (`src/server/mod.rs`):** Mobil PWA'da `JPG/PNG → DOCX` için varsayılan motor hızlı **Windows Yerel OCR (~0.5s)** yapıldı; yerel VLM (`qwen3-vl:8b`, 15–53s) yalnızca tablo/yapısal çıkarım (`XLSX`, `CSV`, `JSON`) için otomatik önerilir (kullanıcı el yazısı/bozuk fotoğraf için VLM'i yine tek tıkla açabilir).
- **`PDF → PPTX (EditableText)` Arka Plan Hızı & Boyutu (`src/converters/pdf_to_pptx.rs`):** Span-bazlı döngü yerine tek `page.rect` redaction + `150 DPI` JPEG (`jpg_quality=90`) arka plan kullanıldı (~1.5x daha hızlı, ~4x daha küçük PPTX).

## [1.4.2] - 2026-12-22

### Düzeltilenler & İyileştirilenler
- **`PDF → PPTX (EditableText)` Motoru Yeniden Tasarlandı (`src/converters/pdf_to_pptx.rs`, `src/converters/ooxml_writer.rs`):**
  - **Görseller, logolar, bayrak ve diyagramlar artık korunuyor:** `PyMuPDF` redaction (`PDF_REDACT_IMAGE_NONE` + `PDF_REDACT_LINE_ART_NONE`) ile PDF metinleri temizlenmiş arka plan görseli üretilir ve `editable_include_background = true` varsayılan yapıldı.
  - **Üst üste binme ve sütun yığılması giderildi:** PyMuPDF ham blokları yerine yatay çakışma + dikey boşluk + font/renk uyumu kontrol eden satır-temelli `group_lines_into_boxes` algoritması eklendi.
  - **Kelime kırılması ve kesilme giderildi (`4.Haft\na`, `1/13`):** `bodyPr` iç boşlukları sıfırlandı (`lIns=rIns=tIns=bIns=0`), kutu genişliklerine `+%14` (en az `+16 pt`) güvenli marj ve tek satır kısa kutularda `wrap="none"` eklendi.
  - **Satır içi stiller & font adları:** Karışık kalın/italik/renkli span'lar gerçek `<a:r>` run olarak yazılır; `ABCDEE+Arial-BoldMT` / `Helvetica` gibi PDF alt-küme font adları Windows uyumlu `Arial` / `Times New Roman` / `Calibri` olarak normalize edilir.
- **Proje Anayasası & Kalıcı Hafıza (`AGENTS.md`):** Tüm 14 motorun görev dağılımı, mimari sınırlar ve doğrulanmış düzeltmeler proje köküne kalıcı hafıza olarak kaydedildi.

## [1.4.1] - 2026-12-22

### İyileştirilenler
- **Dosya-Öncelikli Mobil PWA Arayüzü (`src/server/mobile_ui.html`, `src/server/mod.rs`):**
  - İş akışı tersine çevrildi: önce kamera/dosya seçilir, format otomatik algılanır (görsellerde anlık küçük önizleme), ardından `/api/targets?exts=...` ile yalnızca o dosya türüne (veya çoklu dosya ortak kümesine) uygun hedefler dinamik kartlar halinde sunulur.
  - Bağlama duyarlı ayarlar: VLM + özel istem, PowerPoint slayt modu ve DPI seçenekleri yalnızca ilgili hedef seçiliyken görünür.
  - Gerçek `XHR upload.onprogress` yükleme yüzde çubuğu, dönüşüm bitince ana ekranda anında yeşil **Hazır (İndir / Paylaş)** kartı, 3 sekmeli alt gezinme çubuğu (**Dönüştür · İşler · PC & Motorlar**), `14/14` motorun canlı listesi ve Koyu/Açık tema geçişi eklendi.
- **Konfigürasyon Dayanıklılığı (`src/core/config.rs`):** `load_config` UTF-8 BOM önekini güvenli biçimde temizler.

## [1.4.0] - 2026-12-22

### Eklenenler
- **Dahili Mobil Erişim Sunucusu & Tailscale PWA (`src/server/`, `src/ui/mobile_tab.rs`):**
  - Tek `.exe` içine gömülü hafif HTTP sunucusu (`tiny_http`) ve sıfır dış bağımlılıklı mobil PWA arayüzü (`manifest.json`, uygulama ikonu, kamera ile doğrudan fiş/belge tarama, 4 hızlı preset, `navigator.share` paylaşım).
  - Otomatik Tailscale algılama (`tailscale status --json` / `tailscale ip -4`) + yerel Wi-Fi IP tespiti + anlık QR kod (GUI texture ve CLI Unicode QR).
  - Güvenlik: Varsayılan **Sadece Tailscale** erişim modu, `HttpOnly` çerezli token doğrulama, tek tıkla erişim kodu yenileme ("tüm cihazları çıkar") ve path traversal dosya adı temizliği.
  - Asenkron, tek sıralı arka plan iş kuyruğu (`Office COM` ve `Ollama VRAM` çakışmasını önler), çoklu çıktılarda otomatik ZIP paketleme ve 24 saat otomatik geçici dosya temizliği (TTL).
  - Win32 `SetThreadExecutionState` ile sunucu açıkken opsiyonel **PC Uyku Modu Engelleme** ve `on_exit` kapanış temizliği.
  - Yeni **GUI "Mobil Erişim"** sekmesi ve headless **`omni-convert serve`** CLI alt komutu.

## [1.3.3] - 2026-12-22

### Eklenenler
- **Merkezi Süreç Koruyucu ve Güvenli Dosya Açıcı (`src/core/sys.rs`):**
  - Windows'ta PowerShell/`open::that` yerine doğrudan Win32 `ShellExecuteW` ve klasörlerde `explorer.exe` kullanılarak bloklanma ve çoklu "Birlikte aç" spam'i giderildi (varsayılan uygulama yoksa en fazla 1 kez iletişim kutusu açılır; çoklu/klasör dönüşümünde yalnızca çıktı klasörü bir kez açılır).
  - `ChildGuard` / `kill_all_children` ile tüm dış alt süreçler (Office COM, OCR, LibreOffice, Pandoc, Poppler, PyMuPDF, Edge, winget, ollama pull) izlenir ve pencere kapatıldığında (`on_exit`) temizlenir.
  - `on_exit` içine otomatik ayar kaydı (`save_config`) ve kısa zaman aşımılı VRAM boşaltma (`unload_model_fast`) eklendi.

### Düzeltilenler
- **Y-1 (`office_com.rs`):** Word COM → HTML dönüşümlerinde `$doc.WebOptions.Encoding = 65001` ve `Windows-1254 → UTF-8` + `charset=utf-8` normalizasyonu eklendi (`docx/doc/rtf/odt → html` Türkçe bozulması giderildi).
- **Y-2 (`vlm.rs`, `router.rs`):** VLM tablo çıkarım istemi `{"rows": [...]}` nesne şemasına güncellendi ve tek anahtarlı dizi açıcı (`unwrap_single_array`) eklendi (Görsel → CSV/XLSX satır kaybı giderildi).
- **Y-3 (`office_com.rs`):** Excel COM kapanışında `EXCEL.EXE` sonlandırması `GC::WaitForPendingFinalizers` öncesine alınarak ~62 sn gecikme ~1–3 sn düzeyine indirildi.
- **O-1 (`pdf_tools.rs`):** `rotate_pdf` 90° katı olmayan geçersiz açıları (`45°` vb.) reddeder.
- **O-2 (`pdf_to_pptx.rs`):** Taranmış `PDF → PPTX` (Hibrit + Notlar) yolunda `--vlm` desteği (`fill_notes_with_vlm`) ve otomatik OCR yedeği eklendi.
- **O-3 (`router.rs`):** `PDF → ODT / DOC` dönüşümleri Saf Rust DOCX ara adımı + Word COM / LibreOffice köprüsüyle çalışır hale getirildi.
- **O-4 (`router.rs`):** Edge/Chrome Headless geçici HTML dosyaları orijinal dosya adıyla geçici alt klasörde üretilir ve `<title>` yoksa otomatik eklenir (`omni_<uuid>.html` başlık sızıntısı giderildi).
- **O-5 (`pdf_tools.rs`):** `merge_pdfs` içindeki `unwrap()` çağrıları güvenli hata dönüşüne çevrildi.
- **O-6 (`types.rs`, `router.rs`, `pdf_tools.rs`):** Geçersiz `--pages` aralıklarını (`abc`, `3-1`, `0`, `1--2`) yakalayan `validate_page_spec` doğrulaması eklendi.
- **D-1 (`installer.rs`):** Windows Dil ayarları açılışı `open::that_detached` olarak güncellendi.

### Bilinen Davranış
- Uygulama içinden başlatılan `ollama serve` yerel sistem servisi olarak arka planda açık kalır (yalnızca aktif `ollama pull` ve dönüşüm alt süreçleri kapanışta sonlandırılır).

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
