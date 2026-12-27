# Architecture — GTA 5 Online TR

This document describes the module layout, threading model, data flow, and security invariants of `gta5-online-tr`.

## Module Map

| Module | Responsibility |
| :--- | :--- |
| `src/main.rs` | Entry point, CLI flags (`--selftest`, `--selftest-net`, `--status`, `--online`, `--story`, `--launch-*`), panic hook, watchdog, scanner loop, translation & dubbing worker dispatch. |
| `src/capture.rs` | Regional DXGI Desktop Duplication with HDR-aware GDI `BitBlt` fallback, WinRT OCR (`Windows.Media.Ocr`), foreground/window bounds tracking, exclusive fullscreen detection, dark HUD box heuristic. |
| `src/gta_text.rs` | Multi-language OCR text sanitization, 3D-world noise rejection, OCR quality scoring, 125+ curated 0 ms GTA/RDR2 idioms, speaker color/gender recognition, online player-name masking, translation polishing. |
| `src/translate.rs` | Translation pipeline: player-name masking → curated idioms → namespaced disk cache → universal OpenAI-compatible LLM / DeepL / LibreTranslate / Google / MyMemory / local CPU Ollama (`ureq 3` + native Windows SChannel TLS), 3-line rolling dialogue context, latency/cache metrics. |
| `src/audio.rs` | Native Windows WinRT TTS (`telaffuz.json` phonetics), SHA-256 verified Python dubbing bridge (`scripts/ai_dublaj.py`) with 60 s spawn failure backoff, WASAPI session audio ducking, rolling speech deduplicator. |
| `src/stt.rs` | Optional two-thread Live Game Audio Speech-to-Text bridge: WASAPI Loopback capture (2 s ring buffer) + RMS VAD feeding a separate transcriber thread owning the SHA-256 verified `scripts/ai_stt.py` (`faster-whisper`, 0 VRAM), automatic `.en` model fallback for non-English languages, isolated `"Voice"` job key. |
| `src/overlay.rs` | 5 click-through, top-most `WDA_EXCLUDEFROMCAPTURE` subtitle/HUD overlay windows with cinematic outlined rendering, themes, and custom fonts. |
| `src/snip.rs` | Interactive fullscreen multi-zone move/resize editor and one-shot screen snip translator (`Ctrl+Alt+T`). |
| `src/config.rs` | `AppConfig` schema, atomic JSON persistence with DPAPI key encryption, monitor/ultrawide scaling, pure-Rust PKZIP backup/restore & scrubbed bug-report packager, Windows Startup registry helper. |
| `src/secrets.rs` | Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`, CurrentUser scope) wrapper + self-contained RFC 4648 base64 codec. |
| `src/applog.rs` | Size-rotated (`1 MB × 3`) application logger (`logs/app.log`) with automatic secret and Bearer/API-key scrubbing. |
| `src/tools.rs` | 4-player Heist Cut Calculator, 6 persistent Cooldown Timers, Session Earnings Tracker, Translation History, Win32 local date/time helpers. |
| `src/mod_switcher.rs` | Transactional Online ↔ Modded Story switcher with online lock guard and Windows `.lnk` desktop shortcut generator (`IShellLinkW`). |
| `src/updater.rs` | Non-invasive GitHub Releases version check (never auto-downloads or auto-executes binaries). |
| `src/ui/` | Modular Win32 UI: `mod.rs` (shared state, `CtxSlot<T>` UI-thread-safe dialog slots, setup wizard, helpers), `tray.rs` (system tray, hotkeys, menus, diagnostics, bug report), `panel.rs` (Control Panel, Quick Chat, Heist/Cooldowns), `dialogs.rs` (API Settings, Glossary, History, Notes, Session Tracker). |

## Thread Model

1. **UI / Tray Thread (`main`):** Runs the Win32 message loop, owns the tray icon, hotkeys, all 5 overlay windows, and all Win32 dialog windows (`CtxSlot<T>` is strictly UI-thread-only). Never blocks on network, OCR, or audio I/O.
2. **Scanner Thread (`scanner_watchdog` → `scanner_loop`):** Polls active screen zones (DXGI / GDI), runs WinRT OCR, debounces text, monitors cooldowns, clipboard watcher, and Voice subtitle hide deadlines. Protected by `catch_unwind` watchdog (up to 10 automatic restarts).
3. **Translation Worker Thread (`spawn_translate_worker`):** Consumes `TranslateJob`s, calls `Translator`, drops stale generations (`zone_gens`), posts `UiEvent::ShowZone` to UI, and queues dubbing jobs.
4. **Dubbing Worker Thread (`spawn_dub_worker`):** Consumes `DubJob`s (draining stale queued lines), synthesizes speech via WinRT or Python worker, and plays audio with WASAPI ducking.
5. **STT Capture & Transcriber Threads (`stt::spawn_stt_thread`):** Idle (zero handles/processes) while disabled. When enabled, the capture thread drains WASAPI Loopback continuously and pushes speech utterances over a bounded `sync_channel(2)` to the transcriber thread so Whisper inference never drops audio frames.
6. **One-Shot Background Tasks:** Non-blocking startup/manual GitHub update check and API Settings engine test.

## Data Flow

```mermaid
flowchart LR
    Screen["Game Screen (DXGI / GDI)"] --> OCR["WinRT OCR + Dual-Pass Consensus"]
    Audio["System Audio (WASAPI Loopback)"] --> VAD["RMS VAD + Sync Channel"]
    VAD --> Whisper["faster-whisper CPU (ai_stt.py)"]
    OCR --> Sanitizer["Sanitizer & Debouncer"]
    Whisper --> Translate["Translation Worker (Cache / Idioms / LLM / DeepL / Google / Ollama)"]
    Sanitizer --> Translate
    Translate --> Overlay["UI Thread: Click-Through Overlays"]
    Translate --> Dub["Dubbing Worker (WinRT / Piper / Edge + WASAPI Ducking)"]
    Translate --> History["History & Cache"]
```

## Security Invariants

1. **Zero Game Process Intrusion:** No `OpenProcess`, `ReadProcessMemory`, `WriteProcessMemory`, DLL injection, or DirectX/Vulkan hooks. Capture, focus detection, and audio ducking use strictly external Windows APIs.
2. **Encrypted Secrets at Rest:** `deepl_api_key` and `llm_api_key` are encrypted with Windows DPAPI (`CurrentUser`) before writing `altyazi_ayar.json`, scrubbed from `logs/app.log`, `crash.log`, diagnostics, settings ZIP backups, and bug report archives.
3. **Verified External Helper Scripts:** Both `scripts/ai_dublaj.py` and `scripts/ai_stt.py` are verified against embedded SHA-256 digests before execution, and `python.exe` is resolved strictly outside the app/working directory to prevent binary hijacking.
4. **No Auto-Execution on Update:** The updater only checks GitHub Releases metadata and opens the browser when requested by the user.
5. **Verifiable Supply Chain:** `cargo-deny` (advisories, licenses, bans, sources), SHA-pinned GitHub Actions, `rust-toolchain.toml`, CycloneDX SBOM, OpenSSF Scorecard, `SHA256SUMS.txt`, and SLSA Build Provenance attestations.
