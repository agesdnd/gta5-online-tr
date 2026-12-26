# GTA 5 Online TR — Canlı Türkçe Çeviri, AI Dublaj & Güvenli Mod Geçişi

[![CI](https://img.shields.io/badge/Rust-Windows%20Native-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Anti-Cheat Safe](https://img.shields.io/badge/BattlEye-%250%20Ban%20Riski-brightgreen.svg)](#güvenlik-ve-anti-hile-garantisi)

**GTA 5 Online** için **Rust** ile geliştirilmiş, **%100 anti-hile güvenli**, açık kaynaklı, tek dosyalık (~3 MB) canlı 5-bölge OCR Türkçe çeviri, sesli dublaj ve Online ↔ Modlu Hikaye geçiş aracı.

> **English Summary:** A lightweight, 100% BattlEye-safe, pure-Rust Windows `.exe` for GTA 5 Online providing 5-zone real-time WinRT OCR Turkish translation, smart anti-repetition Turkish voice dubbing with WASAPI audio ducking, Quick Chat (TR→EN), Heist Cut Calculator, Cooldown Timers, and a transactional Online ↔ Modded Story switcher — zero game memory access, zero DLL injection, zero VRAM overhead.

---

## Özellikler

* **5-Bölge Canlı Ekran Çevirisi (WinRT OCR):**
  1. **Alt Altyazılar** (görev hedefleri ve karakter diyalogları)
  2. **Sol Üst Yönergeler** (`HUD Kutu Filtresi` ile 3D tabela parazitini engeller)
  3. **Sol Alt Bildirimler** (mini harita üstü SecuroServ / etkinlik bildirimleri)
  4. **Oyun İçi Sohbet** (isteğe bağlı)
  5. **Telefon / Mesajlar** (2x büyütmeli küçük metin desteği)
* **Akıllı Çeviri Kalitesi:**
  * 40+ hazır **GTA Online oyun Türkçesi deyim sözlüğü** (0 ms — ör. `Lose the Cops` → *Polislerden kurtul*, `Scope out the island` → *Adada keşif yap*).
  * **Kalıcı disk önbelleği** (`ceviri_onbellek.json`) ile sık geçen cümlelerde **0 ms** anında çeviri.
  * **Google Translate → MyMemory → Yerel Ollama (CPU-Only, 0 VRAM)** otomatik yedekleme.
  * 3D sahne/HUD gürültü filtresi, Türkçe yankı koruması ve Pause Menüsü susturma.
* **Hibrit AI Türkçe Dublaj & WASAPI Ses Kısma:**
  * **Dahili Windows Tolga (0 ms)** — ek kurulum gerektirmez.
  * **Opsiyonel Piper Yerel AI (~90 ms, çevrimdışı) & Edge Bulut AI** (`scripts/ai_dublaj.py`).
  * **Akıllı Tekrar Engeli:** `"Davis'e git"` gibi görev hedefleri ekranda kalsa bile sürekli tekrar okunmaz; istenirse *"Kısa Görev Hedeflerini Seslendirme"* seçeneğiyle yalnızca diyaloglar okunur.
  * **Audio Ducking:** Dublaj konuşurken GTA 5 sesini Windows ses mikseri üzerinden geçici olarak %35'e kısar, bitince geri açar.
* **GTA Online Yardımcı Araçlar:**
  * **Hızlı Sohbet (`Ctrl+Alt+Y`):** Türkçe yaz → doğal oyun İngilizcesi otomatik panoya kopyalanır + 5 hazır lobi şablonu.
  * **Soygun Payı Hesaplayıcı & Cooldown Sayaçları (`Ctrl+Alt+N`):** Cayo Perico, Diamond Casino, Gece Kulübü, Bunker, Asit Laboratuvarı ve Şans Çarkı sayaçları.
  * **GTA 5 Mod Geçişi (Online ↔ Modlu Hikaye):** Tek tıkla modları güvenle yedekler (`Online Güvenlik Kilidi` + hata durumunda otomatik geri alma).
  * **ZIP Yedekleme & Geri Yükleme.**

---

## Güvenlik ve Anti-Hile Garantisi

Bu uygulama **GTA 5 sürecine veya dosyalarına asla müdahale etmez** (Online modda):
* `OpenProcess`, bellek okuma/yazma, DLL enjeksiyonu veya DirectX hook **kullanmaz**.
* Yalnızca standart Windows API'lerini kullanır:
  * Ekran görüntüsü: `GDI BitBlt` + `WDA_EXCLUDEFROMCAPTURE`
  * Pencere kontrolü: `GetForegroundWindow` / `EnumWindows` (yalnızca pencere başlığı)
  * Ses kısma: `WASAPI IAudioSessionControl2` (yalnızca ses oturum kimliği)
* Açık kaynaklıdır; tüm kaynak kod `src/` altında incelenebilir.

---

## Kısayollar

| Kısayol | İşlev |
| :--- | :--- |
| `Ctrl + Alt + M` | Kontrol Panelini Aç (veya tepsi simgesine çift tık) |
| `Ctrl + Alt + Y` | Hızlı Sohbet (Türkçe → İngilizce kopyala) |
| `Ctrl + Alt + N` | Soygun Payı Hesaplayıcı & Cooldown Sayaçları |
| `Ctrl + Alt + D` | AI Türkçe Dublaj Aç / Kapat |
| `Ctrl + Alt + H` | Çeviri Geçmişi (Son 30) |
| `Ctrl + Alt + P` | Çeviriyi Duraklat / Devam Et |
| `Ctrl + Alt + Q` | Programı Kapat |

---

## Kurulum ve Çalıştırma

### 1. Hazır Sürüm (Önerilen)
1. [Releases](../../releases) sayfasından son `gta5-online-tr-windows-x64.zip` paketini indirin ve bir klasöre çıkarın.
2. En yüksek OCR doğruluğu için Windows Ayarları → Dil bölümünden **İngilizce (ABD / en-US)** dil paketinin kurulu olduğundan emin olun.
3. `gta5-online-tr.exe` dosyasına çift tıklayın; uygulama sistem tepsisine yerleşir.

### 2. Kaynak Koddan Derleme
Gereksinimler: **Windows 10/11 (x64)** ve **Rust (MSVC toolchain)**

```powershell
git clone https://github.com/agesdnd/gta5-online-tr.git
cd gta5-online-tr
cargo test
cargo build --release
```

Derlenen tek dosya: `target\release\gta5-online-tr.exe`

### Komut Satırı Seçenekleri (CLI)
```powershell
gta5-online-tr.exe --selftest   # OCR, WASAPI ses oturumları ve metin filtre testi
gta5-online-tr.exe --status     # GTA 5 klasörünün Online / Modlu durumunu göster
gta5-online-tr.exe --online     # Modları yedekleyip Temiz Online moduna geç
gta5-online-tr.exe --story      # Yedekteki modları Hikaye Modu için geri yükle
```

---

## Katkıda Bulunma

Yeni GTA deyimleri eklemek, OCR filtrelerini geliştirmek, yeni dil desteği eklemek veya arayüzü iyileştirmek için Pull Request gönderebilirsiniz. Ayrıntılar için [CONTRIBUTING.md](CONTRIBUTING.md) dosyasına bakın.

## Lisans

[MIT License](LICENSE) — Özgürce kullanabilir, değiştirebilir ve dağıtabilirsiniz.
