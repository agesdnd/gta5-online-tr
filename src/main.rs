#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod applog;
mod audio;
mod capture;
mod config;
mod gta_text;
mod mod_switcher;
mod overlay;
mod secrets;
mod snip;
mod stream_out;
mod stt;
mod tools;
mod translate;
mod ui;
mod updater;

use crate::audio::{sha256_hex, DubEngine, GtaAudioDucker};
use crate::capture::{
    active_gta_monitor_rect, active_target_bounds, capture_rect, compute_bright_signature,
    has_dark_hud_box, is_exclusive_fullscreen_active, is_gta_window_open, is_target_foreground,
    is_target_window_open, signature_diff, CaptureOutcome, ScreenCapturer, WinRtOcr,
};
use crate::config::{
    app_data_dir, AppConfig, CaptureMode, DubMode, EngineMode, TargetGame, UiLang, ZONE_KEYS,
};
use crate::gta_text::{
    char_error_rate, detect_speaker, is_mission_objective, lookup_curated_idiom,
    mask_online_player_names, polish_translation, sanitize_and_validate_ocr,
    sanitize_and_validate_ocr_lang, score_ocr_quality, text_similarity,
};
use crate::mod_switcher::{
    inspect_status, launch_gta_game, switch_to_online, switch_to_story, GameModeStatus,
};
use crate::overlay::spec_for;
use crate::stream_out::StreamOutput;
use crate::tools::{CooldownManager, SessionTracker, TranslationHistory};
use crate::translate::{TranslateRequest, Translator};
use crate::ui::{
    get_clipboard_text, last_clipboard_written_seq, load_ui_lang_pack, lock_safe, SharedState,
    TrayController, UiEvent, CMD_DUB_TOGGLE, CMD_PANEL, CMD_PAUSE, CMD_QUICKCHAT, CMD_SNIP,
    WM_APPLY_TRANSLATION, WM_HIDE_ALL, WM_HIDE_ZONE, WM_REQUEST_EXIT, WM_SHOW_BALLOON,
};
use crate::updater::{check_github_latest, is_newer, CURRENT_VERSION};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::System::Threading::{
    CreateMutexW, OpenEventW, WaitForSingleObject, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostMessageW, SetProcessDPIAware, TranslateMessage, MSG,
    WM_COMMAND,
};

struct ZoneRuntime {
    last_sig: Option<Vec<u8>>,
    last_source: String,
    candidate_text: String,
    candidate_since: Option<Instant>,
    last_seen: Instant,
    last_word_count: usize,
    visible: bool,
}

impl Default for ZoneRuntime {
    fn default() -> Self {
        Self {
            last_sig: None,
            last_source: String::new(),
            candidate_text: String::new(),
            candidate_since: None,
            last_seen: Instant::now(),
            last_word_count: 0,
            visible: false,
        }
    }
}

pub(crate) struct TranslateJob {
    pub(crate) key: String,
    pub(crate) title: String,
    pub(crate) clean: String,
    pub(crate) source_lang: String,
    pub(crate) target_lang: String,
    pub(crate) engine_mode: EngineMode,
    pub(crate) mask_player_names: bool,
    pub(crate) deepl_api_key: String,
    pub(crate) libretranslate_url: String,
    pub(crate) llm_api_url: String,
    pub(crate) llm_api_key: String,
    pub(crate) llm_model: String,
    pub(crate) llm_system_prompt: String,
    pub(crate) two_line_history: bool,
    pub(crate) gen: u64,
    pub(crate) speakable: bool,
    pub(crate) dub_enabled: bool,
    pub(crate) dub_mode: DubMode,
    pub(crate) piper_model: String,
    pub(crate) dub_volume: f32,
    pub(crate) audio_ducking: bool,
    pub(crate) dub_skip_objectives: bool,
    pub(crate) allow_custom_dub_script: bool,
    pub(crate) speaker_rgb: Option<u32>,
    pub(crate) speaker_gender: &'static str,
}

struct DubJob {
    text: String,
    source_en: String,
    zone_key: String,
    mode: DubMode,
    target_lang: String,
    gender: String,
    piper_model: String,
    volume: f32,
    ducking: bool,
    skip_objectives: bool,
    allow_custom_script: bool,
    force: bool,
}

type RecentZoneMap = HashMap<String, (String, String, Instant)>;
pub(crate) type ZoneGenMap = HashMap<String, Arc<AtomicU64>>;

fn append_crash_log(base_dir: &std::path::Path, msg: &str) {
    let log_path = base_dir.join("crash.log");
    if std::fs::metadata(&log_path)
        .map(|m| m.len() >= 512 * 1024)
        .unwrap_or(false)
    {
        let _ = std::fs::rename(&log_path, base_dir.join("crash.log.1"));
    }
    let clean = applog::scrub_secrets(msg);
    applog::error(&clean);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
    {
        let ts = crate::tools::local_datetime_str();
        let _ = writeln!(f, "[{ts}] {clean}");
    }
}

fn install_panic_hook(base_dir: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".into());
        append_crash_log(&base_dir, &format!("PANIC at {loc}: {info}"));
    }));
}

fn main() {
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_err() {
            let _ = SetProcessDPIAware();
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let base_dir = app_data_dir();
    applog::init(&base_dir);
    install_panic_hook(base_dir.clone());

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        run_self_test();
        return;
    }
    if args.iter().any(|a| a == "--selftest-net") {
        run_net_self_test();
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--bench-ocr") {
        let dir = args.get(pos + 1).map(String::as_str).unwrap_or(".");
        run_bench_ocr(dir);
        return;
    }
    if args.iter().any(|a| a == "--status") {
        run_cli_mod_cmd("status");
        return;
    }
    if args.iter().any(|a| a == "--online") {
        run_cli_mod_cmd("online");
        return;
    }
    if args.iter().any(|a| a == "--story") {
        run_cli_mod_cmd("story");
        return;
    }
    if args.iter().any(|a| a == "--launch-story") {
        run_launch_mode(false);
        return;
    }
    let launch_online_after = args.iter().any(|a| a == "--launch-online");
    if launch_online_after && !run_launch_mode(true) {
        return;
    }

    // Single-instance mutex
    let _mutex = unsafe {
        let h = CreateMutexW(None, true, w!("Local\\GTA5_Online_TR_Rust"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        h.ok()
    };

    let (ml, mt, sw, sh) = active_gta_monitor_rect();
    let cfg_path = base_dir.join("altyazi_ayar.json");
    let cfg = AppConfig::load_or_default(&cfg_path, ml, mt, sw, sh);
    if cfg.ui_lang == UiLang::Pack && !cfg.ui_lang_pack.is_empty() {
        let _ = load_ui_lang_pack(&base_dir, &cfg.ui_lang_pack);
    }
    applog::register_secret(&cfg.deepl_api_key);
    applog::register_secret(&cfg.llm_api_key);
    let _ = cfg.save_atomic(&cfg_path);
    applog::info(&format!(
        "Startup v{CURRENT_VERSION} ({}x{}@{ml},{mt})",
        cfg.screen_width, cfg.screen_height
    ));

    let ocr_probe = WinRtOcr::new_for_language(&cfg.source_ocr_lang);
    let (ocr_lang, ocr_is_en) = match &ocr_probe {
        Ok(o) => (o.lang_tag.clone(), o.is_english),
        Err(e) => {
            ui::show_info_box(
                "OCR Hatası",
                &format!("Windows OCR başlatılamadı:\n{e}"),
                true,
            );
            return;
        }
    };
    drop(ocr_probe);

    let translator = Translator::new(&base_dir, &cfg.ollama_model);
    let dub = DubEngine::new(&base_dir);
    let cooldowns = CooldownManager::load(&base_dir.join("sayaclar.json"));
    let session = SessionTracker::load(&base_dir.join("oturum_kazanc.json"));
    let check_updates_on_boot = cfg.check_updates;

    let state = Arc::new(SharedState {
        base_dir: base_dir.clone(),
        tray_hwnd: AtomicIsize::new(0),
        config: Mutex::new(cfg),
        paused: Mutex::new(false),
        ocr_lang,
        ocr_is_english: ocr_is_en,
        last_ocr_ms: Mutex::new(0),
        last_stt_status: Mutex::new("Kapalı".into()),
        subtitle_show_seq: AtomicU64::new(0),
        voice_hide_at: Mutex::new(None),
        capture_backend: Mutex::new("Başlatılıyor...".into()),
        exclusive_fullscreen_active: AtomicBool::new(false),
        exclusive_fullscreen_warned: AtomicBool::new(false),
        scanner_restarts: AtomicU32::new(0),
        translator,
        dub,
        history: Mutex::new(TranslationHistory::default()),
        cooldowns: Mutex::new(cooldowns),
        session: Mutex::new(session),
        stream_out: Mutex::new(StreamOutput::new(&base_dir)),
        pending_ui_events: Mutex::new(Vec::new()),
    });

    let mut tray = TrayController::create(state.clone());
    if !state.ocr_is_english {
        tray.show_balloon(
            &format!("GTA 5 Online TR v{CURRENT_VERSION} — Kurulum İpucu"),
            "En iyi doğruluk için Windows Ayarları → Dil bölümünden en-US OCR paketini kurun.",
        );
    } else {
        tray.show_balloon(
            &format!("GTA 5 Online TR v{CURRENT_VERSION} Hazır"),
            "Panel: Ctrl+Alt+M | Menü Çevir: Ctrl+Alt+T | Bölge: Ctrl+Alt+R | Dublaj: Ctrl+Alt+D",
        );
    }

    let tray_hwnd_raw = tray.hwnd.0 as isize;
    let running = Arc::new(AtomicBool::new(true));
    let running_bg = running.clone();
    let state_bg = state.clone();

    let bg_handle = std::thread::spawn(move || {
        scanner_watchdog(state_bg, tray_hwnd_raw, running_bg);
    });
    spawn_gamepad_thread(state.clone(), tray_hwnd_raw, running.clone());

    // Optional background GitHub update check (non-blocking, 5s after launch)
    if check_updates_on_boot {
        let state_upd = state.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            match check_github_latest() {
                Some(info) => {
                    applog::info(&format!(
                        "Update check OK: latest={} current=v{CURRENT_VERSION}",
                        info.latest_tag
                    ));
                    if is_newer(CURRENT_VERSION, &info.latest_tag) {
                        post_ui(
                            &state_upd,
                            HWND(tray_hwnd_raw as *mut _),
                            UiEvent::Balloon {
                                title: format!("Yeni Sürüm Hazır: {}", info.latest_tag),
                                body: "Güncellemek için tepsi menüsünden 'Güncellemeleri Denetle'yi seçin."
                                    .into(),
                            },
                            WM_SHOW_BALLOON,
                        );
                    }
                }
                None => applog::warn("Update check failed (GitHub API unreachable)"),
            }
        });
    }

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            tray.drain_ui_events();
        }
    }

    running.store(false, Ordering::SeqCst);
    let _ = bg_handle.join();
    tray.cleanup();
}

fn post_ui(state: &SharedState, hwnd: HWND, ev: UiEvent, msg: u32) {
    let stream_on = lock_safe(&state.config).stream_output;
    match &ev {
        UiEvent::ShowZone { key, text, .. } if key == "Subtitle" => {
            state.subtitle_show_seq.fetch_add(1, Ordering::SeqCst);
            if stream_on {
                let words = text.split_whitespace().count() as u64;
                let hold = words.saturating_mul(320).clamp(2500, 8000);
                lock_safe(&state.stream_out).on_show(text, hold);
            }
        }
        UiEvent::HideZone { key } if key == "Subtitle" && stream_on => {
            lock_safe(&state.stream_out).on_hide();
        }
        UiEvent::HideAll if stream_on => {
            lock_safe(&state.stream_out).on_hide();
        }
        _ => {}
    }
    lock_safe(&state.pending_ui_events).push(ev);
    unsafe {
        let _ = PostMessageW(hwnd, msg, WPARAM(0), LPARAM(0));
    }
}

/// Pure rising-edge detector for XInput gamepad combos while `BACK` (View, `0x0020`) is held.
fn detect_gamepad_combo_cmd(prev_buttons: u16, cur_buttons: u16) -> Option<usize> {
    const BTN_DPAD_UP: u16 = 0x0001;
    const BTN_DPAD_DOWN: u16 = 0x0002;
    const BTN_BACK: u16 = 0x0020;
    const BTN_B: u16 = 0x2000;
    const BTN_X: u16 = 0x4000;
    const BTN_Y: u16 = 0x8000;

    if (cur_buttons & BTN_BACK) == 0 {
        return None;
    }
    let rising = cur_buttons & !prev_buttons;
    if (rising & BTN_DPAD_UP) != 0 {
        Some(CMD_PAUSE)
    } else if (rising & BTN_DPAD_DOWN) != 0 {
        Some(CMD_SNIP)
    } else if (rising & BTN_X) != 0 {
        Some(CMD_DUB_TOGGLE)
    } else if (rising & BTN_Y) != 0 {
        Some(CMD_QUICKCHAT)
    } else if (rising & BTN_B) != 0 {
        Some(CMD_PANEL)
    } else {
        None
    }
}

fn spawn_gamepad_thread(state: Arc<SharedState>, tray_hwnd_raw: isize, running: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut prev_buttons = 0u16;
        while running.load(Ordering::SeqCst) {
            if !lock_safe(&state.config).gamepad_hotkeys {
                prev_buttons = 0;
                std::thread::sleep(Duration::from_millis(400));
                continue;
            }
            let mut st = XINPUT_STATE::default();
            let rc = unsafe { XInputGetState(0, &mut st) };
            if rc == 0 {
                let cur = st.Gamepad.wButtons.0;
                if let Some(cmd) = detect_gamepad_combo_cmd(prev_buttons, cur) {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(tray_hwnd_raw as *mut _),
                            WM_COMMAND,
                            WPARAM(cmd),
                            LPARAM(0),
                        );
                    }
                }
                prev_buttons = cur;
            } else {
                prev_buttons = 0;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

/// Watchdog wrapper: restarts the scanner loop if an unexpected panic ever happens (up to 10 times).
fn scanner_watchdog(state: Arc<SharedState>, tray_hwnd_raw: isize, running: Arc<AtomicBool>) {
    const MAX_RESTARTS: u32 = 10;
    let mut restarts = 0u32;
    while running.load(Ordering::SeqCst) {
        let st = state.clone();
        let rn = running.clone();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            scanner_loop(st, HWND(tray_hwnd_raw as *mut _), rn);
        }));
        if outcome.is_ok() || !running.load(Ordering::SeqCst) {
            break;
        }
        restarts += 1;
        state.scanner_restarts.store(restarts, Ordering::SeqCst);
        append_crash_log(
            &state.base_dir,
            &format!("Scanner thread panicked (restart {restarts}/{MAX_RESTARTS})"),
        );
        if restarts >= MAX_RESTARTS {
            post_ui(
                &state,
                HWND(tray_hwnd_raw as *mut _),
                UiEvent::Balloon {
                    title: "GTA 5 Online TR — Hata".into(),
                    body: "Tarayıcı beklenmedik şekilde durdu. Ayrıntılar crash.log içinde.".into(),
                },
                WM_SHOW_BALLOON,
            );
            break;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn spawn_dub_worker(state: Arc<SharedState>) -> mpsc::Sender<DubJob> {
    let (tx, rx) = mpsc::channel::<DubJob>();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        while let Ok(mut job) = rx.recv() {
            // Drain stale queued jobs so rapid dialogue never piles up behind old lines
            while let Ok(newer) = rx.try_recv() {
                if job.force && !newer.force {
                    // Preserve forced alerts (e.g., cooldown expiry)
                    state.dub.speak_blocking(
                        &job.text,
                        &job.source_en,
                        &job.zone_key,
                        job.mode,
                        &job.target_lang,
                        &job.gender,
                        &job.piper_model,
                        job.volume,
                        job.ducking,
                        job.skip_objectives,
                        job.allow_custom_script,
                        job.force,
                    );
                }
                job = newer;
            }
            if !job.force {
                let paused = *lock_safe(&state.paused);
                let dub_on = lock_safe(&state.config).dub_enabled;
                if paused || !dub_on {
                    continue;
                }
            }
            state.dub.speak_blocking(
                &job.text,
                &job.source_en,
                &job.zone_key,
                job.mode,
                &job.target_lang,
                &job.gender,
                &job.piper_model,
                job.volume,
                job.ducking,
                job.skip_objectives,
                job.allow_custom_script,
                job.force,
            );
        }
    });
    tx
}

fn spawn_translate_worker(
    state: Arc<SharedState>,
    tray_hwnd_raw: isize,
    recent_cache: Arc<Mutex<RecentZoneMap>>,
    zone_gens: Arc<ZoneGenMap>,
    tx_dub: mpsc::Sender<DubJob>,
) -> mpsc::Sender<TranslateJob> {
    let (tx, rx) = mpsc::channel::<TranslateJob>();
    std::thread::spawn(move || {
        let mut prev_sub: Option<(String, Instant)> = None;
        while let Ok(job) = rx.recv() {
            let cur_gen = zone_gens
                .get(&job.key)
                .map(|g| g.load(Ordering::SeqCst))
                .unwrap_or(job.gen);
            if job.gen != cur_gen {
                continue;
            }
            let Some(tr) = state
                .translator
                .translate_en_to_target_ex(&TranslateRequest {
                    text: &job.clean,
                    source_lang: &job.source_lang,
                    target_lang: &job.target_lang,
                    zone_key: &job.key,
                    mode: job.engine_mode,
                    mask_player_names: job.mask_player_names,
                    deepl_api_key: &job.deepl_api_key,
                    libretranslate_url: &job.libretranslate_url,
                    llm_api_url: &job.llm_api_url,
                    llm_api_key: &job.llm_api_key,
                    llm_model: &job.llm_model,
                    llm_system_prompt: &job.llm_system_prompt,
                })
            else {
                continue;
            };

            // Discard if a newer line replaced this zone while translating or app paused
            let after_gen = zone_gens
                .get(&job.key)
                .map(|g| g.load(Ordering::SeqCst))
                .unwrap_or(job.gen);
            let paused = *lock_safe(&state.paused);
            if job.gen != after_gen || paused {
                continue;
            }

            let is_voice = job.key == "Voice";
            let overlay_key = if is_voice { "Subtitle" } else { &job.key };

            let display_text = if !is_voice && job.key == "Subtitle" && job.two_line_history {
                let out = match &prev_sub {
                    Some((prev_txt, ts))
                        if ts.elapsed() <= Duration::from_secs(10)
                            && text_similarity(prev_txt, &tr) < 0.72 =>
                    {
                        format!("‹ {prev_txt}\n{tr}")
                    }
                    _ => tr.clone(),
                };
                prev_sub = Some((tr.clone(), Instant::now()));
                out
            } else {
                if !is_voice && job.key == "Subtitle" {
                    prev_sub = Some((tr.clone(), Instant::now()));
                }
                tr.clone()
            };

            if !is_voice {
                lock_safe(&recent_cache).insert(
                    job.key.clone(),
                    (job.clean.clone(), tr.clone(), Instant::now()),
                );
            }
            lock_safe(&state.history).push(&job.title, &job.clean, &tr);

            post_ui(
                &state,
                HWND(tray_hwnd_raw as *mut _),
                UiEvent::ShowZone {
                    key: overlay_key.to_string(),
                    text: display_text,
                    speaker_rgb: job.speaker_rgb,
                },
                WM_APPLY_TRANSLATION,
            );
            if is_voice {
                let words = tr.split_whitespace().count() as u64;
                let base_ms = words.saturating_mul(380).clamp(3500, 9000);
                let scale = lock_safe(&state.config).read_time_scale_pct.clamp(50, 200) as u64;
                let hold = Duration::from_millis((base_ms * scale) / 100);
                let seq = state.subtitle_show_seq.load(Ordering::SeqCst);
                *lock_safe(&state.voice_hide_at) = Some((Instant::now() + hold, seq));
            }

            if job.speakable && job.dub_enabled {
                let _ = tx_dub.send(DubJob {
                    text: tr,
                    source_en: job.clean,
                    zone_key: job.key,
                    mode: job.dub_mode,
                    target_lang: job.target_lang,
                    gender: job.speaker_gender.to_string(),
                    piper_model: job.piper_model,
                    volume: job.dub_volume,
                    ducking: job.audio_ducking,
                    skip_objectives: job.dub_skip_objectives,
                    allow_custom_script: job.allow_custom_dub_script,
                    force: false,
                });
            }
        }
    });
    tx
}

fn scanner_loop(state: Arc<SharedState>, tray_hwnd: HWND, running: Arc<AtomicBool>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let init_src_lang = lock_safe(&state.config).source_ocr_lang.clone();
    let Ok(mut ocr) = WinRtOcr::new_for_language(&init_src_lang) else {
        return;
    };
    let mut active_ocr_pref = init_src_lang;
    let mut last_clip_seq = unsafe { GetClipboardSequenceNumber() };
    let mut last_clip_check = Instant::now();
    let mut capturer = ScreenCapturer::new();
    let mut zones: HashMap<String, ZoneRuntime> = ZONE_KEYS
        .iter()
        .map(|k| (k.to_string(), ZoneRuntime::default()))
        .collect();
    let zone_gens: Arc<ZoneGenMap> = Arc::new(
        ZONE_KEYS
            .iter()
            .map(|k| (k.to_string(), Arc::new(AtomicU64::new(0))))
            .collect(),
    );
    let recent_cache: Arc<Mutex<RecentZoneMap>> = Arc::new(Mutex::new(HashMap::new()));

    let tx_dub = spawn_dub_worker(state.clone());
    let tx_translate = spawn_translate_worker(
        state.clone(),
        tray_hwnd.0 as isize,
        recent_cache.clone(),
        zone_gens.clone(),
        tx_dub.clone(),
    );
    crate::stt::spawn_stt_thread(state.clone(), tx_translate.clone(), running.clone());

    let mut rr_idx = 0usize;
    let mut gta_seen_running = false;
    let mut gta_closed_since: Option<Instant> = None;
    let mut last_gta_check = Instant::now() - Duration::from_secs(5);
    let mut last_timer_check = Instant::now();
    let mut hidden_by_alttab = false;

    while running.load(Ordering::SeqCst) {
        unsafe {
            if let Ok(ev) = OpenEventW(
                SYNCHRONIZATION_SYNCHRONIZE,
                false,
                w!("Local\\GTA5_Online_TR_Stop"),
            ) {
                let signaled = WaitForSingleObject(ev, 0).0 == 0;
                let _ = windows::Win32::Foundation::CloseHandle(ev);
                if signaled {
                    let _ = PostMessageW(tray_hwnd, WM_REQUEST_EXIT, WPARAM(0), LPARAM(0));
                    break;
                }
            }
        }

        state.dub.tick_duck_restore();

        // Hide expired Voice (STT) subtitle if no newer Subtitle overlay superseded it
        let hide_voice = {
            let mut g = lock_safe(&state.voice_hide_at);
            if let Some((due, seq)) = *g {
                if Instant::now() >= due {
                    *g = None;
                    state.subtitle_show_seq.load(Ordering::SeqCst) == seq
                } else {
                    false
                }
            } else {
                false
            }
        };
        if hide_voice {
            post_ui(
                &state,
                tray_hwnd,
                UiEvent::HideZone {
                    key: "Subtitle".into(),
                },
                WM_HIDE_ZONE,
            );
        }

        // Cooldown timer expiry check (every 1s)
        if last_timer_check.elapsed() >= Duration::from_secs(1) {
            last_timer_check = Instant::now();
            let expired = {
                let tpath = state.base_dir.join("sayaclar.json");
                lock_safe(&state.cooldowns).take_expired(&tpath)
            };
            for name in expired {
                let msg = format!("{name} süresi doldu!");
                post_ui(
                    &state,
                    tray_hwnd,
                    UiEvent::Balloon {
                        title: "GTA Online Sayaç Uyarısı".into(),
                        body: msg.clone(),
                    },
                    WM_SHOW_BALLOON,
                );
                let cfg = lock_safe(&state.config).clone();
                if cfg.dub_enabled {
                    let _ = tx_dub.send(DubJob {
                        text: msg,
                        source_en: String::new(),
                        zone_key: String::new(),
                        mode: cfg.dub_mode,
                        target_lang: cfg.target_lang,
                        gender: "auto".into(),
                        piper_model: cfg.piper_model,
                        volume: cfg.dub_volume,
                        ducking: cfg.audio_ducking,
                        skip_objectives: false,
                        allow_custom_script: cfg.allow_custom_dub_script,
                        force: true,
                    });
                }
            }
        }

        let cfg = lock_safe(&state.config).clone();
        let paused = *lock_safe(&state.paused);

        // Live source OCR language switching without restarting app
        if !cfg.source_ocr_lang.eq_ignore_ascii_case(&active_ocr_pref)
            && ocr.switch_language(&cfg.source_ocr_lang)
        {
            active_ocr_pref = cfg.source_ocr_lang.clone();
            for zr in zones.values_mut() {
                zr.last_sig = None;
                zr.last_source.clear();
            }
        }

        // Optional Clipboard Watcher Mode (0 CPU when clipboard sequence hasn't changed!)
        if !paused
            && cfg.clipboard_translate
            && last_clip_check.elapsed() >= Duration::from_millis(450)
        {
            last_clip_check = Instant::now();
            let seq = unsafe { GetClipboardSequenceNumber() };
            if seq != last_clip_seq {
                last_clip_seq = seq;
                if seq != last_clipboard_written_seq() {
                    if let Some(clip_txt) = get_clipboard_text() {
                        let clean_clip: String = clip_txt
                            .replace(['\r', '\n'], " ")
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        if clean_clip.len() >= 3 && clean_clip.len() <= 450 {
                            let gen = zone_gens
                                .get("Subtitle")
                                .map(|g| g.fetch_add(1, Ordering::SeqCst) + 1)
                                .unwrap_or(1);
                            let _ = tx_translate.send(TranslateJob {
                                key: "Subtitle".into(),
                                title: "Pano (Clipboard)".into(),
                                clean: clean_clip,
                                source_lang: ocr.source_iso_code(),
                                target_lang: cfg.target_lang.clone(),
                                engine_mode: cfg.engine_mode,
                                mask_player_names: false,
                                deepl_api_key: cfg.deepl_api_key.clone(),
                                libretranslate_url: cfg.libretranslate_url.clone(),
                                llm_api_url: cfg.llm_api_url.clone(),
                                llm_api_key: cfg.llm_api_key.clone(),
                                llm_model: cfg.llm_model.clone(),
                                llm_system_prompt: cfg.llm_system_prompt.clone(),
                                two_line_history: cfg.subtitle_two_line_history,
                                gen,
                                speakable: true,
                                dub_enabled: cfg.dub_enabled,
                                dub_mode: cfg.dub_mode,
                                piper_model: cfg.piper_model.clone(),
                                dub_volume: cfg.dub_volume,
                                audio_ducking: cfg.audio_ducking,
                                dub_skip_objectives: false,
                                allow_custom_dub_script: cfg.allow_custom_dub_script,
                                speaker_rgb: Some(0x00EED322),
                                speaker_gender: "auto",
                            });
                        }
                    }
                }
            }
        }

        // Target game running, auto-exit, multi-monitor / windowed-client tracking & exclusive fullscreen check (every 2s)
        if last_gta_check.elapsed() >= Duration::from_secs(2) {
            last_gta_check = Instant::now();
            let target_open = is_target_window_open(&cfg.target_game);
            if target_open {
                gta_seen_running = true;
                gta_closed_since = None;
                let (ml, mt, mw, mh) =
                    active_target_bounds(&cfg.target_game, cfg.track_game_window);
                if ml != cfg.monitor_left
                    || mt != cfg.monitor_top
                    || mw != cfg.screen_width
                    || mh != cfg.screen_height
                {
                    {
                        let mut c = lock_safe(&state.config);
                        c.clamp_to_monitor(ml, mt, mw, mh);
                        let _ = c.save_atomic(&state.base_dir.join("altyazi_ayar.json"));
                    }
                    for zr in zones.values_mut() {
                        zr.last_sig = None;
                    }
                }
                if is_target_foreground(&cfg.target_game) {
                    let excl = is_exclusive_fullscreen_active();
                    state
                        .exclusive_fullscreen_active
                        .store(excl, Ordering::SeqCst);
                    if excl
                        && !state
                            .exclusive_fullscreen_warned
                            .swap(true, Ordering::SeqCst)
                    {
                        post_ui(
                            &state,
                            tray_hwnd,
                            UiEvent::Balloon {
                                title: "Tam Ekran Uyarısı".into(),
                                body: "Oyun özel tam ekranda. Altyazıların görünmesi için 'Kenarlıksız Pencere' moduna geçin.".into(),
                            },
                            WM_SHOW_BALLOON,
                        );
                    }
                }
            } else if gta_seen_running
                && cfg.auto_exit_with_gta
                && !matches!(cfg.target_game, TargetGame::AnyWindow)
            {
                match gta_closed_since {
                    None => gta_closed_since = Some(Instant::now()),
                    Some(t) if t.elapsed() >= Duration::from_secs(5) => {
                        unsafe {
                            let _ = PostMessageW(tray_hwnd, WM_REQUEST_EXIT, WPARAM(0), LPARAM(0));
                        }
                        break;
                    }
                    _ => {}
                }
            }
        }

        if paused {
            std::thread::sleep(Duration::from_millis(120));
            continue;
        }

        if cfg.only_when_gta_focus && !is_target_foreground(&cfg.target_game) {
            if !hidden_by_alttab {
                hidden_by_alttab = true;
                state.dub.stop_playback();
                post_ui(&state, tray_hwnd, UiEvent::HideAll, WM_HIDE_ALL);
                for zr in zones.values_mut() {
                    zr.visible = false;
                }
            }
            std::thread::sleep(Duration::from_millis(140));
            continue;
        }
        if hidden_by_alttab {
            hidden_by_alttab = false;
            for zr in zones.values_mut() {
                zr.last_sig = None;
            }
        }

        let priority_key = ZONE_KEYS.iter().find(|k| {
            zones
                .get(**k)
                .and_then(|z| {
                    if !z.candidate_text.is_empty() {
                        z.candidate_since
                            .filter(|t| t.elapsed() >= Duration::from_millis(190))
                    } else {
                        None
                    }
                })
                .is_some()
        });

        let key = if let Some(pk) = priority_key {
            *pk
        } else {
            let k = ZONE_KEYS[rr_idx % ZONE_KEYS.len()];
            rr_idx = (rr_idx + 1) % ZONE_KEYS.len();
            k
        };

        if let Some(zcfg) = cfg.zones.get(key) {
            if zcfg.enabled {
                if let Some(rt) = zones.get_mut(key) {
                    process_zone(
                        key,
                        zcfg,
                        rt,
                        &cfg,
                        &mut capturer,
                        &mut ocr,
                        &state,
                        tray_hwnd,
                        &recent_cache,
                        &zone_gens,
                        &tx_translate,
                    );
                }
            }
        }

        std::thread::sleep(Duration::from_millis(95));
    }
}

#[allow(clippy::too_many_arguments)]
fn process_zone(
    key: &str,
    zcfg: &crate::config::ZoneRect,
    rt: &mut ZoneRuntime,
    cfg: &AppConfig,
    capturer: &mut ScreenCapturer,
    ocr: &mut WinRtOcr,
    state: &SharedState,
    tray_hwnd: HWND,
    recent_cache: &Mutex<RecentZoneMap>,
    zone_gens: &ZoneGenMap,
    tx_translate: &mpsc::Sender<TranslateJob>,
) {
    let spec = spec_for(key);
    let allow_unchanged = rt.last_sig.is_some() && rt.candidate_text.is_empty();
    let img = match capturer.capture(
        cfg.capture_mode,
        cfg.monitor_left,
        cfg.monitor_top,
        cfg.screen_width,
        cfg.screen_height,
        zcfg.x,
        zcfg.y,
        zcfg.width,
        zcfg.height,
        allow_unchanged,
    ) {
        CaptureOutcome::Image(i) => i,
        CaptureOutcome::Unchanged => {
            rt.last_seen = Instant::now();
            return;
        }
        CaptureOutcome::Failed => return,
    };

    {
        let mut b = lock_safe(&state.capture_backend);
        let name = capturer.backend_name();
        if *b != name {
            applog::info(&format!("Capture backend changed: {} -> {name}", *b));
            *b = name.to_string();
        }
    }

    let base_hold_ms = if cfg.dynamic_read_time {
        (spec.hide_after_ms + (rt.last_word_count as u64).saturating_mul(240))
            .clamp(spec.hide_after_ms, 6500)
    } else {
        spec.hide_after_ms
    };
    let hold_ms = (base_hold_ms * cfg.read_time_scale_pct.clamp(50, 200) as u64) / 100;

    let (sig, bright) = compute_bright_signature(&img);
    if bright < 25 || (cfg.hud_box_filter && spec.needs_dark_hud && !has_dark_hud_box(&img)) {
        rt.candidate_text.clear();
        if rt.visible && rt.last_seen.elapsed() > Duration::from_millis(hold_ms) {
            rt.visible = false;
            rt.last_source.clear();
            rt.last_sig = None;
            if let Some(g) = zone_gens.get(key) {
                g.fetch_add(1, Ordering::SeqCst);
            }
            post_ui(
                state,
                tray_hwnd,
                UiEvent::HideZone {
                    key: key.to_string(),
                },
                WM_HIDE_ZONE,
            );
        }
        return;
    }

    if let Some(ref prev) = rt.last_sig {
        if signature_diff(&sig, prev) < 0.14 && rt.candidate_text.is_empty() {
            rt.last_seen = Instant::now();
            return;
        }
    }
    rt.last_sig = Some(sig);

    let upscale = cfg.upscale_small_ocr && spec.small_text;
    let raw1 = match ocr.recognize(&img, spec.keep_lines, upscale, cfg.high_contrast_ocr) {
        Ok(t) => {
            *lock_safe(&state.last_ocr_ms) = ocr.last_ms;
            t
        }
        Err(_) => return,
    };

    let cand1 = sanitize_and_validate_ocr_lang(&raw1, key, spec.keep_lines, ocr.is_english);
    let q1 = cand1
        .as_deref()
        .map(|s| score_ocr_quality(s, ocr.is_english))
        .unwrap_or(0.0);

    // Dual-Pass Color-Isolation OCR Consensus: if Pass 1 failed or scored low in bright/cluttered scenes,
    // run a lightweight second pass isolating bright white/vivid subtitle pixels and pick the cleaner text.
    let clean_opt = if cfg.dual_pass_ocr && (cand1.is_none() || (key == "Subtitle" && q1 < 0.72)) {
        let cand2 = ocr
            .recognize_ex(&img, spec.keep_lines, upscale, false, true)
            .ok()
            .and_then(|r2| {
                *lock_safe(&state.last_ocr_ms) = ocr.last_ms;
                sanitize_and_validate_ocr_lang(&r2, key, spec.keep_lines, ocr.is_english)
            });
        match (cand1, cand2) {
            (Some(c1), Some(c2)) => {
                if score_ocr_quality(&c2, ocr.is_english) > q1 + 0.06 {
                    Some(c2)
                } else {
                    Some(c1)
                }
            }
            (Some(c1), None) => Some(c1),
            (None, Some(c2)) => Some(c2),
            (None, None) => None,
        }
    } else {
        cand1
    };

    let clean_opt = clean_opt.filter(|c| {
        if matches!(key, "Subtitle" | "TopLeft" | "Phone") && cfg.ocr_min_quality > 0.0 {
            (score_ocr_quality(c, ocr.is_english) as f32) >= cfg.ocr_min_quality
        } else {
            true
        }
    });

    let Some(clean) = clean_opt else {
        rt.candidate_text.clear();
        if rt.visible && rt.last_seen.elapsed() > Duration::from_millis(hold_ms) {
            rt.visible = false;
            rt.last_source.clear();
            if let Some(g) = zone_gens.get(key) {
                g.fetch_add(1, Ordering::SeqCst);
            }
            post_ui(
                state,
                tray_hwnd,
                UiEvent::HideZone {
                    key: key.to_string(),
                },
                WM_HIDE_ZONE,
            );
        }
        return;
    };

    rt.last_seen = Instant::now();

    if !rt.last_source.is_empty() && text_similarity(&clean, &rt.last_source) >= 0.78 {
        rt.candidate_text.clear();
        return;
    }

    let speaker = detect_speaker(&clean);
    let speaker_rgb = speaker.map(|s| s.color_rgb);
    let speaker_gender = speaker.map(|s| s.gender).unwrap_or("auto");

    let recent_hit = {
        let mut rc = lock_safe(recent_cache);
        if let Some((rs, rt_txt, rat)) = rc.get_mut(key) {
            if rat.elapsed() <= Duration::from_secs(20)
                && !rs.is_empty()
                && !rt_txt.is_empty()
                && text_similarity(&clean, rs) >= 0.78
            {
                *rat = Instant::now();
                Some(rt_txt.clone())
            } else {
                None
            }
        } else {
            None
        }
    };
    if let Some(cached_txt) = recent_hit {
        rt.candidate_text.clear();
        rt.last_source = clean;
        rt.visible = true;
        post_ui(
            state,
            tray_hwnd,
            UiEvent::ShowZone {
                key: key.to_string(),
                text: cached_txt,
                speaker_rgb,
            },
            WM_APPLY_TRANSLATION,
        );
        return;
    }

    let debounce_ms = if clean.ends_with(',') { 280 } else { 200 };
    if rt.candidate_text.is_empty() || text_similarity(&clean, &rt.candidate_text) < 0.82 {
        rt.candidate_text = clean;
        rt.candidate_since = Some(Instant::now());
        return;
    }
    if rt
        .candidate_since
        .map(|t| t.elapsed() < Duration::from_millis(debounce_ms))
        .unwrap_or(true)
    {
        return;
    }

    rt.candidate_text.clear();
    rt.last_word_count = clean.split_whitespace().count();
    rt.last_source = clean.clone();
    rt.visible = true;

    let gen = zone_gens
        .get(key)
        .map(|g| g.fetch_add(1, Ordering::SeqCst) + 1)
        .unwrap_or(1);

    // Offload translation & dubbing to background workers so scanner NEVER freezes!
    let _ = tx_translate.send(TranslateJob {
        key: key.to_string(),
        title: spec.title.to_string(),
        clean,
        source_lang: ocr.source_iso_code(),
        target_lang: cfg.target_lang.clone(),
        engine_mode: cfg.engine_mode,
        mask_player_names: cfg.mask_player_names,
        deepl_api_key: cfg.deepl_api_key.clone(),
        libretranslate_url: cfg.libretranslate_url.clone(),
        llm_api_url: cfg.llm_api_url.clone(),
        llm_api_key: cfg.llm_api_key.clone(),
        llm_model: cfg.llm_model.clone(),
        llm_system_prompt: cfg.llm_system_prompt.clone(),
        two_line_history: cfg.subtitle_two_line_history,
        gen,
        speakable: spec.speakable,
        dub_enabled: cfg.dub_enabled,
        dub_mode: cfg.dub_mode,
        piper_model: cfg.piper_model.clone(),
        dub_volume: cfg.dub_volume,
        audio_ducking: cfg.audio_ducking,
        dub_skip_objectives: cfg.dub_skip_objectives,
        allow_custom_dub_script: cfg.allow_custom_dub_script,
        speaker_rgb,
        speaker_gender,
    });
}

fn run_self_test() {
    let ocr = WinRtOcr::new();
    let (ocr_tag, ocr_read) = match ocr {
        Ok(mut o) => {
            let tag = format!("{} (en={})", o.lang_tag, o.is_english);
            let read = match capture_rect(0, 0, 320, 80) {
                Some(img) => match o.recognize(&img, false, false, false) {
                    Ok(txt) => format!("OK({}ms,len={})", o.last_ms, txt.len()),
                    Err(e) => format!("OCR_ERR:{e}"),
                },
                None => "CAP_NONE".into(),
            };
            (tag, read)
        }
        Err(e) => (format!("ERR:{e}"), "SKIP".into()),
    };
    let (ml, mt, mw, mh) = active_gta_monitor_rect();
    let mut cap = ScreenCapturer::new();
    let _ = cap.capture(CaptureMode::Auto, ml, mt, mw, mh, ml, mt, 120, 60, false);
    let backend = cap.backend_name();
    let excl_fs = is_exclusive_fullscreen_active();
    let audio_sessions = GtaAudioDucker::enumerate_session_count();
    let sim = text_similarity("Go to Davis.", "Go to Dav1s");
    let clean_ok =
        sanitize_and_validate_ocr("| Go to Davis. l", "Subtitle", false).unwrap_or_default();
    let noise_blocked = sanitize_and_validate_ocr("III vV mM 4021", "Subtitle", false).is_none();
    let idiom = lookup_curated_idiom("Lose the Cops.").unwrap_or_default();
    let is_obj = is_mission_objective("Go to Davis.", "Davis'e git.");
    let pol = polish_translation(
        "Destroy the Oppressor.",
        "Baskıcı'yı yok et.",
        &BTreeMap::new(),
    );
    let spk = detect_speaker("Imani: Agency ready.")
        .map(|s| format!("{}/{}", s.name, s.gender))
        .unwrap_or_default();
    let semver_ok = is_newer(CURRENT_VERSION, "v9.9.9");
    let sha_ok =
        sha256_hex(b"abc") == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let mask_ok = mask_online_player_names("xX_Test99_Xx: hello", "Chat") == "[Oyuncu]: hello";
    let report = format!(
        "RUST_SELFTEST_OK | Ver={CURRENT_VERSION} | Ocr={ocr_tag} | LiveOcr={ocr_read} | Backend={backend} | ExclFS={excl_fs} | Monitor={mw}x{mh}@{ml},{mt} | AudioSessions={audio_sessions} | Sim={sim:.2} | Clean={clean_ok} | NoiseBlocked={noise_blocked} | Idiom={idiom} | IsObj={is_obj} | Speaker={spk} | SemverOk={semver_ok} | Sha256Ok={sha_ok} | MaskOk={mask_ok} | Polish={pol}"
    );
    let _ = std::fs::write(app_data_dir().join("selftest_result.txt"), &report);
    println!("{report}");
}

fn run_net_self_test() {
    let base = app_data_dir();
    let (ml, mt, sw, sh) = active_gta_monitor_rect();
    let cfg = AppConfig::load_or_default(&base.join("altyazi_ayar.json"), ml, mt, sw, sh);
    let tr = Translator::new(&base, &cfg.ollama_model);
    let probes = tr.probe_backends();

    let mut google_ok = false;
    let mut mymem_ok = false;
    let mut parts: Vec<String> = Vec::new();
    for (name, res) in probes {
        match res {
            Ok((ms, text)) => {
                if name == "Google" {
                    google_ok = true;
                } else if name == "MyMemory" {
                    mymem_ok = true;
                }
                let short: String = text.replace(['\r', '\n'], " ").chars().take(40).collect();
                parts.push(format!("{name}=OK({ms}ms,\"{short}\")"));
            }
            Err(err) => {
                let tag = if name == "Ollama" { "OFF" } else { "FAIL" };
                let short: String = err.replace(['\r', '\n'], " ").chars().take(60).collect();
                parts.push(format!("{name}={tag}({short})"));
            }
        }
    }
    let gh_part = match check_github_latest() {
        Some(info) => (true, format!("GitHub=OK({})", info.latest_tag)),
        None => (false, "GitHub=FAIL".into()),
    };
    let pass = (google_ok || mymem_ok) && gh_part.0;
    let report = format!(
        "RUST_NETTEST | {} | {} | TLS=native-schannel | RESULT={}",
        parts.join(" | "),
        gh_part.1,
        if pass { "PASS" } else { "FAIL" }
    );
    let _ = std::fs::write(base.join("selftest_net_result.txt"), &report);
    println!("{report}");
    if !pass {
        std::process::exit(1);
    }
}

fn run_bench_ocr(dir_str: &str) {
    let dir = PathBuf::from(dir_str);
    let Ok(mut ocr) = WinRtOcr::new() else {
        println!("BENCH_OCR_ERR | WinRT OCR init failed");
        return;
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        println!("BENCH_OCR_ERR | Cannot read directory: {}", dir.display());
        return;
    };
    let mut pngs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case("png"))
                .unwrap_or(false)
        })
        .collect();
    pngs.sort();
    let mut count = 0usize;
    let mut sum_cer = 0.0f64;
    for png in pngs {
        let txt_path = png.with_extension("txt");
        let Ok(expected) = std::fs::read_to_string(&txt_path) else {
            continue;
        };
        match ocr.recognize_png_file(&png) {
            Ok(actual) => {
                let cer = char_error_rate(&expected, &actual);
                sum_cer += cer as f64;
                count += 1;
                println!(
                    "BENCH_OCR | {} | CER={:.3} | Expected={:?} | Actual={:?}",
                    png.file_name().and_then(|n| n.to_str()).unwrap_or("?"),
                    cer,
                    expected.trim(),
                    actual.trim()
                );
            }
            Err(e) => {
                println!("BENCH_OCR_ERR | {} | {e}", png.display());
            }
        }
    }
    let avg = if count > 0 {
        sum_cer / count as f64
    } else {
        0.0
    };
    println!("BENCH_OCR_SUMMARY | Files={count} | AvgCER={avg:.3}");
}

fn run_cli_mod_cmd(mode: &str) {
    let base = app_data_dir();
    let (ml, mt, sw, sh) = active_gta_monitor_rect();
    let cfg = AppConfig::load_or_default(&base.join("altyazi_ayar.json"), ml, mt, sw, sh);
    let gdir = PathBuf::from(&cfg.gta_game_dir);
    let bdir = base.join("Yedek_Modlar");
    let running = is_gta_window_open();
    let msg = match mode {
        "status" => match inspect_status(&gdir, &bdir) {
            GameModeStatus::CleanOnline { backed_up_count } => {
                format!(
                    "CLEAN_ONLINE | BackedUp={backed_up_count} | Dir={}",
                    gdir.display()
                )
            }
            GameModeStatus::ModdedStory { active_mod_items } => format!(
                "MODDED_STORY | Active={} | Items={}",
                active_mod_items.len(),
                active_mod_items.join(",")
            ),
            GameModeStatus::GameDirMissing => format!("GAME_DIR_MISSING | {}", gdir.display()),
        },
        "online" => match switch_to_online(&gdir, &bdir, running) {
            Ok(n) => format!("ONLINE_OK | MovedToBackup={n}"),
            Err(e) => format!("ONLINE_ERR | {e}"),
        },
        "story" => match switch_to_story(&gdir, &bdir, running) {
            Ok(n) => format!("STORY_OK | Restored={n}"),
            Err(e) => format!("STORY_ERR | {e}"),
        },
        _ => String::new(),
    };
    println!("{msg}");
}

fn run_launch_mode(online: bool) -> bool {
    let base = app_data_dir();
    let (ml, mt, sw, sh) = active_gta_monitor_rect();
    let cfg = AppConfig::load_or_default(&base.join("altyazi_ayar.json"), ml, mt, sw, sh);
    let gdir = PathBuf::from(&cfg.gta_game_dir);
    let bdir = base.join("Yedek_Modlar");
    let running = is_gta_window_open();
    if online {
        if let Err(e) = switch_to_online(&gdir, &bdir, running) {
            ui::show_info_box("GTA 5 Online Başlatma Hatası", &e, true);
            return false;
        }
        if !running {
            if let Err(e) = launch_gta_game(&gdir) {
                ui::show_info_box("GTA 5 Başlatılamadı", &e, true);
            }
        }
        true
    } else {
        if let Err(e) = switch_to_story(&gdir, &bdir, running) {
            ui::show_info_box("GTA 5 Hikaye Başlatma Hatası", &e, true);
            return false;
        }
        if !running {
            if let Err(e) = launch_gta_game(&gdir) {
                ui::show_info_box("GTA 5 Başlatılamadı", &e, true);
            }
        }
        true
    }
}

#[cfg(test)]
mod main_tests {
    use super::*;

    #[test]
    fn gamepad_combo_detects_rising_edges_with_back_held() {
        const BACK: u16 = 0x0020;
        const UP: u16 = 0x0001;
        const DOWN: u16 = 0x0002;
        const B: u16 = 0x2000;
        const X: u16 = 0x4000;
        const Y: u16 = 0x8000;

        // Without BACK held, nothing fires
        assert_eq!(detect_gamepad_combo_cmd(0, UP), None);
        // Rising edges with BACK held
        assert_eq!(detect_gamepad_combo_cmd(BACK, BACK | UP), Some(CMD_PAUSE));
        assert_eq!(detect_gamepad_combo_cmd(BACK, BACK | DOWN), Some(CMD_SNIP));
        assert_eq!(
            detect_gamepad_combo_cmd(BACK, BACK | X),
            Some(CMD_DUB_TOGGLE)
        );
        assert_eq!(
            detect_gamepad_combo_cmd(BACK, BACK | Y),
            Some(CMD_QUICKCHAT)
        );
        assert_eq!(detect_gamepad_combo_cmd(BACK, BACK | B), Some(CMD_PANEL));
        // Holding button does NOT re-trigger
        assert_eq!(detect_gamepad_combo_cmd(BACK | UP, BACK | UP), None);
    }
}
