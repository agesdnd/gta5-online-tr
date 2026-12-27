# GTA 5 Online TR — Canlı Çeviri, AI Dublaj & Güvenli Mod Geçişi

[![CI](https://github.com/agesdnd/gta5-online-tr/actions/workflows/ci.yml/badge.svg)](https://github.com/agesdnd/gta5-online-tr/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/agesdnd/gta5-online-tr/badge)](https://scorecard.dev/viewer/?uri=github.com/agesdnd/gta5-online-tr)
[![Latest Release](https://img.shields.io/github/v/release/agesdnd/gta5-online-tr?color=22c55e&label=Download)](https://github.com/agesdnd/gta5-online-tr/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-Windows%20Native-orange.svg)](https://www.rust-lang.org/)
[![BattlEye Friendly](https://img.shields.io/badge/BattlEye-Harici%20OCR%20Tasar%C4%B1m%C4%B1-brightgreen.svg)](#güvenlik-ve-anti-hile-tasarımı)

**GTA 5 Online** için **Rust** ile yazılmış, **oyuna dokunmayan (BattlEye dostu harici OCR tasarımına sahip)**, açık kaynaklı, tek dosyalık (~3.0 MB) canlı 5-bölge OCR çevirici, sinematik altyazı katmanı, gizlilik odaklı çeviri motorları, hibrit AI dublaj ve Online ↔ Modlu Hikaye geçiş aracı.

[**⬇ Son Sürümü İndir (`Latest Release`)**](https://github.com/agesdnd/gta5-online-tr/releases/latest) · [**🇬🇧 English README**](README.en.md) · [**🏛 Mimari (`ARCHITECTURE.md`)**](ARCHITECTURE.md) · [**🛡 Güvenlik Politikası (`SECURITY.md`)**](SECURITY.md) · [**🐞 Hata Bildir**](../../issues/new?template=bug_report.yml) · [**💬 Yeni Deyim Öner**](../../issues/new?template=new_idiom.yml)

> **English Summary:** A lightweight, pure-Rust Windows `.exe` for GTA 5 Online designed with an external, non-intrusive architecture (zero game memory access, zero DLL injection, zero DirectX hooks, zero VRAM overhead). Features 5-zone real-time WinRT OCR translation (9 target languages), borderless cinematic outlined subtitles, regional DXGI Desktop Duplication with HDR-aware GDI fallback, **Privacy Mode (local-only Ollama)**, **online player-name masking**, **official DeepL API & self-hosted LibreTranslate support**, SHA-256 verified Python dubbing bridge, speaker color & gender detection, WASAPI audio ducking, interactive region picker (`Ctrl+Alt+R`), one-shot menu snip (`Ctrl+Alt+T`), Quick Chat, Heist Calculator, Cooldown Timers, SLSA build provenance attestations, and a transactional Online ↔ Modded Story switcher.

---

## v1.10.0 Yenilikler & Özellikler

### Ekran Görüntüleri

| Kontrol Paneli (`Ctrl+Alt+M`) | Görünüm Kaydırıcıları & Kısayollar |
| :---: | :---: |
| ![Kontrol Paneli](docs/screenshots/panel.png) | ![Görünüm ve Kısayollar](docs/screenshots/visuals.png) |
| **Soygun Hesaplayıcı & 6 Sayaç (`Ctrl+Alt+N`)** | **Hızlı Sohbet (`Ctrl+Alt+Y`)** |
| ![Soygun ve Sayaçlar](docs/screenshots/heist.png) | ![Hızlı Sohbet](docs/screenshots/quickchat.png) |

* **Görünüm Kaydırıcıları & Serbest Kısayol Atama Penceresi:**
  * Opaklık (`%50–100`), yazı boyutu ölçeği (`%70–160`) ve ekranda kalma süresi (`%50–200`) için canlı önizlemeli kaydırıcılar + 9 kısayol harfini (`A-Z`/`0-9`) tek pencereden serbestçe yeniden atama.
* **OBS Yayıncı Altyazı Çıktısı & Oyun Kolu Kısayolları (XInput):**
  * **OBS Kurulumu:** Tepsiden *OBS Yayıncı Altyazı Çıktısı*'nı açın → OBS'te **Metin (GDI+)** → **Dosyadan oku** → `yayin/altyazi.txt` seçin (eşzamanlı olarak `yayin/altyazi_YYYYAAGG.srt` de kaydedilir).
  * **Oyun Kolu (XInput):** İsteğe bağlı açıldığında `Back/View` basılıyken `DPad-Yukarı` (Duraklat), `DPad-Aşağı` (Snip), `X` (Dublaj), `Y` (Sohbet), `B` (Panel).
* **LLM Sözlük Zorlaması, OCR Güven Filtresi & `--bench-ocr`:**
  * LLM/Ollama istemlerinde `sozluk.json` terimleri zorunlu tutulur; düşük kaliteli OCR okumaları çeviriye gönderilmeden elenir; 100+ satırlık kalite test seti ve `--bench-ocr <klasör>` kıyaslayıcı eklendi.
* **Topluluk Arayüz Dil Paketleri (`lang/*.json`):**
  * 198 arayüz metni [lang/template.json](lang/template.json) şablonunda toplanmıştır — herhangi bir dil paketi `lang/<code>.json` olarak eklenebilir ([lang/README.md](lang/README.md)).
* **Windows DPAPI ile Şifreli API Anahtarları & Dönen Günlük / Hata Raporu:**
  * DeepL ve LLM API anahtarları diskte düz metin yerine kullanıcıya özel Windows DPAPI ile şifrelenir; `logs/app.log` (1 MB × 3 rotasyon) otomatik sır temizliği yapar ve tepsi menüsünden tek tıkla sırları temizlenmiş `.zip` hata raporu hazırlanabilir.
* **Kayıpsız İki-İş-Parçacıklı Canlı Ses (STT), `--selftest-net` & Bellek Güvenliği (`CtxSlot`):**
  * WASAPI Loopback ses yakalama (2 sn tampon) ve Whisper yazıya dökme ayrı iş parçacıklarında çalışır, dil değişiminde çok dilli Whisper modelini otomatik seçer; `--selftest-net` gerçek ağ + TLS doğrulaması yapar; tüm pencereler güvenli `CtxSlot<T>` ile yönetilir.
* **Tedarik Zinciri Sertleştirmesi & Mimari Belge:**
  * Her sürümde CycloneDX SBOM (`gta5-online-tr-sbom.cdx.json`), OpenSSF Scorecard, SHA-kilitli GitHub Actions, `rust-toolchain.toml` ve [ARCHITECTURE.md](ARCHITECTURE.md).
* **Canlı Oyun Sesi Altyazı Köprüsü — WASAPI Loopback + Whisper STT (Beta):**
  * Altyazısız telsiz konuşmaları veya NPC seslerini oyunun sürecine dokunmadan Windows WASAPI Loopback üzerinden dinleyip RMS ses algılama (VAD) ve SHA-256 doğrulamalı yerel CPU `faster-whisper` (`scripts/ai_stt.py`, 0 VRAM) ile canlı çevrilmiş altyazıya dönüştürür.
* **Modüler Arayüz (`src/ui/`) & Tam Çift Dilli Pencereler (`TR` / `EN`):**
  * Kontrol Paneli, Hızlı Sohbet, Soygun & Sayaçlar, API Ayarları, Sözlük Düzenleyici, Geçmiş, Not Defteri, Oturum Kazancı ve Kurulum Sihirbazının tamamı Türkçe / İngilizce dil desteğiyle çalışır.
* **Modern HTTP/TLS Yığını (`ureq 3` + Yerel Windows SChannel):**
  * Windows sistem sertifika deposuyla doğrudan çalışan daha hafif ve hızlı HTTPS istemcisi.
* **Evrensel LLM Çeviri Motoru (OpenAI-Uyumlu: Groq, Gemini, OpenRouter, DeepSeek, ChatGPT, LM Studio):**
  * API Ayarları penceresinden tek bir standart uç noktayla tüm modern LLM sağlayıcılarını bağlayın (son 3 cümle bağlam desteği, maskeli anahtar, ZIP yedeğinden otomatik temizleme).
* **Akıllı Renk İzolasyonlu Çift-Geçiş OCR Konsensüsü & Çoklu Kaynak OCR Dili:**
  * Parlak gündüz/patlama sahnelerinde yumuşak renk izolasyonlu 2. OCR geçişiyle en kaliteli metni seçer (0 MB ek yük); Windows'taki tüm yüklü OCR dilleriyle (`en-US`, `ja`, `ru`, `de`, `es`, `ko`…) çalışır.
* **Pano İzleyici (`Ctrl+C` Otomatik Çeviri), Topluluk Sözlük Paketleri & Pencereli Mod Takibi:**
  * İsteğe bağlı `Ctrl+C` otomatik çeviri, `.json` topluluk sözlük paketi birleştirme/dışa aktarma ve pencereli modda oyun taşındığında otomatik bölge takibi.
* **Çoklu Oyun Desteği (`GTA 5`, `RDR2 / RDO` & `Evrensel Mod`):**
  * Tek tıkla **GTA 5 / GTA Online**, **Red Dead Redemption 2 / Red Dead Online** (özel RDR2 karakter ve deyimleriyle) veya **Herhangi Bir Oyun/Pencere** moduna geçiş.
* **Bağlam Farkındalıklı Çeviri, Önbellekten Düzeltme & 2 Satırlı Altyazı:**
  * DeepL `context` ve Ollama için son 3 cümle hafızası, Çeviri Geçmişinden yanlış çeviriyi tek tıkla düzeltip 0 ms önbelleğe kilitleme, kelime sayısına göre dinamik okuma süresi ve opsiyonel 2 satırlı altyazı geçmişi.
* **Tek Tık Masaüstü Kısayolları, Oturum Kazanç Takipçisi & 10 Hızlı Sohbet Şablonu:**
  * Masaüstüne `GTA 5 Online (Temiz + Ceviri)` ve `GTA 5 Hikaye (Modlu)` `.lnk` kısayolları oluşturma, günlük soygun/satış gelir takibi (`oturum_kazanc.json`), 10 özelleştirilebilir İngilizce lobi mesajı ve dahili WinRT TTS için `telaffuz.json` desteği.
* **Tekil Kısayol Aç/Kapa & Tam Çift Dilli Deneyim (`TR` / `EN`):**
  * 9 küresel kısayoldan istediğinizi devre dışı bırakabilir (ör. yanlışlıkla kapatmamak için `Q`), İngilizce arayüz ve [README.en.md](README.en.md) ile uluslararası kullanım sağlayabilirsiniz.
* **Tam Özelleştirilebilir Soygun Hesaplayıcı, 6 Cooldown Sayacı & Oyun İçi Not Defteri:**
  * Özel ana/ikincil ganimet, Hard Mode (+%10), kesinti (%) ve 4 oyuncu payı girişi; Cayo Solo/Ekip, Gece Kulübü, Bunker, Asit Lab ve Şans Çarkı için tek tık sayaçlar + uygulama içi **`gta_notlar.txt`** not defteri.
* **Altyazı Yazı Tipi, Renk Temaları & Özelleştirilebilir Kısayollar (`Hotkeys`):**
  * `Segoe UI`, `Bahnschrift`, `Arial`, `Consolas` yazı tipleri; **Klasik Beyaz**, **GTA Sarısı** ve **Yüksek Kontrast (Erişilebilirlik)** temaları; NVIDIA/Discord çakışmalarına karşı `Ctrl+Alt`, `Ctrl+Shift` veya `Alt+Shift` tuş grubu seçimi.
* **Ayarları Yedekten Geri Yükle (`.zip`) & Çift Dilli Arayüz (`TR` / `EN`):**
  * Windows dosya seçiciyle `.zip` yedeklerini tek tıkla geri yükleyin; tepsi menüsünden **Türkçe / English** arayüz dili arasında geçiş yapın.
* **125+ Hazır GTA Online Deyimi (0 ms) & Winget / SignPath Hazırlığı:**
  * *Cayo Perico, Diamond Casino, Agency, Acid Lab, Salvage Yard, Bail Office, Garment Factory* kalıpları için 0 ms çevrimdışı oyun Türkçesi, otomatik Winget manifesti (`agesdnd.GTA5OnlineTR.yaml`) ve [SignPath kod imzalama politikası](docs/SIGNPATH.md).
* **Ekranda Çoklu Bölge Sürükle & Boyutlandır Düzenleyicisi:**
  * 5 çeviri bölgesini aynı anda yarı saydam ekranda görerek kutuları fareyle sürükleyip taşıyabilir, sağ-alt köşe tutamacından boyutlandırabilir ve tek `ENTER` tuşuyla kaydedebilirsiniz.
* **Hazır Profiller (Tek Tık):**
  * **Hikaye & Soygun Odaklı** (sinematik altyazı, diyalog dublaj, sade HUD), **Online Serbest Dolaşım** (5 bölge aktif, oyuncu maskeleme, görev hedefleri sessiz) ve **Yayın & Tam Gizlilik** (yalnızca yerel Ollama, lobi sohbeti kapalı).
* **Uygulama İçi API & Motor Ayarları Penceresi:**
  * JSON dosyasına dokunmadan şifreli (`****`) **DeepL API Anahtarı**, **LibreTranslate URL**, **Ollama Model Adı** (+ otomatik tarama), **Kutu Opaklığı (%50–%100)** ve tek tık **Motor Testi**.
* **Özel Sözlük Düzenleyici (`sozluk.json`) & Geçmiş Dışa Aktarma:**
  * Kendi GTA terimlerinizi arayüzden anında ekleyip silebilir, son 30 çeviriyi kaydırılabilir pencerede inceleyip panoya kopyalayabilir veya `.txt` olarak dışa aktarabilirsiniz.
* **Canlı Çeviri Performans & Önbellek Metrikleri:**
  * Tanılama ekranında toplam istek, deyim/önbellek isabet yüzdesi (`%`), son ve ortalama ağ gecikmesi (`ms`) canlı takip edilir.
* **Gizlilik Modu (`Yalnızca Yerel Ollama`) & Oyuncu Adı Maskeleme:**
  * **Gizlilik Modu (`OllamaOnly`):** Seçildiğinde dış bulut servislerine hiçbir metin gönderilmez; tüm çeviriler yalnızca yerel `127.0.0.1:11434` Ollama CPU örneği ve çevrimdışı önbellek üzerinden yapılır.
  * **Oyuncu Adı Maskeleme (Varsayılan Açık):** `Sohbet` ve `Bildirimler` bölgelerindeki çevrimiçi oyuncu adları (`xX_Player_Xx: ...`, `PlayerA killed PlayerB`) bulut çeviricilere gönderilmeden önce `[Oyuncu]` ile maskelenir; `Lester`, `Pavel`, `Imani` gibi GTA karakterleri korunur.
* **Resmi & Kendi Sunucun Çeviri Motorları (DeepL & LibreTranslate):**
  * Resmi **DeepL API** (Ücretsiz `:fx` veya Pro anahtar) ve kendi barındırdığınız **LibreTranslate** sunucusu desteği.
  * API anahtarları hiçbir zaman `crash.log`, Tanılama penceresi veya `.zip` ayar yedeklerine yazılmaz.
* **Sertleştirilmiş Python Dublaj Köprüsü & Doğrulanabilir Derlemeler:**
  * Opsiyonel `scripts/ai_dublaj.py` betiği çalıştırılmadan önce gömülü SHA-256 özeti ile doğrulanır; `python.exe` yalnızca uygulama/çalışma dizini dışındaki güvenilir sistem yollarından çözümlenir.
  * Her sürüm `SHA256SUMS.txt` ve GitHub **Build Provenance Attestation** (`gh attestation verify`) ile yayınlanır; CI üzerinde `cargo-deny` tedarik zinciri denetimi ve Dependabot aktiftir.
* **5-Bölge Canlı Ekran Çevirisi (Bölgesel DXGI GPU → HDR Uyumlu GDI Yedek + WinRT OCR):**
  * Alt Altyazılar, Sol Üst Yönergeler (`HUD Kutu Filtresi`), Sol Alt Bildirimler, Oyun İçi Sohbet ve Telefon / Mesajlar (2x büyütme).
  * Özel Tam Ekran (Exclusive Fullscreen) algılandığında otomatik uyarı verir; arka plan çeviri/dublaj işçileri sayesinde arayüz ve tarayıcı donmaz.
* **Sinematik Kutusuz Altyazı & Konuşmacı Tanıma:**
  * Siyah kenarlıklı kutusuz altyazı seçeneği ve 35+ GTA karakteri için otomatik renk + kadın/erkek ses eşleştirme.
* **Fareyle Bölge Seçici (`Ctrl+Alt+R`) & Anlık Menü Çevirisi (`Ctrl+Alt+T`):**
  * Bölgeleri sürükle-bırak ile ayarlayın veya oyun içi menü/bilgisayar ekranını tek seferlik kesip çevirin.
* **Çoklu Hedef Dil, Çoklu Monitör & Ultrawide (21:9 / 32:9):**
  * `Türkçe`, `Deutsch`, `Español`, `Français`, `Português`, `Русский`, `Polski`, `العربية` desteği ve 16:9 güvenli HUD alanı hesaplama.
* **Hibrit AI Dublaj & WASAPI Ses Kısma:**
  * Dahili Windows Yerel Ses (0 ms), opsiyonel **Piper Yerel AI** & **Edge Bulut AI**, tekrar okuma koruması ve konuşurken GTA sesini %35'e kısan **Audio Ducking**.
* **GTA Online Yardımcı Araçlar:**
  * Hızlı Sohbet (`Ctrl+Alt+Y`), Soygun Payı Hesaplayıcı & Cooldown Sayaçları (`Ctrl+Alt+N`), Online ↔ Modlu Hikaye geçişi (`Online Güvenlik Kilidi`) ve sır temizlemeli ZIP yedekleme.

---

## Resmi DeepL API & LibreTranslate Yapılandırması

Sağ tık → **API & Motor Ayarları** penceresinden (veya isteğe bağlı olarak `altyazi_ayar.json` dosyasından) doğrudan yapılandırabilirsiniz:

```json
{
  "deepl_api_key": "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx:fx",
  "libretranslate_url": "http://127.0.0.1:5000"
}
```

* `deepl_api_key` alanı `:fx` ile bitiyorsa otomatik olarak `api-free.deepl.com`, aksi halde `api.deepl.com` resmi uç noktası kullanılır.
* Ayarlandığında `Otomatik` ve `Yalnızca Çevrimiçi` modlarında sırasıyla **DeepL → LibreTranslate → Google → MyMemory** (ve `Otomatik` modda yedek **Ollama**) kullanılır.
* `Gizlilik Modu (OllamaOnly)` aktifken bu bulut uç noktalarının hiçbiri çağrılmaz.

---

## Kısayollar

| Kısayol | İşlev |
| :--- | :--- |
| `Ctrl + Alt + M` | Kontrol Panelini Aç (veya tepsi simgesine çift tık) |
| `Ctrl + Alt + R` | Alt Altyazı Bölgesini Fareyle Seç |
| `Ctrl + Alt + T` | Anlık Menü / Ekran Çevirisi (Sürükle-Bırak) |
| `Ctrl + Alt + Y` | Hızlı Sohbet (Kendi Dilin → İngilizce kopyala) |
| `Ctrl + Alt + N` | Soygun Payı Hesaplayıcı & Cooldown Sayaçları |
| `Ctrl + Alt + D` | AI Türkçe Dublaj Aç / Kapat |
| `Ctrl + Alt + H` | Çeviri Geçmişi (Son 30) |
| `Ctrl + Alt + P` | Çeviriyi Duraklat / Devam Et |
| `Ctrl + Alt + Q` | Programı Kapat |

---

## Güvenlik ve Anti-Hile Tasarımı

Online modda **GTA 5 sürecine, belleğine veya oyun dosyalarına dokunulmaz**:
* `OpenProcess`, bellek okuma/yazma, DLL enjeksiyonu veya DirectX/Vulkan hook **kullanmaz**.
* Yalnızca standart, harici Windows API'lerini kullanır: masaüstü yakalama (`DXGI` / `GDI BitBlt` + `WDA_EXCLUDEFROMCAPTURE`), pencere başlığı (`GetForegroundWindow` / `EnumWindows`) ve ses oturum kimliği (`WASAPI IAudioSessionControl2`).
* **Not:** Bu harici tasarım BattlEye ile uyumlu olacak şekilde geliştirilmiştir; ancak üçüncü taraf oyun/anti-hile politikaları her zaman yayıncının takdirine bağlıdır ve hiçbir harici araç için mutlak hukuki garanti verilemez.
* Bütünlük doğrulaması (`SHA256SUMS.txt`, `gh attestation verify`) ve Windows SmartScreen notları için [SECURITY.md](SECURITY.md) dosyasına bakın.

---

## Gizlilik (Privacy)

* **Bulut Çeviri (Varsayılan `Otomatik` Mod):** Ekrandan OCR ile okunan kısa oyun metinleri (deyim sözlüğü ve yerel önbellekte yoksa) seçilen çeviri sağlayıcısına (DeepL / LibreTranslate / Google / MyMemory) gönderilir.
* **Oyuncu Adı Maskeleme:** Varsayılan olarak `Sohbet` ve `Bildirimler` bölgelerindeki çevrimiçi oyuncu adları buluta gönderilmeden önce `[Oyuncu]` olarak maskelenir.
* **Tam Çevrimdışı Gizlilik Modu:** Tepsi menüsünden **Çeviri Motoru & Gizlilik → Gizlilik Modu: Yalnızca Yerel Ollama (İnternetsiz)** seçildiğinde hiçbir oyun metni bilgisayarınızdan dışarı çıkmaz.
* **Telemetri Yoktur:** Uygulama hiçbir kullanım verisi, analiz veya kimlik bilgisi toplamaz.

---

## Kurulum ve Kaynak Koddan Derleme

### Hazır Sürüm
1. [**Releases**](https://github.com/agesdnd/gta5-online-tr/releases/latest) sayfasından `gta5-online-tr-windows-x64.zip` dosyasını indirip çıkarın.
2. İsterseniz `SHA256SUMS.txt` veya `gh attestation verify` ile dosyayı doğrulayın.
3. `gta5-online-tr.exe` dosyasını çalıştırın; sistem tepsisine yerleşir.
4. Sağ tık → **Kurulum Kontrolü / Sistem Sihirbazı** ile Windows `en-US` OCR paketini kontrol edin.

### Kaynak Koddan Derleme
```powershell
git clone https://github.com/agesdnd/gta5-online-tr.git
cd gta5-online-tr
cargo test
cargo build --release
```

### CLI Komutları
```powershell
gta5-online-tr.exe --selftest   # OCR, DXGI/GDI, WASAPI, SHA-256, maskeleme ve filtre testi
gta5-online-tr.exe --status     # GTA 5 klasörünün Online / Modlu durumunu göster
gta5-online-tr.exe --online     # Modları yedekleyip Temiz Online moduna geç
gta5-online-tr.exe --story      # Yedekteki modları Hikaye Modu için geri yükle
```

---

## Yasal Uyarı (Disclaimer)

Bu proje bağımsız ve açık kaynaklı bir topluluk aracıdır. **Rockstar Games**, **Take-Two Interactive Software, Inc.** veya **BattlEye Innovations** ile hiçbir resmi bağlantısı, ortaklığı veya onayı yoktur. *Grand Theft Auto*, *GTA V* ve *GTA Online*, Take-Two Interactive Software, Inc.'in tescilli ticari markalarıdır.

## Katkıda Bulunma & Lisans

Katkılarınızı bekliyoruz! Ayrıntılar için [CONTRIBUTING.md](CONTRIBUTING.md) dosyasına bakın. Proje [MIT Lisansı](LICENSE) ile lisanslanmıştır.
