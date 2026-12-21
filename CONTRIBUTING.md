# Katkı Rehberi (Contributing)

OmniConvert'a katkı sağlamak istediğiniz için teşekkür ederiz! Hata bildirimi, yeni format önerisi, çeviri, dokümantasyon veya kod katkısı — her destek değerlidir.

## Katkı Adımları

1. Depoyu **Fork** edin.
2. Yeni bir dal (branch) oluşturun:
   ```powershell
   git checkout -b feat/yeni-ozellik
   ```
3. Değişikliklerinizi modüler mimariye uygun yapın:
   - `src/core/` — Tipler, ayarlar, geçmiş, yönlendirici (`router.rs`), klasör izleyici, sağ tık menüsü
   - `src/converters/` — OOXML, PDF, görsel ve veri dönüşümleri
   - `src/engines/` — Motor algılama, Office COM köprüsü, dış araçlar
   - `src/ui/` — Masaüstü arayüzü (`gui.rs`) ve komut satırı (`cli.rs`)
4. Derleme ve testleri çalıştırın:
   ```powershell
   cargo test
   cargo build --release
   ```
5. Anlamlı bir commit mesajı ile gönderin:
   ```powershell
   git commit -m "feat: yeni format destegi eklendi"
   git push origin feat/yeni-ozellik
   ```
6. **Pull Request** açın ve yaptığınız değişikliği kısaca özetleyin.

## Kod Standartları

- `cargo fmt` ile kod biçimlendirmesini koruyun.
- Yeni yardımcı fonksiyonlara mümkünse birim testi ekleyin.
- Dosyaların hiçbir dış sunucuya gönderilmemesi (yerel çalışma) ilkesine sadık kalın.
- Arayüz metinlerinde temiz ve anlaşılır Türkçe kullanın.
- Hata mesajlarında `anyhow::Context` ile açıklayıcı bilgi verin.

## Fikir ve Destek

- Bir hata bulduysanız **Issues → Hata Bildirimi** şablonunu kullanın.
- Yeni format veya özellik önermek için **Issues → Özellik Önerisi** şablonunu açın.
- Projeyi beğendiyseniz **⭐ Star** vererek daha fazla kişiye ulaşmasını sağlayabilirsiniz!
