use crate::config::DubMode;
use crate::gta_text::{is_mission_objective, text_similarity};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceGender};
use windows::Storage::Streams::DataReader;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::Media::Multimedia::mciSendStringW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};

/// Rolling Speech Deduplication: prevents repeating "Davis'e git." while driving!
pub struct SpeechDeduplicator {
    zone_last_spoken: HashMap<String, (String, String)>,
    rolling: VecDeque<(String, String, Instant)>,
}

impl SpeechDeduplicator {
    pub fn new() -> Self {
        Self {
            zone_last_spoken: HashMap::new(),
            rolling: VecDeque::new(),
        }
    }

    pub fn should_speak(
        &mut self,
        zone_key: &str,
        source_en: &str,
        target_tr: &str,
        skip_objectives: bool,
    ) -> bool {
        let is_obj = is_mission_objective(source_en, target_tr);
        if skip_objectives && is_obj {
            return false;
        }
        // Per-zone permanent guard (never cleared when overlay flickers!)
        if !zone_key.is_empty() {
            if let Some((last_en, last_tr)) = self.zone_last_spoken.get(zone_key) {
                if (!source_en.is_empty() && text_similarity(source_en, last_en) >= 0.72)
                    || (!target_tr.is_empty() && text_similarity(target_tr, last_tr) >= 0.72)
                {
                    return false;
                }
            }
        }

        let now = Instant::now();
        let cooldown = Duration::from_secs(if is_obj { 180 } else { 60 });
        self.rolling
            .retain(|(_, _, ts)| now.duration_since(*ts) <= Duration::from_secs(240));
        for (old_en, old_tr, ts) in &self.rolling {
            if now.duration_since(*ts) <= cooldown
                && ((!source_en.is_empty() && text_similarity(source_en, old_en) >= 0.72)
                    || (!target_tr.is_empty() && text_similarity(target_tr, old_tr) >= 0.72))
            {
                return false;
            }
        }
        true
    }

    pub fn record(&mut self, zone_key: &str, source_en: &str, target_tr: &str) {
        if !zone_key.is_empty() {
            self.zone_last_spoken.insert(
                zone_key.to_string(),
                (source_en.to_string(), target_tr.to_string()),
            );
        }
        self.rolling
            .push_front((source_en.to_string(), target_tr.to_string(), Instant::now()));
        while self.rolling.len() > 25 {
            self.rolling.pop_back();
        }
    }
}

/// Native Windows Core Audio Ducking (reads session identifier string ONLY - zero OpenProcess, 0% ban risk).
pub struct GtaAudioDucker {
    saved_volumes: Mutex<HashMap<String, f32>>,
    is_ducked: Mutex<bool>,
}

impl GtaAudioDucker {
    pub fn new() -> Self {
        Self {
            saved_volumes: Mutex::new(HashMap::new()),
            is_ducked: Mutex::new(false),
        }
    }

    pub fn enumerate_session_count() -> i32 {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return -1;
            };
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
                return -1;
            };
            let Ok(mgr): Result<IAudioSessionManager2, _> = device.Activate(CLSCTX_ALL, None)
            else {
                return -1;
            };
            let Ok(ses_enum) = mgr.GetSessionEnumerator() else {
                return -1;
            };
            ses_enum.GetCount().unwrap_or(-1)
        }
    }

    pub fn duck_gta(&self, factor: f32) -> bool {
        let Ok(mut ducked) = self.is_ducked.lock() else {
            return false;
        };
        if *ducked {
            return true;
        }
        let Ok(mut saved) = self.saved_volumes.lock() else {
            return false;
        };
        saved.clear();

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return false;
            };
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
                return false;
            };
            let Ok(mgr): Result<IAudioSessionManager2, _> = device.Activate(CLSCTX_ALL, None)
            else {
                return false;
            };
            let Ok(ses_enum) = mgr.GetSessionEnumerator() else {
                return false;
            };
            let count = ses_enum.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(ctrl1) = ses_enum.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl1.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let sid = ctrl2
                    .GetSessionInstanceIdentifier()
                    .or_else(|_| ctrl2.GetSessionIdentifier())
                    .ok()
                    .and_then(|pw| pw.to_string().ok())
                    .unwrap_or_default();
                if sid.to_lowercase().contains("gta5") {
                    if let Ok(vol) = ctrl1.cast::<ISimpleAudioVolume>() {
                        if let Ok(cur) = vol.GetMasterVolume() {
                            if cur > 0.08 {
                                saved.entry(sid).or_insert(cur);
                                let target = (cur * factor).max(0.08).min(cur);
                                let _ = vol.SetMasterVolume(target, &GUID::zeroed());
                                *ducked = true;
                            }
                        }
                    }
                }
            }
        }
        *ducked
    }

    pub fn restore_gta(&self) {
        let Ok(mut ducked) = self.is_ducked.lock() else {
            return;
        };
        let Ok(mut saved) = self.saved_volumes.lock() else {
            return;
        };
        if !*ducked && saved.is_empty() {
            return;
        }

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            if let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            {
                if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                    if let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                        if let Ok(ses_enum) = mgr.GetSessionEnumerator() {
                            let count = ses_enum.GetCount().unwrap_or(0);
                            for i in 0..count {
                                let Ok(ctrl1) = ses_enum.GetSession(i) else {
                                    continue;
                                };
                                let Ok(ctrl2) = ctrl1.cast::<IAudioSessionControl2>() else {
                                    continue;
                                };
                                let sid = ctrl2
                                    .GetSessionInstanceIdentifier()
                                    .or_else(|_| ctrl2.GetSessionIdentifier())
                                    .ok()
                                    .and_then(|pw| pw.to_string().ok())
                                    .unwrap_or_default();
                                if let Some(&orig) = saved.get(&sid) {
                                    if let Ok(vol) = ctrl1.cast::<ISimpleAudioVolume>() {
                                        let _ = vol.SetMasterVolume(orig, &GUID::zeroed());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        saved.clear();
        *ducked = false;
    }
}

struct PyWorker {
    child: Child,
    stdin: std::process::ChildStdin,
    rx: Receiver<String>,
}

impl PyWorker {
    fn terminate(mut self) {
        std::thread::spawn(move || {
            let _ = writeln!(self.stdin, "EXIT");
            let _ = self.stdin.flush();
            drop(self.stdin);
            std::thread::sleep(Duration::from_millis(250));
            let _ = self.child.kill();
            let _ = self.child.wait();
        });
    }
}

pub struct DubEngine {
    pub ducker: GtaAudioDucker,
    pub dedup: Mutex<SpeechDeduplicator>,
    worker: Mutex<Option<PyWorker>>,
    worker_script: PathBuf,
    temp_toggle: Mutex<usize>,
    pub last_engine: Mutex<String>,
    duck_restore_at: Mutex<Option<Instant>>,
}

impl DubEngine {
    pub fn new(base_dir: &Path) -> Self {
        let candidates = [
            base_dir.join("scripts").join("ai_dublaj.py"),
            base_dir.join("ai_dublaj.py"),
        ];
        let script = candidates
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| base_dir.join("scripts").join("ai_dublaj.py"));
        Self {
            ducker: GtaAudioDucker::new(),
            dedup: Mutex::new(SpeechDeduplicator::new()),
            worker: Mutex::new(None),
            worker_script: script,
            temp_toggle: Mutex::new(0),
            last_engine: Mutex::new("Kapalı".into()),
            duck_restore_at: Mutex::new(None),
        }
    }

    pub fn stop_playback(&self) {
        mci_cmd("stop gta5dub");
        mci_cmd("close gta5dub");
        if let Ok(mut t) = self.duck_restore_at.lock() {
            *t = None;
        }
        self.ducker.restore_gta();
    }

    pub fn stop_worker(&self) {
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(worker) = guard.take() {
                worker.terminate();
            }
        }
    }

    pub fn tick_duck_restore(&self) {
        let should_restore = {
            let Ok(guard) = self.duck_restore_at.lock() else {
                return;
            };
            match *guard {
                Some(until) => Instant::now() >= until || !mci_is_playing(),
                None => false,
            }
        };
        if should_restore {
            if let Ok(mut g) = self.duck_restore_at.lock() {
                *g = None;
            }
            self.ducker.restore_gta();
        }
    }

    /// Synthesizes & plays speech (blocking on background thread - never blocks UI).
    #[allow(clippy::too_many_arguments)]
    pub fn speak_blocking(
        &self,
        text_tr: &str,
        source_en: &str,
        zone_key: &str,
        mode: DubMode,
        target_lang: &str,
        gender: &str,
        piper_model: &str,
        volume: f32,
        ducking: bool,
        skip_objectives: bool,
        force: bool,
    ) {
        let clean = text_tr.replace(['\r', '\n'], " ").trim().to_string();
        if clean.len() < 3 {
            return;
        }
        let clean: String = clean.chars().take(240).collect();

        if !force {
            if let Ok(mut d) = self.dedup.lock() {
                if !d.should_speak(zone_key, source_en, &clean, skip_objectives) {
                    return;
                }
                d.record(zone_key, source_en, &clean);
            }
        }

        let audio_path = match mode {
            DubMode::Local => self.synth_winrt_local(&clean, target_lang, gender),
            DubMode::Piper => self
                .synth_python_worker(&clean, "piper", piper_model, gender)
                .or_else(|| self.synth_winrt_local(&clean, target_lang, gender)),
            DubMode::Neural => self
                .synth_python_worker(&clean, "neural", piper_model, gender)
                .or_else(|| self.synth_winrt_local(&clean, target_lang, gender)),
        };

        if let Some(path) = audio_path {
            self.play_file(&path, volume, ducking);
        }
    }

    fn play_file(&self, path: &Path, volume: f32, ducking: bool) {
        if !path.exists() {
            return;
        }
        mci_cmd("stop gta5dub");
        mci_cmd("close gta5dub");
        if ducking {
            self.ducker.duck_gta(0.35);
            if let Ok(mut t) = self.duck_restore_at.lock() {
                *t = Some(Instant::now() + Duration::from_secs(14));
            }
        }
        let path_str = path.to_string_lossy().replace('"', "");
        let open_cmd = format!("open \"{path_str}\" alias gta5dub");
        if mci_cmd(&open_cmd) {
            let vol = (volume.clamp(0.1, 1.0) * 1000.0).round() as i32;
            mci_cmd(&format!("setaudio gta5dub volume to {vol}"));
            mci_cmd("play gta5dub");
        } else {
            self.ducker.restore_gta();
        }
    }

    fn synth_winrt_local(&self, text: &str, target_lang: &str, gender: &str) -> Option<PathBuf> {
        let spoken = strip_speaker_prefix(text);
        if spoken.is_empty() {
            return None;
        }
        let synth = SpeechSynthesizer::new().ok()?;
        let pref_lang = if target_lang.trim().is_empty() {
            "tr"
        } else {
            target_lang.trim()
        }
        .to_lowercase();
        let want_gender = match gender {
            "female" => Some(VoiceGender::Female),
            "male" => Some(VoiceGender::Male),
            _ => None,
        };
        let mut chosen_name = "Windows Yerel Ses".to_string();
        if let Ok(voices) = SpeechSynthesizer::AllVoices() {
            let mut lang_match = None;
            let mut exact_match = None;
            let mut tr_fallback = None;
            for i in 0..voices.Size().unwrap_or(0) {
                if let Ok(v) = voices.GetAt(i) {
                    let lang = v.Language().unwrap_or_default().to_string().to_lowercase();
                    if lang.starts_with(&pref_lang) {
                        if lang_match.is_none() {
                            lang_match = Some(v.clone());
                        }
                        if want_gender.is_some()
                            && v.Gender().ok() == want_gender
                            && exact_match.is_none()
                        {
                            exact_match = Some(v.clone());
                        }
                    } else if lang.starts_with("tr") && tr_fallback.is_none() {
                        tr_fallback = Some(v);
                    }
                }
            }
            if let Some(v) = exact_match.or(lang_match).or(tr_fallback) {
                if let Ok(dn) = v.DisplayName() {
                    chosen_name = dn.to_string();
                }
                let _ = synth.SetVoice(&v);
            }
        }
        let stream = synth
            .SynthesizeTextToStreamAsync(&HSTRING::from(spoken))
            .ok()?
            .get()
            .ok()?;
        let size = stream.Size().ok()? as u32;
        if size <= 64 {
            return None;
        }
        let input = stream.GetInputStreamAt(0).ok()?;
        let reader = DataReader::CreateDataReader(&input).ok()?;
        let _ = reader.LoadAsync(size).ok()?.get().ok()?;
        let mut buf = vec![0u8; size as usize];
        reader.ReadBytes(&mut buf).ok()?;
        let _ = reader.Close();
        let _ = stream.Close();
        let _ = synth.Close();

        let idx = {
            let mut t = self.temp_toggle.lock().ok()?;
            *t = 1 - *t;
            *t
        };
        let out = std::env::temp_dir().join(format!("gta5_tr_local_tts_{idx}.wav"));
        fs::write(&out, &buf).ok()?;
        if let Ok(mut e) = self.last_engine.lock() {
            *e = format!("{chosen_name} (Dahili 0 ms)");
        }
        Some(out)
    }

    fn synth_python_worker(
        &self,
        text: &str,
        engine: &str,
        piper_model: &str,
        gender: &str,
    ) -> Option<PathBuf> {
        if !self.worker_script.exists() {
            return None;
        }
        let mut guard = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        let need_spawn = match guard.as_mut() {
            Some(w) => w.child.try_wait().ok().flatten().is_some(),
            None => true,
        };
        if need_spawn {
            if let Some(old) = guard.take() {
                old.terminate();
            }
            let mut child = Command::new("python")
                .arg(&self.worker_script)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let stdin = child.stdin.take()?;
            let stdout = child.stdout.take()?;
            let (tx, rx) = mpsc::channel::<String>();
            std::thread::spawn(move || {
                let mut br = BufReader::new(stdout);
                let mut line = String::new();
                loop {
                    line.clear();
                    match br.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if tx.send(line.clone()).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
            match rx.recv_timeout(Duration::from_secs(6)) {
                Ok(ready) if ready.contains("\"ready\": true") => {}
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
            *guard = Some(PyWorker { child, stdin, rx });
        }

        let worker = guard.as_mut()?;
        let req = serde_json::json!({
            "text": text,
            "engine": engine,
            "piper_model": piper_model,
            "gender": if gender.is_empty() { "auto" } else { gender },
            "rate": "+8%"
        });
        if writeln!(worker.stdin, "{req}").is_err() || worker.stdin.flush().is_err() {
            if let Some(dead) = guard.take() {
                dead.terminate();
            }
            return None;
        }
        let resp_line = match worker.rx.recv_timeout(Duration::from_secs(8)) {
            Ok(l) => l,
            Err(_) => {
                // Worker hung or closed: kill it and fall back immediately to native WinRT TTS
                if let Some(dead) = guard.take() {
                    dead.terminate();
                }
                return None;
            }
        };
        let val: Value = serde_json::from_str(&resp_line).ok()?;
        if !val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            return None;
        }
        let p = val.get("path").and_then(|v| v.as_str())?;
        let voice = val.get("voice").and_then(|v| v.as_str()).unwrap_or("AI");
        let ms = val.get("ms").and_then(|v| v.as_u64()).unwrap_or(0);
        if let Ok(mut e) = self.last_engine.lock() {
            *e = format!("{voice} [{ms} ms]");
        }
        Some(PathBuf::from(p))
    }
}

fn strip_speaker_prefix(s: &str) -> &str {
    if let Some(idx) = s.find(':') {
        if (2..=26).contains(&idx) {
            return s[idx + 1..].trim();
        }
    }
    s.trim()
}

fn mci_cmd(cmd: &str) -> bool {
    let w = HSTRING::from(cmd);
    unsafe { mciSendStringW(PCWSTR(w.as_ptr()), None, None) == 0 }
}

fn mci_is_playing() -> bool {
    let w = HSTRING::from("status gta5dub mode");
    let mut buf = [0u16; 64];
    let rc = unsafe { mciSendStringW(PCWSTR(w.as_ptr()), Some(&mut buf), None) };
    if rc != 0 {
        return false;
    }
    let s = String::from_utf16_lossy(&buf);
    s.to_lowercase().contains("playing")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicator_stops_davis_repetition() {
        let mut d = SpeechDeduplicator::new();
        assert!(d.should_speak("Subtitle", "Go to Davis.", "Davis'e git.", false));
        d.record("Subtitle", "Go to Davis.", "Davis'e git.");
        // Exact repeat blocked
        assert!(!d.should_speak("Subtitle", "Go to Davis.", "Davis'e git.", false));
        // OCR jitter repeat blocked
        assert!(!d.should_speak("Subtitle", "Go to Dav1s", "Davis'e git.", false));
        // New genuinely different line allowed
        assert!(d.should_speak(
            "Subtitle",
            "Lester: Nice work, lose the cops.",
            "Lester: Harika iş, polislerden kurtul.",
            false
        ));
    }

    #[test]
    fn skip_objectives_blocks_navigation_but_allows_dialogue() {
        let mut d = SpeechDeduplicator::new();
        assert!(!d.should_speak("Subtitle", "Go to Davis.", "Davis'e git.", true));
        assert!(d.should_speak(
            "Subtitle",
            "Pavel: Kapitan, the Kosatka is ready.",
            "Pavel: Kaptan, Kosatka hazır.",
            true
        ));
    }

    #[test]
    fn mpsc_reader_timeout_prevents_hang() {
        let (_tx, rx) = mpsc::channel::<String>();
        let t0 = Instant::now();
        let res = rx.recv_timeout(Duration::from_millis(60));
        assert!(res.is_err());
        assert!(t0.elapsed() < Duration::from_millis(500));
    }
}
