# Güvenlik Politikası (Security Policy)

`gta5-online-tr` projesinin güvenliği, gizliliği ve tedarik zinciri bütünlüğü bizim için en yüksek önceliktir.

## Desteklenen Sürümler

| Sürüm | Destek Durumu |
| :--- | :--- |
| `1.10.x` | Aktif olarak destekleniyor |
| `1.9.x` | Yalnızca kritik güvenlik yamaları |
| `< 1.9.0` | Lütfen en son sürüme güncelleyin |

---

## Güvenlik Açığı Bildirimi

Bir güvenlik açığı tespit ettiyseniz lütfen **herkese açık bir Issue açmayın**. Bunun yerine:
1. GitHub deposundaki **Security → Advisories → Report a vulnerability** (GitHub Private Vulnerability Reporting) bölümünü kullanın.
2. Mümkünse yeniden üretme adımlarını, etkilenen bileşeni ve sürüm numarasını ekleyin.

---

## İndirilen Dosyaların Bütünlüğünü Doğrulama

### 1. SHA-256 Kontrolü (`SHA256SUMS.txt`)
Her GitHub Release sürümü, derleme çıktılarının SHA-256 özetlerini içeren `SHA256SUMS.txt` dosyası ile yayınlanır. Windows PowerShell üzerinden doğrulamak için:

```powershell
Get-FileHash .\gta5-online-tr.exe -Algorithm SHA256
```

Çıkan özet değerini aynı sürümdeki `SHA256SUMS.txt` satırı ile birebir karşılaştırın.

### 2. GitHub Build Provenance (SLSA Attestation)
`v1.2.0` itibarıyla tüm resmi derlemeler GitHub Actions üzerinde kriptografik **Build Provenance Attestation** (`actions/attest-build-provenance`) ile imzalanır. GitHub CLI (`gh`) kuruluysa indirilen `.exe` veya `.zip` dosyasının gerçekten bu depodaki CI tarafından derlendiğini doğrulayabilirsiniz:

```powershell
gh attestation verify .\gta5-online-tr.exe --owner agesdnd
gh attestation verify .\gta5-online-tr-windows-x64.zip --owner agesdnd
```

---

## Windows Defender / SmartScreen Uyarıları Hakkında

Açık kaynaklı ve henüz ticari bir kod imzalama sertifikasıyla (EV Code Signing) imzalanmamış yerel Rust `.exe` dosyaları, zaman zaman Windows SmartScreen veya Windows Defender sezgisel taramalarında (`Wacatac!ml` vb.) **yanlış pozitif (false positive)** uyarısı verebilir.

* Uygulamayı her zaman yalnızca resmi [GitHub Releases](https://github.com/agesdnd/gta5-online-tr/releases) sayfasından indirin veya kaynak koddan kendiniz (`cargo build --release`) derleyin.
* Yanlış pozitif uyarısıyla karşılaşırsanız, SHA-256 ve `gh attestation verify` doğrulamasının ardından [Microsoft Security Intelligence False Positive Submission](https://www.microsoft.com/en-us/wdsi/filesubmission) sayfasından bildirerek topluluğa yardımcı olabilirsiniz.
* Uzun vadeli yol haritamızda açık kaynak projeler için ücretsiz kod imzalama sağlayan **SignPath Foundation** başvurusu yer almaktadır.

---

## Mimari Güvenlik İlkeleri

1. **Oyun Sürecine Sıfır Erişim (Harici OCR Tasarımı):**
   * `OpenProcess`, `ReadProcessMemory`, `WriteProcessMemory`, DLL enjeksiyonu veya DirectX/Vulkan hook **kesinlikle kullanılmaz**.
   * Tüm çeviri işlemleri standart masaüstü yakalama (`DXGI` / `GDI BitBlt`), pencere başlığı (`GetForegroundWindow`) ve ses oturumu kimliği (`WASAPI`) üzerinden harici olarak yürütülür.
2. **Otomatik İndirme / Çalıştırma Yoktur:**
   * Güncelleme denetleyicisi yalnızca GitHub API'den son sürüm etiketini kontrol eder; hiçbir çalıştırılabilir dosyayı otomatik olarak indirmez veya çalıştırmaz.
3. **Sertleştirilmiş Python Dublaj Köprüsü:**
   * Opsiyonel `scripts/ai_dublaj.py` betiği çalıştırılmadan önce gömülü SHA-256 özeti ile doğrulanır ve `python.exe` yalnızca uygulama/çalışma klasörü dışındaki güvenilir sistem yollarından çözümlenir.
   * Özet uyuşmazlığı durumunda Python başlatılmaz ve uygulama otomatik olarak dahili Windows WinRT TTS sesine geçer.
4. **Sırların ve Gizliliğin Korunması:**
   * `altyazi_ayar.json` içindeki `deepl_api_key` değeri asla `crash.log`, Tanılama penceresi veya `.zip` ayar yedeklerine yazılmaz.
   * **Gizlilik Modu (`OllamaOnly`)** seçildiğinde uygulama hiçbir dış bulut servisine çeviri metni göndermez; yalnızca yerel `127.0.0.1:11434` Ollama örneğini kullanır.
   * Varsayılan olarak açık gelen **Oyuncu Adı Maskeleme**, `Sohbet` ve `Bildirimler` bölgelerindeki çevrimiçi oyuncu adlarını bulut çeviricilere göndermeden önce `[Oyuncu]` etiketiyle maskeler.
5. **Tedarik Zinciri Denetimi:**
   * Her commit ve Pull Request üzerinde `cargo-deny` ile RustSec güvenlik açıkları, lisans uyumluluğu, wildcard bağımlılıklar ve kaynak doğrulaması otomatik çalıştırılır; bağımlılıklar Dependabot ile haftalık taranır.
