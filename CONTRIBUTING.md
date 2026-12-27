# Katkıda Bulunma Rehberi (Contributing)

`gta5-online-tr` projesine katkı sağlamak istediğiniz için teşekkürler!

Kod tabanının modül yapısı, iş parçacığı modeli ve güvenlik ilkeleri için önce [ARCHITECTURE.md](ARCHITECTURE.md) belgesine göz atabilirsiniz.

## Geliştirme Ortamı
* Windows 10 veya Windows 11 (x64)
* Rust (`stable-x86_64-pc-windows-msvc`)
* İsteğe bağlı: Python 3.10+ (`piper-tts`, `edge-tts`) — yalnızca opsiyonel AI dublaj köprüsünü test etmek için.

## Değişiklik Öncesi Kontroller
Pull Request açmadan önce şu komutların hatasız geçtiğinden emin olun:

```powershell
cargo fmt --check
cargo clippy --all-targets
cargo test
cargo build --release
```

## Kesin Güvenlik Kuralı (Anti-Hile)
* GTA 5 oyun sürecine `OpenProcess`, bellek okuma/yazma, DLL enjeksiyonu veya DirectX hook ekleyen değişiklikler **kesinlikle kabul edilmez**.
* Tüm oyun algılama ve ses kısma işlemleri yalnızca standart, salt-okunur Windows API'leri (pencere başlığı, ekran yakalama, WASAPI ses oturumu) üzerinden yapılmalıdır.

## Kolay Başlangıç Katkıları
* `src/gta_text.rs` içindeki `CURATED_EXACT` listesine yeni GTA Online görev kalıpları eklemek
* `data/sozluk.json` ve `data/telaffuz.json` dosyalarını zenginleştirmek
* `lang/template.json` dosyasını kopyalayıp yeni arayüz dil paketi (`lang/de.json`, `lang/es.json` vb.) eklemek ([lang/README.md](lang/README.md))
* `tests/data/gta_corpus.json` kalite regresyon test setine gerçek oyun cümleleri veya yanlış pozitif OCR örnekleri eklemek
* Yeni ekran çözünürlükleri (ultrawide 21:9 vb.) için bölge önayarları eklemek
