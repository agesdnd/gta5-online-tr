//! Optional Live Game Audio Speech-to-Text Bridge (WASAPI Loopback + RMS VAD + local Whisper).
//! Captures strictly from the Windows default audio render endpoint (`eRender` + `AUDCLNT_STREAMFLAGS_LOOPBACK`)
//! with zero game process memory access or DLL injection (100% BattlEye-friendly).
//!
//! Architecture:
//! - Capture thread: drains WASAPI Loopback (2 s ring buffer) and runs RMS VAD without ever blocking on Whisper.
//! - Transcriber thread: owns the SHA-256 verified `ai_stt.py` worker, rotates temp WAV files, and emits
//!   `TranslateJob` with `key = "Voice"` so STT never clobbers OCR subtitle generations.

use crate::audio::{resolve_trusted_python_exe, verify_script_sha256};
use crate::capture::is_target_foreground;
use crate::config::AppConfig;
use crate::gta_text::detect_speaker;
use crate::ui::{lock_safe, SharedState};
use crate::TranslateJob;
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::GUID;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};

/// Expected SHA-256 of the official `scripts/ai_stt.py` worker (LF normalized).
pub const EXPECTED_STT_SCRIPT_SHA256: &str =
    "79dde2cd6c06e9069d1c06d146be2a7a8f79254a555be60bc56cfe5c1ffa88d0";

const TARGET_SAMPLE_RATE: u32 = 16_000;
const VAD_RMS_THRESHOLD: f32 = 0.015;
const MIN_UTTERANCE_SAMPLES: usize = 10_400; // 0.65 s @ 16 kHz
const MAX_UTTERANCE_SAMPLES: usize = 76_800; // 4.80 s @ 16 kHz
const SILENCE_FLUSH_MS: u64 = 650;

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const SUBTYPE_IEEE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

/// Selects the appropriate Whisper model name for the source language:
/// strips `.en` suffix automatically when transcribing a non-English game language.
pub fn effective_stt_model(model: &str, lang2: &str) -> String {
    let trimmed = model.trim();
    if trimmed.is_empty() {
        return if lang2.eq_ignore_ascii_case("en") {
            "base.en".into()
        } else {
            "base".into()
        };
    }
    if !lang2.eq_ignore_ascii_case("en") {
        if let Some(base) = trimmed.strip_suffix(".en") {
            if !base.is_empty() {
                return base.to_string();
            }
        }
    }
    trimmed.to_string()
}

/// Computes normalized RMS amplitude in `0.0..=1.0` for 16-bit PCM mono samples.
pub fn compute_rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples
        .iter()
        .map(|&s| {
            let n = (s as f64) / 32768.0;
            n * n
        })
        .sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
}

/// Resamples interleaved float32 or pcm16 audio into 16 kHz mono `i16`.
pub fn downsample_to_16k_mono(
    raw: &[u8],
    channels: u16,
    src_rate: u32,
    is_float: bool,
    bits_per_sample: u16,
    out: &mut Vec<i16>,
) {
    let ch = channels.max(1) as usize;
    let src_rate = src_rate.max(8_000);
    let mut mono: Vec<f32> = Vec::new();

    if is_float && bits_per_sample == 32 {
        let frame_bytes = ch * 4;
        if frame_bytes == 0 {
            return;
        }
        let frames = raw.len() / frame_bytes;
        mono.reserve(frames);
        for f in 0..frames {
            let mut acc = 0.0f32;
            for c in 0..ch {
                let off = f * frame_bytes + c * 4;
                let sample =
                    f32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]);
                acc += sample;
            }
            mono.push((acc / ch as f32).clamp(-1.0, 1.0));
        }
    } else if bits_per_sample == 16 {
        let frame_bytes = ch * 2;
        if frame_bytes == 0 {
            return;
        }
        let frames = raw.len() / frame_bytes;
        mono.reserve(frames);
        for f in 0..frames {
            let mut acc = 0.0f32;
            for c in 0..ch {
                let off = f * frame_bytes + c * 2;
                let s = i16::from_le_bytes([raw[off], raw[off + 1]]);
                acc += (s as f32) / 32768.0;
            }
            mono.push((acc / ch as f32).clamp(-1.0, 1.0));
        }
    } else {
        return;
    }

    if mono.is_empty() {
        return;
    }

    if src_rate == TARGET_SAMPLE_RATE {
        out.extend(mono.into_iter().map(|s| (s * 32767.0).round() as i16));
        return;
    }

    let step = (src_rate as f64) / (TARGET_SAMPLE_RATE as f64);
    let out_len = ((mono.len() as f64) / step).floor() as usize;
    out.reserve(out_len);
    for i in 0..out_len {
        let pos = i as f64 * step;
        let idx = pos as usize;
        let frac = (pos - idx as f64) as f32;
        let s0 = mono[idx];
        let s1 = mono.get(idx + 1).copied().unwrap_or(s0);
        let interp = s0 + (s1 - s0) * frac;
        out.push((interp.clamp(-1.0, 1.0) * 32767.0).round() as i16);
    }
}

/// Encodes mono 16-bit PCM samples as a standard RIFF/WAVE file in memory.
pub fn encode_wav_pcm16(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let byte_rate = sample_rate * 2;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&riff_size.to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes()); // block align
    buf.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    buf
}

fn is_whisper_hallucination(text: &str) -> bool {
    let t = text.trim();
    if t.len() < 4 {
        return true;
    }
    let lower = t.to_lowercase();
    matches!(
        lower.as_str(),
        "thank you."
            | "thank you"
            | "thanks for watching."
            | "thanks for watching!"
            | "you"
            | "you."
            | "bye."
            | "bye"
            | "hmm."
            | "..."
            | "music"
            | "[music]"
            | "(music)"
    )
}

struct SttWorker {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
}

impl SttWorker {
    fn terminate(mut self) {
        let _ = writeln!(self.stdin, "EXIT");
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Utterance {
    samples: Vec<i16>,
    cfg: AppConfig,
}

fn find_stt_script(base_dir: &Path) -> Option<PathBuf> {
    [
        base_dir.join("scripts").join("ai_stt.py"),
        base_dir.join("ai_stt.py"),
    ]
    .into_iter()
    .find(|p| p.exists())
}

struct LoopbackCapture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    channels: u16,
    sample_rate: u32,
    is_float: bool,
    bits_per_sample: u16,
}

impl LoopbackCapture {
    fn start() -> Result<Self, String> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("WASAPI enumerator hatası: {e}"))?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|e| format!("Varsayılan ses aygıtı alınamadı: {e}"))?;
            let client: IAudioClient = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("IAudioClient açılamadı: {e}"))?;
            let mix_ptr: *mut WAVEFORMATEX = client
                .GetMixFormat()
                .map_err(|e| format!("GetMixFormat hatası: {e}"))?;
            if mix_ptr.is_null() {
                return Err("Mix format boş döndü".into());
            }

            let fmt = std::ptr::read_unaligned(mix_ptr);
            let tag = fmt.wFormatTag;
            let channels = fmt.nChannels;
            let sample_rate = fmt.nSamplesPerSec;
            let bits_per_sample = fmt.wBitsPerSample;
            let is_float = if tag == WAVE_FORMAT_IEEE_FLOAT {
                true
            } else if tag == WAVE_FORMAT_EXTENSIBLE && fmt.cbSize >= 22 {
                let ext = std::ptr::read_unaligned(mix_ptr as *const WAVEFORMATEXTENSIBLE);
                let sub = ext.SubFormat;
                sub == SUBTYPE_IEEE_FLOAT
            } else {
                false
            };

            let init_res = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                20_000_000, // 2 s ring buffer (100 ns units)
                0,
                mix_ptr,
                None,
            );
            CoTaskMemFree(Some(mix_ptr as *const _));
            init_res.map_err(|e| format!("WASAPI Loopback Initialize hatası: {e}"))?;

            let capture: IAudioCaptureClient = client
                .GetService()
                .map_err(|e| format!("IAudioCaptureClient alınamadı: {e}"))?;
            client
                .Start()
                .map_err(|e| format!("WASAPI Loopback Start hatası: {e}"))?;

            Ok(Self {
                client,
                capture,
                channels,
                sample_rate,
                is_float,
                bits_per_sample,
            })
        }
    }

    fn drain_into(&self, out_16k: &mut Vec<i16>) {
        unsafe {
            let block_align = (self.channels as usize) * ((self.bits_per_sample as usize) / 8);
            if block_align == 0 {
                return;
            }
            loop {
                let Ok(pkt_frames) = self.capture.GetNextPacketSize() else {
                    break;
                };
                if pkt_frames == 0 {
                    break;
                }
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;
                if self
                    .capture
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                    .is_err()
                {
                    break;
                }
                if num_frames > 0 {
                    if (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0 || data_ptr.is_null() {
                        let out_frames = ((num_frames as u64) * (TARGET_SAMPLE_RATE as u64))
                            .checked_div(self.sample_rate.max(1) as u64)
                            .unwrap_or(0) as usize;
                        out_16k.resize(out_16k.len() + out_frames, 0);
                    } else {
                        let byte_len = (num_frames as usize) * block_align;
                        let slice = std::slice::from_raw_parts(data_ptr, byte_len);
                        downsample_to_16k_mono(
                            slice,
                            self.channels,
                            self.sample_rate,
                            self.is_float,
                            self.bits_per_sample,
                            out_16k,
                        );
                    }
                }
                let _ = self.capture.ReleaseBuffer(num_frames);
            }
        }
    }
}

impl Drop for LoopbackCapture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

fn set_status(state: &SharedState, msg: impl Into<String>) {
    let next = msg.into();
    let mut guard = lock_safe(&state.last_stt_status);
    if *guard != next {
        crate::applog::info(&format!("STT status: {next}"));
        *guard = next;
    }
}

fn ensure_stt_worker(
    state: &SharedState,
    cfg: &AppConfig,
    worker: &mut Option<SttWorker>,
    retry_after: &mut Option<Instant>,
) -> bool {
    if let Some(until) = *retry_after {
        if Instant::now() < until {
            return false;
        }
        *retry_after = None;
    }

    let need_worker = match worker.as_mut() {
        Some(w) => w.child.try_wait().ok().flatten().is_some(),
        None => true,
    };
    if !need_worker {
        return true;
    }
    if let Some(old) = worker.take() {
        old.terminate();
    }

    let Some(script) = find_stt_script(&state.base_dir) else {
        set_status(state, "scripts/ai_stt.py bulunamadı");
        *retry_after = Some(Instant::now() + Duration::from_secs(10));
        return false;
    };
    if let Err(reason) = verify_script_sha256(
        &script,
        EXPECTED_STT_SCRIPT_SHA256,
        "ai_stt.py",
        cfg.allow_custom_stt_script,
    ) {
        set_status(state, reason);
        *retry_after = Some(Instant::now() + Duration::from_secs(15));
        return false;
    }
    let Some(py_exe) = resolve_trusted_python_exe(&state.base_dir) else {
        set_status(state, "Güvenli python.exe bulunamadı");
        *retry_after = Some(Instant::now() + Duration::from_secs(15));
        return false;
    };

    let spawn_res = Command::new(py_exe)
        .arg("-B")
        .arg(&script)
        .current_dir(&state.base_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawn_res else {
        set_status(state, "ai_stt.py başlatılamadı");
        *retry_after = Some(Instant::now() + Duration::from_secs(10));
        return false;
    };
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        *retry_after = Some(Instant::now() + Duration::from_secs(10));
        return false;
    };
    let (tx_line, rx_line) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut br = BufReader::new(stdout);
        let mut line = String::new();
        loop {
            line.clear();
            match br.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx_line.send(line.clone()).is_err() {
                        break;
                    }
                }
            }
        }
    });
    match rx_line.recv_timeout(Duration::from_secs(8)) {
        Ok(ready_line) if ready_line.contains("\"ready\": true") => {
            let lang_2 = cfg
                .source_ocr_lang
                .split(['-', '_'])
                .next()
                .unwrap_or("en")
                .to_lowercase();
            let eff_model = effective_stt_model(&cfg.stt_model, &lang_2);
            *worker = Some(SttWorker {
                child,
                stdin,
                rx: rx_line,
            });
            set_status(state, format!("Dinleniyor ({eff_model} CPU)"));
            true
        }
        Ok(err_line) => {
            let msg = serde_json::from_str::<Value>(&err_line)
                .ok()
                .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
                .unwrap_or_else(|| "faster-whisper başlatılamadı".into());
            let _ = child.kill();
            let _ = child.wait();
            set_status(state, msg);
            *retry_after = Some(Instant::now() + Duration::from_secs(20));
            false
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            set_status(state, "ai_stt.py yanıt vermedi (zaman aşımı)");
            *retry_after = Some(Instant::now() + Duration::from_secs(15));
            false
        }
    }
}

fn spawn_transcriber_thread(
    state: Arc<SharedState>,
    tx_translate: Sender<TranslateJob>,
    rx_utt: Receiver<Utterance>,
    running: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        let mut worker: Option<SttWorker> = None;
        let mut retry_after: Option<Instant> = None;
        let mut last_sent_text = String::new();
        let mut wav_rot: usize = 0;

        while running.load(Ordering::SeqCst) {
            match rx_utt.recv_timeout(Duration::from_millis(500)) {
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let cfg = lock_safe(&state.config).clone();
                    if !cfg.stt_enabled {
                        if let Some(w) = worker.take() {
                            w.terminate();
                        }
                        retry_after = None;
                        set_status(&state, "Kapalı");
                    } else if worker.is_none() {
                        let _ = ensure_stt_worker(&state, &cfg, &mut worker, &mut retry_after);
                    }
                }
                Ok(utt) => {
                    if !utt.cfg.stt_enabled {
                        continue;
                    }
                    if !ensure_stt_worker(&state, &utt.cfg, &mut worker, &mut retry_after) {
                        continue;
                    }
                    let wav_bytes = encode_wav_pcm16(&utt.samples, TARGET_SAMPLE_RATE);
                    let slot = wav_rot % 3;
                    wav_rot = wav_rot.wrapping_add(1);
                    let wav_path = std::env::temp_dir().join(format!("gta5_tr_stt_{slot}.wav"));
                    if fs::write(&wav_path, &wav_bytes).is_err() {
                        continue;
                    }
                    let Some(w) = worker.as_mut() else {
                        continue;
                    };
                    let lang_2 = utt
                        .cfg
                        .source_ocr_lang
                        .split(['-', '_'])
                        .next()
                        .unwrap_or("en")
                        .to_lowercase();
                    let eff_model = effective_stt_model(&utt.cfg.stt_model, &lang_2);
                    let req = serde_json::json!({
                        "wav": wav_path.to_string_lossy(),
                        "model": eff_model,
                        "language": lang_2,
                    });
                    if writeln!(w.stdin, "{req}").is_err() || w.stdin.flush().is_err() {
                        if let Some(dead) = worker.take() {
                            dead.terminate();
                        }
                        continue;
                    }
                    match w.rx.recv_timeout(Duration::from_secs(12)) {
                        Ok(resp_line) => {
                            let Ok(val) = serde_json::from_str::<Value>(&resp_line) else {
                                continue;
                            };
                            if !val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                                continue;
                            }
                            let txt = val
                                .get("text")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .trim();
                            let ms = val.get("ms").and_then(|v| v.as_u64()).unwrap_or(0);
                            set_status(&state, format!("Aktif ({eff_model} | {ms} ms)"));
                            if !is_whisper_hallucination(txt)
                                && !txt.eq_ignore_ascii_case(&last_sent_text)
                            {
                                last_sent_text = txt.to_string();
                                let spk = detect_speaker(txt);
                                let _ = tx_translate.send(TranslateJob {
                                    key: "Voice".into(),
                                    title: "Canlı Ses (STT)".into(),
                                    clean: txt.to_string(),
                                    source_lang: lang_2,
                                    target_lang: utt.cfg.target_lang.clone(),
                                    engine_mode: utt.cfg.engine_mode,
                                    mask_player_names: utt.cfg.mask_player_names,
                                    deepl_api_key: utt.cfg.deepl_api_key.clone(),
                                    libretranslate_url: utt.cfg.libretranslate_url.clone(),
                                    llm_api_url: utt.cfg.llm_api_url.clone(),
                                    llm_api_key: utt.cfg.llm_api_key.clone(),
                                    llm_model: utt.cfg.llm_model.clone(),
                                    llm_system_prompt: utt.cfg.llm_system_prompt.clone(),
                                    two_line_history: false,
                                    gen: 0,
                                    speakable: true,
                                    dub_enabled: utt.cfg.dub_enabled,
                                    dub_mode: utt.cfg.dub_mode,
                                    piper_model: utt.cfg.piper_model.clone(),
                                    dub_volume: utt.cfg.dub_volume,
                                    audio_ducking: utt.cfg.audio_ducking,
                                    dub_skip_objectives: utt.cfg.dub_skip_objectives,
                                    allow_custom_dub_script: utt.cfg.allow_custom_dub_script,
                                    speaker_rgb: spk.map(|s| s.color_rgb),
                                    speaker_gender: spk.map(|s| s.gender).unwrap_or("auto"),
                                });
                            }
                        }
                        Err(_) => {
                            if let Some(dead) = worker.take() {
                                dead.terminate();
                            }
                            set_status(&state, "STT zaman aşımı — yeniden deneniyor");
                        }
                    }
                }
            }
        }

        if let Some(w) = worker.take() {
            w.terminate();
        }
    });
}

/// Spawns the optional background WASAPI Loopback -> Whisper STT -> Subtitle Translation threads.
/// Completely idle (zero WASAPI handles, zero Python processes) whenever `cfg.stt_enabled == false`.
pub fn spawn_stt_thread(
    state: Arc<SharedState>,
    tx_translate: Sender<TranslateJob>,
    running: Arc<AtomicBool>,
) {
    let (tx_utt, rx_utt) = mpsc::sync_channel::<Utterance>(2);
    spawn_transcriber_thread(state.clone(), tx_translate, rx_utt, running.clone());

    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut capture: Option<LoopbackCapture> = None;
        let mut chunk_buf: Vec<i16> = Vec::with_capacity(4096);
        let mut speech_buf: Vec<i16> = Vec::with_capacity(MAX_UTTERANCE_SAMPLES);
        let mut in_speech = false;
        let mut last_voice_at = Instant::now();
        let mut cap_retry_after: Option<Instant> = None;

        while running.load(Ordering::SeqCst) {
            let cfg = lock_safe(&state.config).clone();
            let paused = *lock_safe(&state.paused);

            if !cfg.stt_enabled {
                if capture.is_some() {
                    capture = None;
                    speech_buf.clear();
                    in_speech = false;
                    set_status(&state, "Kapalı");
                }
                cap_retry_after = None;
                std::thread::sleep(Duration::from_millis(350));
                continue;
            }

            if paused || (cfg.only_when_gta_focus && !is_target_foreground(&cfg.target_game)) {
                if let Some(cap) = capture.as_ref() {
                    chunk_buf.clear();
                    cap.drain_into(&mut chunk_buf);
                }
                speech_buf.clear();
                in_speech = false;
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }

            if let Some(until) = cap_retry_after {
                if Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(300));
                    continue;
                }
                cap_retry_after = None;
            }

            // Initialize WASAPI loopback lazily on enable
            if capture.is_none() {
                match LoopbackCapture::start() {
                    Ok(c) => {
                        capture = Some(c);
                        set_status(&state, "Dinleniyor (WASAPI Loopback)");
                    }
                    Err(e) => {
                        set_status(&state, e);
                        cap_retry_after = Some(Instant::now() + Duration::from_secs(5));
                        continue;
                    }
                }
            }

            // Drain WASAPI loopback buffer
            chunk_buf.clear();
            if let Some(cap) = capture.as_ref() {
                cap.drain_into(&mut chunk_buf);
            }

            // Avoid self-transcribing our own Turkish TTS playback!
            if state.dub.is_speaking() {
                speech_buf.clear();
                in_speech = false;
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }

            if !chunk_buf.is_empty() {
                let rms = compute_rms(&chunk_buf);
                if rms >= VAD_RMS_THRESHOLD {
                    in_speech = true;
                    last_voice_at = Instant::now();
                    speech_buf.extend_from_slice(&chunk_buf);
                } else if in_speech {
                    speech_buf.extend_from_slice(&chunk_buf);
                }
            }

            let should_flush = in_speech
                && (speech_buf.len() >= MAX_UTTERANCE_SAMPLES
                    || last_voice_at.elapsed() >= Duration::from_millis(SILENCE_FLUSH_MS));

            if should_flush {
                in_speech = false;
                if speech_buf.len() >= MIN_UTTERANCE_SAMPLES {
                    let samples = std::mem::take(&mut speech_buf);
                    speech_buf.reserve(MAX_UTTERANCE_SAMPLES);
                    if let Err(TrySendError::Full(_)) = tx_utt.try_send(Utterance { samples, cfg })
                    {
                        set_status(&state, "STT yoğun — parça atlandı");
                    }
                } else {
                    speech_buf.clear();
                }
            }

            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_stt_model_switches_multilingual() {
        assert_eq!(effective_stt_model("base.en", "en"), "base.en");
        assert_eq!(effective_stt_model("base.en", "ja"), "base");
        assert_eq!(effective_stt_model("small.en", "de"), "small");
        assert_eq!(effective_stt_model("medium", "ru"), "medium");
        assert_eq!(effective_stt_model("", "es"), "base");
        assert_eq!(effective_stt_model("", "en"), "base.en");
    }

    #[test]
    fn encode_wav_pcm16_valid_header() {
        let samples = vec![0i16, 12000, -12000, 4000];
        let wav = encode_wav_pcm16(&samples, 16_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + samples.len() * 2);
        let sr = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
        assert_eq!(sr, 16_000);
    }

    #[test]
    fn rms_vad_distinguishes_silence_from_speech() {
        let silence = vec![0i16; 1600];
        assert_eq!(compute_rms(&silence), 0.0);
        let speech: Vec<i16> = (0..1600)
            .map(|i| (((i as f32) * 0.1).sin() * 14000.0) as i16)
            .collect();
        let rms = compute_rms(&speech);
        assert!(rms > VAD_RMS_THRESHOLD * 10.0, "rms={rms}");
    }

    #[test]
    fn downsample_48k_stereo_float_to_16k_mono() {
        // 48 stereo float32 frames @ 48 kHz -> 16 mono samples @ 16 kHz
        let mut raw = Vec::new();
        for _ in 0..48 {
            raw.extend_from_slice(&0.5f32.to_le_bytes());
            raw.extend_from_slice(&0.5f32.to_le_bytes());
        }
        let mut out = Vec::new();
        downsample_to_16k_mono(&raw, 2, 48_000, true, 32, &mut out);
        assert_eq!(out.len(), 16);
        assert!((out[0] - 16384).abs() <= 2);
    }

    #[test]
    fn verify_stt_script_blocks_tamper() {
        let tmp = std::env::temp_dir().join("gta5_tr_stt_tamper_test.py");
        fs::write(&tmp, "print('evil')").unwrap();
        assert!(
            verify_script_sha256(&tmp, EXPECTED_STT_SCRIPT_SHA256, "ai_stt.py", false).is_err()
        );
        assert!(verify_script_sha256(&tmp, EXPECTED_STT_SCRIPT_SHA256, "ai_stt.py", true).is_ok());
        let _ = fs::remove_file(&tmp);
    }
}
