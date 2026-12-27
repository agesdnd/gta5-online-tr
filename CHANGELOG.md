# Değişiklik Günlüğü (Changelog)

## v1.10.0
- **Kalite Regresyon Test Seti & `--bench-ocr <klasör>`:** 100+ gerçekçi GTA/RDR2 satırından oluşan otomatik kalite test seti (`tests/data/gta_corpus.json`), karakter hata oranı (`CER`) hesaplayıcısı ve WinRT `BitmapDecoder` ile çevrimdışı PNG OCR kıyaslama komutu.
- **LLM Sözlük Zorlaması & OCR Güven Eşiği (`ocr_min_quality`):** OpenAI-uyumlu LLM ve yerel Ollama istemlerine eşleşen `sozluk.json` terimleri otomatik enjekte edilir; düşük kaliteli/kararsız OCR okumaları çeviriye gönderilmeden elenir.
- **Görünüm Kaydırıcıları & Serbest Kısayol Atama Penceresi:** Altyazı opaklığı (`%50–100`), yazı boyutu ölçeği (`%70–160`) ve ekranda kalma süresi (`%50–200`) için canlı önizlemeli Win32 kaydırıcıları + 9 kısayol harfini (`A-Z`/`0-9`) çakışma doğrulamalı serbestçe yeniden atama.
- **Oyun Kolu Kısayolları (XInput, Opsiyonel):** Kumanda ile oynayanlar için `Back/View` basılıyken `DPad-Yukarı` (Duraklat), `DPad-Aşağı` (Snip), `X` (Dublaj), `Y` (Hızlı Sohbet), `B` (Kontrol Paneli).
- **OBS Yayıncı Altyazı Çıktısı (`yayin/altyazi.txt` + `.srt`):** Canlı altyazıları OBS `Metin (GDI+)` kaynağı için anlık metin dosyasına ve VOD kurgusu için zaman damgalı SubRip (`.srt`) dosyasına yazar.
- **Topluluk Arayüz Dil Paketleri (`lang/*.json`):** Rust kodu değiştirmeden `lang/template.json` şablonundan yeni arayüz dilleri (DE, ES, RU, FR…) ekleme desteği ve `scripts/extract_ui_strings.py`.

## v1.9.0
- **Canlı Ağ Doğrulama (`--selftest-net`):** Google Translate, MyMemory, yerel Ollama ve GitHub Releases uç noktalarını yerel Windows SChannel TLS üzerinden gerçek ağ isteğiyle test edip gecikme raporu üretir.
- **Kayıpsız İki-İş-Parçacıklı STT Mimarisi & Çok Dilli Model Seçimi:** WASAPI Loopback ses yakalama (2 sn tampon) ve Whisper yazıya dökme ayrı iş parçacıklarına bölündü; İngilizce dışındaki OCR dillerinde `.en` soneki otomatik kaldırılır ve STT altyazıları ayrı `"Voice"` kanalıyla OCR altyazılarını bozmadan ekranda kalır.
- **Windows DPAPI ile Şifreli API Anahtarları:** `deepl_api_key` ve `llm_api_key` artık diskte düz metin yerine kullanıcıya özel Windows DPAPI (`dpapi:...`) ile şifrelenerek saklanır; eski düz metin anahtarlar ilk açılışta otomatik taşınır. *(Not: `v1.8.0` veya daha eski bir sürüme geri dönülürse şifreli anahtarlar okunamaz; çökme olmaz, anahtarları yeniden girmeniz gerekir.)*
- **Pencere Bellek Güvenliği (`CtxSlot<T>`):** Tüm 8 Win32 diyalog penceresindeki ham işaretçi (`Box::into_raw`) kullanımı referans sayımlı UI-thread güvenli `CtxSlot<T>` yapısına taşındı.
- **Dönen Uygulama Günlüğü (`logs/app.log`), Sır Temizleme & Tek Tık Hata Raporu:** 1 MB × 3 dosyalı günlük rotasyonu, `crash.log` boyut sınırı, otomatik API anahtarı / Bearer token gizleme ve tepsi menüsünden sırları temizlenmiş tek `.zip` hata raporu oluşturma (`Hata Raporu Oluştur` / `Log Klasörünü Aç`).
- **Python Dublaj Köprüsü Bekleme Koruması (60 sn Backoff):** `ai_dublaj.py` başlatılamadığında her cümlede 6 sn beklemek yerine anında dahili Windows WinRT sesine geçer.
- **Tedarik Zinciri & Mimari Dokümantasyon:** `rust-toolchain.toml`, CycloneDX SBOM (`gta5-online-tr-sbom.cdx.json`), OpenSSF Scorecard, SHA-kilitli GitHub Actions, GitHub Discussions ve [ARCHITECTURE.md](ARCHITECTURE.md).

## v1.8.0
- **Canlı Oyun Sesi Altyazı Köprüsü (WASAPI Loopback + Whisper STT — Beta):** Altyazısız telsiz konuşmaları veya NPC seslerini oyunun sürecine dokunmadan Windows WASAPI Loopback üzerinden dinleyip RMS ses etkinliği algılama (VAD) ve SHA-256 doğrulamalı yerel CPU `faster-whisper` (`scripts/ai_stt.py`, 0 VRAM) ile canlı çevrilmiş altyazıya dönüştürür.
- **Modüler UI Mimarisi (`src/ui/{mod,tray,panel,dialogs}.rs`) & Tam `TR / EN` Çeviri:** 4.773 satırlık tekil arayüz dosyası 4 temiz modüle bölündü ve tüm pencereler (Kontrol Paneli, Hızlı Sohbet, Soygun & Sayaçlar, API Ayarları, Sözlük, Geçmiş, Not Defteri, Oturum Kazancı ve Kurulum Sihirbazı) eksiksiz Türkçe / İngilizce dil desteğine kavuştu.
- **HTTP İstemcisi Modernizasyonu (`ureq 3` + Yerel Windows SChannel TLS):** `ureq 2 → 3` geçişi ile modern HTTP/TLS yığını, Windows sistem sertifika deposu entegrasyonu ve daha hafif ikili boyutu.
- **Akıllı Dependabot Yapılandırması:** `windows` crate'inin kırıcı `0.x` ara sürüm PR gürültüsü filtrelenirken güvenlik güncellemeleri aktif tutuldu.

## v1.7.0
- **Evrensel OpenAI-Uyumlu LLM Çeviri Motoru:** Groq, Gemini OpenAI uç noktası, OpenRouter, DeepSeek, ChatGPT ve yerel LM Studio desteği (3 cümle bağlam + maskeli API anahtarı, ZIP yedeğinden otomatik silinir).
- **Akıllı Renk İzolasyonlu Çift-Geçiş OCR Konsensüsü:** Parlak gökyüzü, far ışığı veya patlama sahnelerinde beyaz/canlı oyun altyazı renklerini yumuşak anti-aliased filtreyle izole ederek 0 MB ek yükle ikinci OCR geçişi yapıp en kaliteli sonucu seçer.
- **Çoklu Kaynak OCR Dili:** Windows'ta kurulu tüm WinRT OCR dilleri (`en-US`, `ja`, `ru`, `de`, `es`, `fr`, `ko`, `zh-Hans`…) dinamik olarak menüden seçilebilir.
- **Pano İzleyici Modu (`Ctrl+C` Otomatik Çeviri):** 0 CPU (`GetClipboardSequenceNumber`) ile kopyalanan metinleri anında altyazı katmanında çevirme.
- **Topluluk Sözlüğü İçe/Dışa Aktarma (`.json`):** Oyunlara özel terim paketlerini mevcut sözlüğü ezmeden birleştirme ve dışa aktarma.
- **Pencereli Modda Oyun Penceresi Takibi:** Pencereli modda oyun taşındığında çeviri bölgeleri otomatik olarak yeni pencere konumuna uyum sağlar.

## v1.6.0
- **Çoklu Oyun Desteği (`Hedef Oyun`):** `GTA 5 / GTA Online` yanında **Red Dead Redemption 2 / Red Dead Online** (özel konuşmacı ve deyimlerle) ve **Evrensel Mod (Herhangi Bir Oyun/Pencere)** eklendi.
- **Tekil Kısayolları Aç / Kapat:** 9 küresel kısayoldan herhangi birini (örn. yanlışlıkla kapatmayı önlemek için `Q`) tek tek etkinleştirme veya devre dışı bırakma.
- **Tam Çift Dilli Arayüz (`TR` / `EN`) & `README.en.md`:** Kontrol Paneli, tepsi menüsü ve uluslararası kullanıcılar için eksiksiz İngilizce dokümantasyon ([README.en.md](README.en.md)).
- **GitHub Actions Modernizasyonu:** `actions/checkout@v7`, `actions/attest-build-provenance@v4` ve `softprops/action-gh-release@v3` ile sıfır Node.js 20 uyarısı.

## v1.5.0
- **Bağlam Farkındalıklı Çeviri (Son 3 Cümle):** DeepL (`context` parametresi) ve Ollama (diyalog geçmişi istemi) artık önceki 3 altyazı cümlesini dikkate alarak daha doğal çeviri üretir.
- **Geçmişten Çeviri Düzelt & Önbelleğe Kilitle:** Çeviri Geçmişi penceresinden tek tıkla yanlış çeviriyi düzeltip yerel önbelleğe kilitleme (0 ms).
- **Dinamik Okuma Süresi & 2 Satırlı Altyazı Geçmişi:** Uzun diyaloglar kelime sayısına göre daha uzun ekranda kalır; opsiyonel 2 satırlı altyazı şeridi (`‹ Önceki` + `Yeni`).
- **Dahili Windows WinRT TTS için `telaffuz.json` Desteği:** `"Oppressor Mk II"`, `"Cayo Perico"`, `"SecuroServ"` gibi GTA terimleri 0 ms yerel Windows sesinde bile düzgün telaffuz edilir.
- **Tek Tık Masaüstü Kısayol Oluşturucu (`--launch-online` / `--launch-story`):** Temiz GTA Online (+ Canlı Çeviri) ve Modlu Hikaye Modu için yerel Windows `.lnk` masaüstü kısayolları.
- **10 Özelleştirilebilir Hızlı Sohbet Şablonu & Oturum Kazanç Takipçisi (`oturum_kazanc.json`):** Kendi İngilizce GTA Online lobi mesajlarınızı 10 slota kaydedin ve günlük soygun/satış gelirlerinizi takip edin.

## v1.4.0
- **Özelleştirilebilir Soygun Hesaplayıcı & 6 Cooldown Sayacı:** Ana/ikincil ganimet, Hard Mode (+%10), kesinti (%) ve 4 oyuncu payı giriş alanları; Cayo Solo/Ekip, Gece Kulübü, Bunker, Asit Lab ve Şans Çarkı için ayrı başlatma ve sıfırlama düğmeleri.
- **Oyun İçi Not Defteri (`gta_notlar.txt`):** Uygulama içinden görev/soygun notları alma, kaydetme ve panoya kopyalama.
- **Yedekten Geri Yükle (`.zip`):** Windows dosya seçici ile ayar yedeğini tek tıkla geri yükleme.
- **Altyazı Yazı Tipi & Renk Temaları:** `Segoe UI`, `Bahnschrift`, `Arial`, `Consolas` fontları; `Klasik Beyaz`, `GTA Sarısı` ve `Yüksek Kontrast (Erişilebilirlik)` temaları.
- **Özelleştirilebilir Kısayol Tuş Grubu (`Hotkeys`):** `Ctrl+Alt`, `Ctrl+Shift` veya `Alt+Shift` seçimi ve canlı çakışma bildirimi.
- **125+ Hazır GTA Online Deyimi (0 ms) & Arayüz Dili (`TR` / `EN`):** Cayo Perico, Diamond Casino, Agency, Acid Lab, Salvage Yard, Garment Factory ve Cluckin' Bell deyimleri + İngilizce arayüz desteği.
- **Winget Manifesti & SignPath Hazırlığı:** Her sürümde otomatik `agesdnd.GTA5OnlineTR.yaml` üretimi ve [docs/SIGNPATH.md](docs/SIGNPATH.md) kod imzalama politikası.

## v1.3.0
- **Ekranda Çoklu Bölge Sürükle & Boyutlandır:** Tüm aktif bölgeleri aynı anda fareyle taşıyıp sağ-alt tutamaçtan boyutlandırma (`ENTER` kaydet, `ESC` iptal).
- **Hazır Profiller:** *Hikaye & Soygun Odaklı*, *Online Serbest Dolaşım* ve *Yayın & Tam Gizlilik* tek tık önayarları.
- **API & Motor Ayarları Penceresi:** Şifreli DeepL API anahtarı girişi, LibreTranslate URL, Ollama model tarama, kutu opaklığı (`%50–%100`) ve arka planda motor testi.
- **Özel Sözlük Düzenleyici & Geçmiş Dışa Aktarma:** `sozluk.json` için arayüz içi ekle/sil penceresi; kaydırılabilir Çeviri Geçmişi penceresi + panoya kopyalama + `.txt` dışa aktarma.
- **Canlı Performans Metrikleri:** İstek sayısı, önbellek/deyim isabet yüzdesi ve ortalama ağ gecikmesi (ms) Tanılama ekranına eklendi.

## v1.2.1
- **Sıfır Güvenlik Açığı Tedarik Zinciri:** `zip 2.6.1` (6 RustSec açığı) ve `chrono` (bakımsız crate) tamamen kaldırılıp saf Rust PKZIP (CRC-32) ve yerel Win32 `GetLocalTime` ile değiştirildi (`3.58 MB`).
- `cargo-deny` (`advisories`, `licenses`, `bans`, `sources`) CI üzerinde %100 yeşil.

## v1.2.0
- **Tedarik Zinciri & Doğrulanabilir Derlemeler:** `deny.toml`, `.github/dependabot.yml`, `SECURITY.md` ve `actions/attest-build-provenance@v2` (SLSA attestation).
- **Sertleştirilmiş Python Dublaj Köprüsü:** Gömülü SHA-256 doğrulama ve CWD dışı güvenilir `python.exe` çözümleme.
- **Gizlilik Modu (`OllamaOnly`) & Oyuncu Adı Maskeleme:** Çevrimdışı yerel Ollama modu + sohbet/bildirimde oyuncu adlarını `[Oyuncu]` ile maskeleme.
- **Resmi Çeviri Motorları:** DeepL API (Free/Pro) ve kendi barındırılan LibreTranslate desteği (ZIP yedeklerinde sır temizleme).

## v1.1.1
- Kontrol Paneli deadlock düzeltmesi, `PerMonitorV2` DPI manifesti, arka plan çeviri/dublaj işçileri, bölgesel DXGI `CopySubresourceRegion` + HDR tespiti, `crash.log` & watchdog, Özel Tam Ekran uyarısı.

## v1.1.0
- Gömülü uygulama simgesi, fareyle bölge seçici (`Ctrl+Alt+R`), anlık menü çevirisi (`Ctrl+Alt+T`), sinematik kutusuz altyazı, 35+ konuşmacı renk/cinsiyet algılama, 9 hedef dil, ultrawide/çoklu monitör desteği, otomatik başlatma ve GitHub güncelleme kontrolü.

## v1.0.0 — v1.0.1
- Saf Rust Win32/WinRT/WASAPI ilk açık kaynak sürüm (`DrawTextW` boş dilim düzeltmesi, koyu tema, `TPM_RETURNCMD` tepsi menüsü).
