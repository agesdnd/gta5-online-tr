# GTA 5 Online TR — Real-Time External OCR Translator, AI Dubbing & Safe Mod Switcher

[![CI](https://github.com/agesdnd/gta5-online-tr/actions/workflows/ci.yml/badge.svg)](https://github.com/agesdnd/gta5-online-tr/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/agesdnd/gta5-online-tr/badge)](https://scorecard.dev/viewer/?uri=github.com/agesdnd/gta5-online-tr)
[![Latest Release](https://img.shields.io/github/v/release/agesdnd/gta5-online-tr?color=22c55e&label=Download)](https://github.com/agesdnd/gta5-online-tr/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-Windows%20Native-orange.svg)](https://www.rust-lang.org/)

[**🇹🇷 Türkçe README**](README.md) · [**⬇ Download Latest Release**](https://github.com/agesdnd/gta5-online-tr/releases/latest) · [**🏛 Architecture**](ARCHITECTURE.md) · [**🛡 Security Policy**](SECURITY.md) · [**📜 Changelog**](CHANGELOG.md)

A lightweight (~3.0 MB), pure-Rust Windows desktop utility designed with a **strictly external, non-intrusive architecture** (zero `OpenProcess`, zero memory reads/writes, zero DLL injection, zero DirectX hooks, zero VRAM overhead). Built for **GTA 5 / GTA Online**, **Red Dead Redemption 2 / RDO**, and **any windowed/borderless game**!

---

## Key Features (`v1.10.0`)

### Screenshots

| Control Panel (`Ctrl+Alt+M`) | Visual Sliders & Hotkey Rebinding |
| :---: | :---: |
| ![Control Panel](docs/screenshots/panel.png) | ![Visual Sliders](docs/screenshots/visuals.png) |
| **Heist Cut Calculator & 6 Timers (`Ctrl+Alt+N`)** | **Quick Chat (`Ctrl+Alt+Y`)** |
| ![Heist & Timers](docs/screenshots/heist.png) | ![Quick Chat](docs/screenshots/quickchat.png) |

* **Visual Sliders (Live Preview) & Full Hotkey Rebinding:**
  * Adjust Opacity (`50–100%`), Font Scale (`70–160%`), and Subtitle Read Hold Time (`50–200%`) live with native Win32 trackbars, and rebind all 9 hotkey letters (`A-Z`/`0-9`) with conflict validation.
* **OBS Streamer Output (`yayin/altyazi.txt` + `.srt`) & XInput Gamepad Combos:**
  * **OBS Setup:** Enable *OBS Stream Subtitle Output* in the tray menu → OBS **Text (GDI+)** → **Read from file** → select `yayin/altyazi.txt` (simultaneously records timestamped `yayin/altyazi_YYYYMMDD.srt`).
  * **Gamepad (XInput, opt-in):** Hold `Back/View` + `DPad-Up` (Pause), `DPad-Down` (Snip), `X` (Dubbing), `Y` (Quick Chat), or `B` (Control Panel).
* **LLM Glossary Enforcement, OCR Quality Gate & `--bench-ocr`:**
  * Automatically injects matching `sozluk.json` terms into OpenAI-compatible LLM & Ollama prompts, drops low-confidence OCR noise via `ocr_min_quality`, and includes a 100+ line regression corpus + `--bench-ocr <dir>` CER benchmark.
* **Community UI Language Packs (`lang/*.json`):**
  * Translate the entire interface into any language by copying [lang/template.json](lang/template.json) ([lang/README.md](lang/README.md)).
* **Windows DPAPI Encrypted API Keys, Rotating Logs & 1-Click Bug Report:**
  * DeepL and LLM API keys are encrypted at rest via CurrentUser Windows DPAPI (auto-migrating legacy plaintext); size-rotated `logs/app.log` automatically scrubs secrets/tokens, and a 1-click tray action packages a scrubbed `.zip` bug report.
* **Non-Blocking Dual-Thread STT, `--selftest-net` & Safe Dialog Slots (`CtxSlot`):**
  * WASAPI Loopback capture (2 s ring buffer) and Whisper transcription run on decoupled threads with automatic multilingual model selection and an isolated `"Voice"` subtitle channel; `--selftest-net` verifies real HTTPS endpoints over native Windows SChannel TLS.
* **Hardened Supply Chain & Architecture Docs:**
  * CycloneDX SBOM (`gta5-online-tr-sbom.cdx.json`), OpenSSF Scorecard, SHA-pinned GitHub Actions, `rust-toolchain.toml`, and [ARCHITECTURE.md](ARCHITECTURE.md).
* **Live Game Audio Subtitles — WASAPI Loopback + Local Whisper STT (Beta):**
  * Captures system audio externally via Windows WASAPI Loopback (zero game process/DLL touch, 100% BattlEye-safe) with RMS Voice Activity Detection and a SHA-256 verified local CPU `faster-whisper` bridge (`scripts/ai_stt.py`, 0 VRAM) to translate unsubtitled radio/NPC voice lines live.
* **Complete Bilingual UI (`TR` / `EN`) & Modular UI Architecture (`src/ui/`):**
  * Every single dialog (Control Panel, Quick Chat, Heist & Cooldowns, API Settings, Glossary, History, Notes, Session Tracker, Setup Wizard) and tray menu switches cleanly between Turkish and English.
* **Modern `ureq 3` + Native Windows SChannel TLS:**
  * Smaller, faster HTTPS client using the native Windows system certificate store with zero C/OpenSSL/CMake build dependencies.
* **Universal OpenAI-Compatible LLM Backend:** Plug in **Groq**, **Gemini**, **OpenRouter**, **DeepSeek**, **ChatGPT**, or local **LM Studio** alongside DeepL, LibreTranslate, Google, MyMemory, and local CPU Ollama (with 3-line dialogue context & automatic secret scrubbing in backups).
* **Dual-Pass Color-Isolated OCR Consensus & Multi-Source OCR Languages:** Smooth anti-aliased subtitle color isolation rescues bright/cluttered scenes with zero extra RAM; dynamically supports any installed Windows WinRT OCR language (`en-US`, `ja`, `ru`, `de`, `es`, `fr`, `ko`, `zh-Hans`, etc.).
* **Clipboard Watcher (`Ctrl+C`), Shareable Community Dictionaries & Windowed-Mode Tracking:** Optional zero-CPU clipboard translation, 1-click `.json` glossary import/merge & export, and automatic zone tracking when dragging windowed games.
* **5-Zone Real-Time WinRT OCR + Regional DXGI GPU Capture (with HDR-aware GDI Fallback):**
  * Independently translates Bottom Subtitles, Top-Left Help Prompts (with HUD box noise filter), Bottom-Left Feed, In-Game Chat, and Phone Messages (1.85x upscaling).
* **Multi-Game Support (`GTA 5`, `RDR2 / RDO`, `Universal Any-Window`):**
  * Built-in speaker color/gender recognition and curated 0 ms idioms for GTA Online (125+ phrases) and Red Dead Redemption 2.
* **9 Target Languages + Bilingual UI (`TR` / `EN`):**
  * Translate into `tr`, `en`, `de`, `es`, `fr`, `pt`, `ru`, `pl`, or `ar` with per-language persistent disk caching.
* **Context-Aware Translation & Official Backends:**
  * Supports **DeepL API** (Free `:fx` & Pro, using official `context` parameter), self-hosted **LibreTranslate**, **Google Translate**, **MyMemory**, and **local CPU Ollama** (`0 VRAM`).
  * **Privacy Mode (`OllamaOnly`):** Zero cloud calls — 100% offline local translation.
  * **Online Player-Name Masking:** Automatically replaces online player handles in Chat/Feed with `[Oyuncu]` before cloud requests.
* **Interactive Multi-Zone Move & Resize Editor + Themes:**
  * Drag and resize all 5 capture zones live on screen, switch fonts (`Segoe UI`, `Bahnschrift`, `Arial`, `Consolas`), color themes (`Classic White`, `GTA Yellow`, `High Contrast`), cinematic borderless outlined subtitles, dynamic read hold time, and 2-line subtitle history.
* **Hybrid AI Dubbing & WASAPI Audio Ducking:**
  * Built-in 0 ms Windows WinRT TTS (with `telaffuz.json` pronunciation fixes) + optional SHA-256 verified local **Piper AI** / **Edge Neural** Python bridge + automatic game audio ducking.
* **GTA Online Companion Suite:**
  * Custom 4-player Heist Cut Calculator & 6 Cooldown Timers, Session Earnings Tracker, Game Notes Pad, 10 customizable Quick Chat slots, History Cache Override (pin corrections at 0 ms), ZIP backup/restore (secrets automatically scrubbed), and transactional Online ↔ Modded Story mode switcher with 1-click desktop shortcuts.
* **Verifiable Supply Chain:**
  * Zero known RustSec advisories (`cargo-deny` enforced in CI), `SHA256SUMS.txt`, SLSA Build Provenance (`gh attestation verify`), and auto-generated Winget manifest (`agesdnd.GTA5OnlineTR.yaml`).

---

## Quick Start

1. Download `gta5-online-tr-windows-x64.zip` from [**Releases**](https://github.com/agesdnd/gta5-online-tr/releases/latest) and extract it.
2. Run `gta5-online-tr.exe` — it sits quietly in your Windows system tray.
3. Right-click the tray icon → **Görünüm, Kısayollar & OCR → Interface Language → English** (or select your target language under **Target Language**).
4. Set your game display mode to **Windowed Borderless** so overlays render smoothly on top.

### Verify Release Integrity
```powershell
Get-FileHash .\gta5-online-tr.exe -Algorithm SHA256
gh attestation verify .\gta5-online-tr.exe --owner agesdnd
```

### Build from Source (Windows x64)
```powershell
git clone https://github.com/agesdnd/gta5-online-tr.git
cd gta5-online-tr
cargo test
cargo build --release
```

## Disclaimer & License

Independent open-source community project. Not affiliated with or endorsed by **Rockstar Games**, **Take-Two Interactive Software, Inc.**, or **BattlEye Innovations**. Licensed under the [MIT License](LICENSE).
