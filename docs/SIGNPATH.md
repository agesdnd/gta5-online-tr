# SignPath Foundation — Açık Kaynak Kod İmzalama Politikası

Bu belge, `agesdnd/gta5-online-tr` projesinin **SignPath Foundation** açık kaynak ücretsiz kod imzalama programına başvurusu ve imzalama politikasını özetler.

## Amaç
Windows SmartScreen ve Microsoft Defender sezgisel uyarılarını tamamen ortadan kaldırarak kullanıcıların resmi `gta5-online-tr.exe` sürümünü güvenle çalıştırmasını sağlamak.

## Kod İmzalama Politikası (SignPath Gereksinimleri)
* **Yalnızca resmi CI/CD derlemeleri imzalanır:** Kod imzalama yalnızca `https://github.com/agesdnd/gta5-online-tr` deposundaki korumalı `v*` etiketlerinden tetiklenen GitHub Actions `release.yml` iş akışı üzerinden yapılır.
* **Doğrulanabilir tedarik zinciri:**
  * Her PR ve commit üzerinde `cargo fmt`, `cargo clippy -D warnings`, birim testleri ve `cargo-deny` (`advisories`, `licenses`, `bans`, `sources`) zorunludur.
  * Her sürümde `SHA256SUMS.txt` ve GitHub SLSA Build Provenance Attestation (`actions/attest-build-provenance@v2`) üretilir.
  * Bağımlılıklar `Dependabot` ile haftalık denetlenir; bilinen RustSec güvenlik açığı bulunmaz.
* **Gizlilik & Güvenlik Taahhüdü:**
  * Uygulama telemetri toplamaz, otomatik ikili indirme/çalıştırma yapmaz ve oyun süreç belleğine (`OpenProcess` / DLL enjeksiyonu) erişmez.
  * Ayrıntılı güvenlik politikası [SECURITY.md](../SECURITY.md) dosyasında yer alır.

## Rol Dağılımı
* **Committer / Approver:** Proje sahibi (`agesdnd`) — yalnızca incelemeden geçmiş ve CI/security-audit kontrollerini geçen etiketleri onaylar.

## Başvuru Kontrol Listesi
- [x] MIT açık kaynak lisansı (`LICENSE`)
- [x] Açık güvenlik politikası (`SECURITY.md`) ve değişiklik günlüğü (`CHANGELOG.md`)
- [x] Otomatik CI + `cargo-deny` tedarik zinciri denetimi (`.github/workflows/ci.yml`)
- [x] SLSA Build Provenance + `SHA256SUMS.txt` (`.github/workflows/release.yml`)
- [x] Winget paket manifesti şablonu (`packaging/winget/agesdnd.GTA5OnlineTR.yaml`)
- [ ] SignPath Foundation form başvurusu (`https://signpath.org/projects/submit/`)
- [ ] Onay sonrası `SIGNPATH_API_TOKEN` GitHub Actions sırrının eklenmesi
