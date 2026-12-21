# Güvenlik Politikası (Security Policy)

## Desteklenen Sürümler

| Sürüm | Güvenlik Desteği |
| --- | --- |
| `1.x.x` | :white_check_mark: Destekleniyor |

## Açık Bildirme

Bir güvenlik açığı fark ederseniz lütfen herkese açık Issue açmak yerine:

1. Depo üzerindeki **Security → Advisories → Report a vulnerability** bölümünü kullanın.
2. Mümkünse yeniden üretme adımlarını, etkilenen sürümü ve Windows/Rust ortam bilgisini ekleyin.

## Gizlilik ve Yerel Çalışma Prensibi

- **OmniConvert tamamen yerel (offline) çalışır.** Dosyalarınız hiçbir sunucuya yüklenmez.
- Excel çıktılarında formül enjeksiyonuna (`=`, `+`, `-`, `@`) karşı güvenli hücre koruması uygulanır.
- Windows sağ tık menüsü yalnızca geçerli kullanıcı alanına (`HKCU`) eklenir; yönetici (Admin) izni istemez.
