# Detaylı Kullanım Rehberi

## 1. Masaüstü Arayüzü (GUI)

`omni-convert.exe` dosyasına çift tıkladığınızda siyah konsol penceresi olmadan doğrudan masaüstü arayüzü açılır.

### Menü Bölümleri
- **Dönüştür:** Dosya veya klasör sürükleyip bırakarak tekli ya da toplu dönüşüm yapın. Üstteki hızlı şablonlar (preset) en sık kullanılan PDF→PPTX ve Office→PDF ayarlarını tek tıkla uygular.
- **PDF Araçları:** PDF birleştirme, bölme, döndürme, sıkıştırma, görsellerden PDF oluşturma ve dosya bilgisi inceleme.
- **Klasör İzleyici:** Seçtiğiniz klasörü sürekli izler; yeni bırakılan dosyaları otomatik olarak hedef formata dönüştürür.
- **Geçmiş:** Önceki dönüşümlerin süresi, kullanılan motoru ve durum kaydı (`%APPDATA%\OmniConvert\history.json`).
- **Ayarlar & Motorlar:** Sistemde algılanan dönüşüm motorlarını görün, varsayılan çıkış ayarlarını düzenleyin ve Windows sağ tık menüsünü tek tıkla ekleyip kaldırın.

## 2. Komut Satırı (CLI)

### Alt Komutlar
| Komut | Açıklama |
| --- | --- |
| `convert <DOSYA> --to <FMT>` | Tek bir dosyayı hedef formata dönüştürür |
| `batch <KLASÖR> --to <FMT> [-r]` | Klasördeki tüm desteklenen dosyaları toplu dönüştürür |
| `merge-pdf <DOSYALAR...> -o <ÇIKTI>` | Birden fazla PDF dosyasını birleştirir |
| `split-pdf <DOSYA> --pages <ARALIK> -o <ÇIKTI>` | Belirtilen sayfa aralığını (`1-3, 5, 8-`) ayırır |
| `rotate-pdf <DOSYA> --deg <90\|180\|270> -o <ÇIKTI>` | Tüm sayfaları döndürür |
| `compress-pdf <DOSYA> -o <ÇIKTI>` | PDF akışlarını optimize edip boyutu küçültür |
| `images-to-pdf <GÖRSELLER...> -o <ÇIKTI>` | Görselleri tek PDF dosyasında birleştirir |
| `info <DOSYA>` | PDF sayfa sayısı ve boyut bilgisini yazdırır |
| `engines` | Sistemde algılanan tüm dönüşüm motorlarını listeler |
| `context-menu <install\|uninstall>` | Windows sağ tık menüsü kaydını yönetir |

### Örnekler
```powershell
# PDF -> PPTX (Birebir görsel, 300 DPI)
omni-convert convert "sunum.pdf" --to pptx --pptx-mode exact --dpi 300

# CSV -> Excel (XLSX)
omni-convert convert "veriler.csv" --to xlsx

# Excel -> JSON
omni-convert convert "tablo.xlsx" --to json

# Markdown -> PDF (Edge Headless)
omni-convert convert "notlar.md" --to pdf
```
