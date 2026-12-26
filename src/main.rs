#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod capture;
mod config;
mod gta_text;
mod mod_switcher;
mod overlay;
mod tools;
mod translate;
mod ui;

use crate::audio::{DubEngine, GtaAudioDucker};
use crate::capture::{
    capture_rect, compute_bright_signature, has_dark_hud_box, is_gta_foreground,
    is_gta_window_open, screen_size, signature_diff, WinRtOcr,
};
use crate::config::{app_data_dir, AppConfig, ZONE_KEYS};
use crate::gta_text::{
    is_mission_objective, lookup_curated_idiom, polish_translation, sanitize_and_validate_ocr,
    text_similarity,
};
use crate::mod_switcher::{inspect_status, switch_to_online, switch_to_story, GameModeStatus};
use crate::overlay::spec_for;
use crate::tools::{CooldownManager, TranslationHistory};
use crate::translate::Translator;
use crate::ui::{
    SharedState, TrayController, UiEvent, WM_APPLY_TRANSLATION, WM_HIDE_ALL, WM_HIDE_ZONE,
    WM_REQUEST_EXIT, WM_SHOW_BALLOON,
};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenEventW, WaitForSingleObject, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostMessageW, SetProcessDPIAware, TranslateMessage, MSG,
};

struct ZoneRuntime {
    last_sig: Option<Vec<u8>>,
    last_source: String,
    recent_source: String,
    recent_target: String,
    recent_at: Option<Instant>,
    candidate_text: String,
    candidate_since: Option<Instant>,
    last_seen: Instant,
    visible: bool,
}

impl Default for ZoneRuntime {
    fn default() -> Self {
        Self {
            last_sig: None,
            last_source: String::new(),
            recent_source: String::new(),
            recent_target: String::new(),
            recent_at: None,
            candidate_text: String::new(),
            candidate_since: None,
            last_seen: Instant::now(),
            visible: false,
        }
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDPIAware();
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        run_self_test();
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

    // Single-instance mutex
    let _mutex = unsafe {
        let h = CreateMutexW(None, true, w!("Local\\GTA5_Online_TR_Rust"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        h.ok()
    };

    let base_dir = app_data_dir();
    let (sw, sh) = screen_size();
    let cfg_path = base_dir.join("altyazi_ayar.json");
    let cfg = AppConfig::load_or_default(&cfg_path, sw, sh);
    let _ = cfg.save_atomic(&cfg_path);

    let ocr_probe = WinRtOcr::new();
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

    let state = Arc::new(SharedState {
        base_dir: base_dir.clone(),
        config: Mutex::new(cfg),
        paused: Mutex::new(false),
        ocr_lang,
        ocr_is_english: ocr_is_en,
        last_ocr_ms: Mutex::new(0),
        translator,
        dub,
        history: Mutex::new(TranslationHistory::default()),
        cooldowns: Mutex::new(cooldowns),
        pending_ui_events: Mutex::new(Vec::new()),
    });

    let mut tray = TrayController::create(state.clone());
    tray.show_balloon(
        "GTA 5 Online TR Hazır (Rust)",
        "Kontrol Paneli: Ctrl+Alt+M | Hızlı Sohbet: Ctrl+Alt+Y | Dublaj: Ctrl+Alt+D",
    );

    let tray_hwnd_raw = tray.hwnd.0 as isize;
    let running = Arc::new(AtomicBool::new(true));
    let running_bg = running.clone();
    let state_bg = state.clone();

    let bg_handle = std::thread::spawn(move || {
        scanner_loop(state_bg, HWND(tray_hwnd_raw as *mut _), running_bg);
    });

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
    if let Ok(mut q) = state.pending_ui_events.lock() {
        q.push(ev);
    }
    unsafe {
        let _ = PostMessageW(hwnd, msg, WPARAM(0), LPARAM(0));
    }
}

fn scanner_loop(state: Arc<SharedState>, tray_hwnd: HWND, running: Arc<AtomicBool>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let Ok(mut ocr) = WinRtOcr::new() else {
        return;
    };
    let mut zones: HashMap<String, ZoneRuntime> = ZONE_KEYS
        .iter()
        .map(|k| (k.to_string(), ZoneRuntime::default()))
        .collect();
    let mut rr_idx = 0usize;
    let mut gta_seen_running = false;
    let mut gta_closed_since: Option<Instant> = None;
    let mut last_gta_check = Instant::now() - Duration::from_secs(5);
    let mut last_timer_check = Instant::now();
    let mut hidden_by_alttab = false;

    while running.load(Ordering::SeqCst) {
        // Check external stop signal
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

        // Cooldown timer expiry check (every 1s)
        if last_timer_check.elapsed() >= Duration::from_secs(1) {
            last_timer_check = Instant::now();
            let expired = {
                let tpath = state.base_dir.join("sayaclar.json");
                state
                    .cooldowns
                    .lock()
                    .map(|mut cd| cd.take_expired(&tpath))
                    .unwrap_or_default()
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
                let cfg = state.config.lock().unwrap().clone();
                if cfg.dub_enabled {
                    state.dub.speak_blocking(
                        &msg,
                        "",
                        "",
                        cfg.dub_mode,
                        &cfg.piper_model,
                        cfg.dub_volume,
                        cfg.audio_ducking,
                        false,
                        true,
                    );
                }
            }
        }

        let cfg = state.config.lock().unwrap().clone();
        let paused = *state.paused.lock().unwrap();

        // GTA running / auto-exit check (every 2s, window title only)
        if last_gta_check.elapsed() >= Duration::from_secs(2) {
            last_gta_check = Instant::now();
            if is_gta_window_open() {
                gta_seen_running = true;
                gta_closed_since = None;
            } else if gta_seen_running && cfg.auto_exit_with_gta {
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

        // Alt+Tab protection (also stops active dubbing & restores GTA audio immediately!)
        if cfg.only_when_gta_focus && !is_gta_foreground() {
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

        // Priority scan for zone awaiting 200ms stability confirmation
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
                    process_zone(key, zcfg, rt, &cfg, &mut ocr, &state, tray_hwnd);
                }
            }
        }

        std::thread::sleep(Duration::from_millis(95));
    }
}

fn process_zone(
    key: &str,
    zcfg: &crate::config::ZoneRect,
    rt: &mut ZoneRuntime,
    cfg: &AppConfig,
    ocr: &mut WinRtOcr,
    state: &SharedState,
    tray_hwnd: HWND,
) {
    let spec = spec_for(key);
    let Some(img) = capture_rect(zcfg.x, zcfg.y, zcfg.width, zcfg.height) else {
        return;
    };

    let (sig, bright) = compute_bright_signature(&img);
    if bright < 25 || (cfg.hud_box_filter && spec.needs_dark_hud && !has_dark_hud_box(&img)) {
        rt.candidate_text.clear();
        if rt.visible && rt.last_seen.elapsed() > Duration::from_millis(spec.hide_after_ms) {
            rt.visible = false;
            rt.last_source.clear();
            rt.last_sig = None;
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
    let raw = match ocr.recognize(&img, spec.keep_lines, upscale, cfg.high_contrast_ocr) {
        Ok(t) => {
            if let Ok(mut m) = state.last_ocr_ms.lock() {
                *m = ocr.last_ms;
            }
            t
        }
        Err(_) => return,
    };

    let Some(clean) = sanitize_and_validate_ocr(&raw, key, spec.keep_lines) else {
        rt.candidate_text.clear();
        if rt.visible && rt.last_seen.elapsed() > Duration::from_millis(spec.hide_after_ms) {
            rt.visible = false;
            rt.last_source.clear();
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

    // Same text or 1-2 char OCR jitter -> skip re-translation & re-dubbing
    if !rt.last_source.is_empty() && text_similarity(&clean, &rt.last_source) >= 0.78 {
        rt.candidate_text.clear();
        return;
    }

    // Briefly hidden during glare and reappeared -> silently restore cached text without re-dubbing
    if let Some(rat) = rt.recent_at {
        if rat.elapsed() <= Duration::from_secs(20)
            && !rt.recent_source.is_empty()
            && !rt.recent_target.is_empty()
            && text_similarity(&clean, &rt.recent_source) >= 0.78
        {
            rt.candidate_text.clear();
            rt.last_source = clean;
            rt.recent_at = Some(Instant::now());
            rt.visible = true;
            post_ui(
                state,
                tray_hwnd,
                UiEvent::ShowZone {
                    key: key.to_string(),
                    text: rt.recent_target.clone(),
                },
                WM_APPLY_TRANSLATION,
            );
            return;
        }
    }

    // Stability debounce (~200ms, or 280ms if line ends with comma while still growing)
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
    rt.last_source = clean.clone();

    if let Some(tr) = state.translator.translate_en_to_tr(&clean, cfg.engine_mode) {
        rt.recent_source = clean.clone();
        rt.recent_target = tr.clone();
        rt.recent_at = Some(Instant::now());
        rt.visible = true;

        if let Ok(mut h) = state.history.lock() {
            h.push(spec.title, &clean, &tr);
        }
        post_ui(
            state,
            tray_hwnd,
            UiEvent::ShowZone {
                key: key.to_string(),
                text: tr.clone(),
            },
            WM_APPLY_TRANSLATION,
        );

        if spec.speakable && cfg.dub_enabled {
            state.dub.speak_blocking(
                &tr,
                &clean,
                key,
                cfg.dub_mode,
                &cfg.piper_model,
                cfg.dub_volume,
                cfg.audio_ducking,
                cfg.dub_skip_objectives,
                false,
            );
        }
    }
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
    let report = format!(
        "RUST_SELFTEST_OK | Ocr={ocr_tag} | LiveOcr={ocr_read} | AudioSessions={audio_sessions} | Sim={sim:.2} | Clean={clean_ok} | NoiseBlocked={noise_blocked} | Idiom={idiom} | IsObj={is_obj} | Polish={pol}"
    );
    let _ = std::fs::write(app_data_dir().join("selftest_result.txt"), &report);
    println!("{report}");
}

fn run_cli_mod_cmd(mode: &str) {
    let base = app_data_dir();
    let (sw, sh) = screen_size();
    let cfg = AppConfig::load_or_default(&base.join("altyazi_ayar.json"), sw, sh);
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
