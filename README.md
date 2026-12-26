# GTA 5 Online TR — Canlı Çeviri, AI Dublaj & Güvenli Mod Geçişi

[![CI](https://github.com/agesdnd/gta5-online-tr/actions/workflows/ci.yml/badge.svg)](https://github.com/agesdnd/gta5-online-tr/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/agesdnd/gta5-online-tr?color=22c55e&label=Download)](https://github.com/agesdnd/gta5-online-tr/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-Windows%20Native-orange.svg)](https://www.rust-lang.org/)
[![BattlEye Safe](https://img.shields.io/badge/BattlEye-%250%20Ban%20Riski-brightgreen.svg)](#güvenlik-ve-anti-hile-garantisi)

**GTA 5 Online** için **Rust** ile yazılmış, **%100 anti-hile güvenli**, açık kaynaklı, tek dosyalık (~3 MB) canlı 5-bölge OCR çevirici, sinematik altyazı katmanı, hibrit AI dublaj ve Online ↔ Modlu Hikaye geçiş aracı.

[**⬇ Son Sürümü İndir (`Latest Release`)**](https://github.com/agesdnd/gta5-online-tr/releases/latest) · [**🐞 Hata Bildir**](../../issues/new?template=bug_report.yml) · [**💬 Yeni Deyim Öner**](../../issues/new?template=new_idiom.yml)

> **English Summary:** A lightweight, 100% BattlEye-safe, pure-Rust Windows `.exe` for GTA 5 Online featuring 5-zone real-time WinRT OCR translation (multi-language: `tr`, `de`, `es`, `fr`, `pt`, `ru`, `pl`, `ar`), optional borderless cinematic outlined subtitles, DXGI Desktop Duplication with GDI fallback, speaker color & gender detection, WASAPI audio ducking, interactive region picker (`Ctrl+Alt+R`), one-shot menu snip (`Ctrl+Alt+T`), Quick Chat, Heist Calculator, Cooldown Timers, GitHub update checks, Ultrawide/multi-monitor support, and a transactional Online ↔ Modded Story switcher — zero game memory access, zero DLL injection, zero VRAM overhead.

---

## v1.1.0 Yenilikler & Özellikler

* **5-Bölge Canlı Ekran Çevirisi (DXGI GPU → GDI Yedek + WinRT OCR):**
  * Alt Altyazılar, Sol Üst Yönergeler (`HUD Kutu Filtresi` ile 3D tabela paraziti engellenir), Sol Alt Bildirimler, Oyun İçi Sohbet ve Telefon / Mesajlar (2x büyütme).
* **Sinematik Kutusuz Altyazı Modu:**
  * Arka planda koyu kutu olmadan, kalın siyah kenarlıklı şeffaf harflerle GTA 5'in kendi stili gibi altyazı.
* **Konuşmacıya Göre Renk & Kadın/Erkek Ses Seçimi:**
  * `Imani`, `Agatha`, `Paige`, `Sessanta` (kadın) ve `Lester`, `Pavel`, `Franklin`, `Trevor`, `Agent 14` (erkek) gibi 35+ GTA karakterini tanıyıp vurgu rengini ve dublaj ses cinsiyetini otomatik eşleştirir.
* **Fareyle Bölge Seçici (`Ctrl+Alt+R`) & Anlık Menü Çevirisi (`Ctrl+Alt+T`):**
  * Herhangi bir bölgeyi sürükle-bırak ile ayarlayın veya oyun içi bilgisayar/etkileşim menüsünü tek seferlik kesip çevirin (otomatik panoya kopyalar).
* **Çoklu Hedef Dil Desteği (`Target Language`):**
  * `Türkçe`, `Deutsch`, `Español`, `Français`, `Português`, `Русский`, `Polski`, `العربية` — her dilin önbelleği ayrı tutulur.
* **Çoklu Monitör & Ultrawide (21:9 / 32:9) Otomatik Algılama:**
  * GTA 5 hangi monitörde açıksa onu izler; geniş ekranlarda 16:9 güvenli HUD alanını otomatik hesaplar.
* **Akıllı Çeviri Kalitesi:**
  * 40+ hazır **GTA Online oyun Türkçesi deyim sözlüğü** (`Lose the Cops` → *Polislerden kurtul.*), **2.500 cümlelik kalıcı disk önbelleği**, **Google → MyMemory → Ollama CPU (0 VRAM)** yedekleme ve 3D gürültü / Pause menüsü / Türkçe yankı korumaları.
* **Hibrit AI Dublaj & WASAPI Ses Kısma:**
  * Dahili Windows Yerel Ses (0 ms), opsiyonel **Piper Yerel AI** & **Edge Bulut AI** ([scripts/ai_dublaj.py](scripts/ai_dublaj.py)), `"Davis'e git"` tekrar okuma engeli ve konuşurken GTA sesini %35'e kısan **Audio Ducking**.
* **Kurulum Sihirbazı, Otomatik Başlatma & GitHub Güncelleme Kontrolü:**
  * Özel `.ico` uygulama simgesi, tek tık `Windows ile Otomatik Başlat`, sistem/OCR kontrol sihirbazı ve her sürümde otomatik **`SHA256SUMS.txt`** doğrulama dosyası.
* **GTA Online Yardımcı Araçlar:**
  * Hızlı Sohbet (`Ctrl+Alt+Y`), Soygun Payı Hesaplayıcı & Cooldown Sayaçları (`Ctrl+Alt+N`), Online ↔ Modlu Hikaye geçişi (`Online Güvenlik Kilidi`) ve ZIP yedekleme.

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

## Güvenlik ve Anti-Hile Garantisi

Online modda **GTA 5 sürecine, belleğine veya dosyalarına asla dokunulmaz**:
* `OpenProcess`, bellek okuma/yazma, DLL enjeksiyonu veya DirectX hook **kullanmaz**.
* Yalnızca standart Windows API'lerini kullanır: masaüstü yakalama (`DXGI` / `GDI BitBlt` + `WDA_EXCLUDEFROMCAPTURE`), pencere başlığı (`GetForegroundWindow` / `EnumWindows`) ve ses oturum kimliği (`WASAPI IAudioSessionControl2`).
* Her sürümle birlikte `SHA256SUMS.txt` yayınlanır; indirdiğiniz `.exe` dosyasını PowerShell'de `Get-FileHash gta5-online-tr.exe -Algorithm SHA256` ile doğrulayabilirsiniz.

---

## Kurulum ve Kaynak Koddan Derleme

### Hazır Sürüm
1. [**Releases**](https://github.com/agesdnd/gta5-online-tr/releases/latest) sayfasından `gta5-online-tr-windows-x64.zip` dosyasını indirip çıkarın.
2. `gta5-online-tr.exe` dosyasını çalıştırın; sistem tepsisine yerleşir.
3. İsterseniz sağ tık → **Kurulum Kontrolü / Sistem Sihirbazı** ile Windows `en-US` OCR paketini kontrol edin.

### Kaynak Koddan Derleme
```powershell
git clone https://github.com/agesdnd/gta5-online-tr.git
cd gta5-online-tr
cargo test
cargo build --release
```

### CLI Komutları
```powershell
gta5-online-tr.exe --selftest   # OCR, DXGI/GDI, WASAPI, konuşmacı ve filtre testi
gta5-online-tr.exe --status     # GTA 5 klasörünün Online / Modlu durumunu göster
gta5-online-tr.exe --online     # Modları yedekleyip Temiz Online moduna geç
gta5-online-tr.exe --story      # Yedekteki modları Hikaye Modu için geri yükle
```

## Katkıda Bulunma & Lisans

Katkılarınızı bekliyoruz! Ayrıntılar için [CONTRIBUTING.md](CONTRIBUTING.md) dosyasına bakın. Proje [MIT Lisansı](LICENSE) ile lisanslanmıştır.
