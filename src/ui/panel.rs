use super::*;

// === Quick Chat Dialog (10 Customizable Slots + Live Translate) ===
struct QuickChatCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_in: HWND,
    edit_out: HWND,
    edit_slot: HWND,
    edit_slot_lbl: HWND,
    preset_btns: Vec<HWND>,
}
static QC_CTX: Mutex<usize> = Mutex::new(0);

pub fn open_quick_chat(state: Arc<SharedState>) {
    if let Ok(g) = QC_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const QuickChatCtx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(qc_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrQuickChat"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let presets = lock_safe(&state.config).quick_chat_presets.clone();
    let lang = ui_lang(&state);
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wtitle = HSTRING::from(t(
            lang,
            "GTA Online Hızlı Sohbet (10 Özelleştirilebilir Şablon + → EN)",
            "GTA Online Quick Chat (10 Custom Presets + → EN)",
        ));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrQuickChat"),
            PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            320,
            170,
            560,
            425,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        let edit_in = create_edit_box(hwnd, hinst, "", 16, 16, 396, 28);
        create_button(
            hwnd,
            hinst,
            2001,
            t(lang, "Çevir & Kopyala", "Translate & Copy"),
            422,
            16,
            110,
            28,
        );

        let whint = HSTRING::from(t(
            lang,
            "Mesaj yazıp 'Çevir & Kopyala'ya tıklayın ya da aşağıdaki 10 şablondan birine basın.",
            "Type a message and click 'Translate & Copy', or click one of the 10 presets below.",
        ));
        let edit_out = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            PCWSTR(whint.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            54,
            516,
            54,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_out);

        let mut preset_btns = Vec::new();
        for idx in 0..10usize {
            let label = presets.get(idx).map(|(l, _)| l.as_str()).unwrap_or(t(
                lang,
                "Boş Slot",
                "Empty Slot",
            ));
            let col = (idx % 2) as i32;
            let row = (idx / 2) as i32;
            let x = 16 + col * 264;
            let y = 120 + row * 36;
            let wl = HSTRING::from(format!("{}. {label}", idx + 1));
            let b = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                PCWSTR(wl.as_ptr()),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                x,
                y,
                252,
                30,
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::HMENU((2010 + idx) as *mut _),
                hinst,
                None,
            )
            .unwrap_or_default();
            apply_dialog_font(b);
            preset_btns.push(b);
        }

        create_label(
            hwnd,
            hinst,
            t(
                lang,
                "Şablon Güncelle — Slot (1-10):",
                "Update Preset — Slot (1-10):",
            ),
            16,
            312,
            195,
            20,
        );
        let edit_slot = create_edit_box(hwnd, hinst, "1", 214, 310, 40, 24);
        create_label(hwnd, hinst, t(lang, "Başlık:", "Label:"), 264, 312, 50, 20);
        let edit_slot_lbl = create_edit_box(
            hwnd,
            hinst,
            t(lang, "Yeni Şablon", "New Preset"),
            316,
            310,
            216,
            24,
        );
        create_button(
            hwnd,
            hinst,
            2002,
            t(lang, "Üstteki Mesajı Slota Kaydet", "Save Top Text to Slot"),
            16,
            344,
            250,
            30,
        );
        create_button(
            hwnd,
            hinst,
            2003,
            t(lang, "Kapat", "Close"),
            432,
            344,
            100,
            30,
        );

        let ctx = Box::new(QuickChatCtx {
            hwnd,
            state,
            edit_in,
            edit_out,
            edit_slot,
            edit_slot_lbl,
            preset_btns,
        });
        if let Ok(mut g) = QC_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn qc_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = QC_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const QuickChatCtx);
                if (2010..2020).contains(&id) {
                    let idx = id - 2010;
                    let presets = lock_safe(&ctx.state.config).quick_chat_presets.clone();
                    if let Some((_, en)) = presets.get(idx) {
                        set_clipboard_text(en);
                        let w = HSTRING::from(format!("Panoya kopyalandı: {en}"));
                        let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                    }
                } else if id == 2002 {
                    let slot_idx = read_edit_text(ctx.edit_slot)
                        .trim()
                        .parse::<usize>()
                        .unwrap_or(1)
                        .clamp(1, 10)
                        - 1;
                    let lbl = read_edit_text(ctx.edit_slot_lbl).trim().to_string();
                    let msg_txt = read_edit_text(ctx.edit_in).trim().to_string();
                    if !lbl.is_empty() && !msg_txt.is_empty() {
                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            while cfg.quick_chat_presets.len() <= slot_idx {
                                cfg.quick_chat_presets
                                    .push(("Boş Slot".into(), String::new()));
                            }
                            cfg.quick_chat_presets[slot_idx] = (lbl.clone(), msg_txt);
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        if let Some(&b) = ctx.preset_btns.get(slot_idx) {
                            let wl = HSTRING::from(format!("{}. {lbl}", slot_idx + 1));
                            let _ = SetWindowTextW(b, PCWSTR(wl.as_ptr()));
                        }
                        let w = HSTRING::from(format!("Slot {} güncellendi ✓", slot_idx + 1));
                        let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                    } else {
                        let w = HSTRING::from(
                            "Önce üstteki kutuya İngilizce mesajı ve aşağıya başlığı yazın.",
                        );
                        let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                    }
                } else if id == 2003 {
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                } else if id == 2001 {
                    let txt = read_edit_text(ctx.edit_in);
                    let cfg = lock_safe(&ctx.state.config).clone();
                    if !txt.trim().is_empty() {
                        if let Some(en) = ctx.state.translator.translate_chat_to_en_ex(
                            &txt,
                            &cfg.target_lang,
                            cfg.engine_mode,
                            &cfg.deepl_api_key,
                            &cfg.libretranslate_url,
                        ) {
                            set_clipboard_text(&en);
                            let w = HSTRING::from(format!("Panoya kopyalandı:\r\n{en}"));
                            let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                        } else {
                            let w = HSTRING::from(
                                "Çeviri yapılamadı (internet/Ollama bağlantısını kontrol edin).",
                            );
                            let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                        }
                    }
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = QC_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut QuickChatCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === Control Panel Window (Ctrl+Alt+M) ===
struct ControlPanelCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    chk_zones: Vec<(String, HWND)>,
    chk_cover: HWND,
    chk_cinematic: HWND,
    chk_alttab: HWND,
    chk_hudbox: HWND,
    chk_dub: HWND,
    chk_duck: HWND,
    chk_skip_obj: HWND,
    chk_startup: HWND,
    chk_mask_players: HWND,
}
static CP_CTX: Mutex<usize> = Mutex::new(0);

pub fn open_control_panel(state: Arc<SharedState>) {
    if let Ok(g) = CP_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const ControlPanelCtx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(cp_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrPanel"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let cfg = lock_safe(&state.config).clone();
    let lang = cfg.ui_lang;
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let title_str = format!(
            "GTA 5 Online TR — {} (v{CURRENT_VERSION})",
            t(lang, "Kontrol Paneli", "Control Panel")
        );
        let title_w = HSTRING::from(title_str);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrPanel"),
            PCWSTR(title_w.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            320,
            150,
            540,
            545,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        let mut chk_zones = Vec::new();
        let mut y = 16;
        for (i, spec) in ZONE_SPECS.iter().enumerate() {
            let en = cfg.zones.get(spec.key).map(|z| z.enabled).unwrap_or(false);
            let h = create_checkbox(hwnd, hinst, 3000 + i, spec.title, 18, y, 250, en);
            chk_zones.push((spec.key.to_string(), h));
            y += 28;
        }

        let chk_cover = create_checkbox(
            hwnd,
            hinst,
            3010,
            t(
                lang,
                "İngilizce Metnin Üstünü Ört",
                "Cover Original Subtitle",
            ),
            18,
            170,
            255,
            cfg.cover_mode,
        );
        let chk_cinematic = create_checkbox(
            hwnd,
            hinst,
            3013,
            t(
                lang,
                "Sinematik Kutusuz Altyazı (Kenarlıklı)",
                "Cinematic Borderless Subtitles",
            ),
            18,
            198,
            275,
            cfg.cinematic_subtitles,
        );
        let chk_alttab = create_checkbox(
            hwnd,
            hinst,
            3011,
            t(
                lang,
                "Yalnızca Oyun Öndeyken Çevir",
                "Only Translate When Game Focused",
            ),
            18,
            226,
            265,
            cfg.only_when_gta_focus,
        );
        let chk_hudbox = create_checkbox(
            hwnd,
            hinst,
            3012,
            t(
                lang,
                "HUD Kutu Filtresi (3D Tabela Engeli)",
                "HUD Box Filter (Block 3D Signs)",
            ),
            18,
            254,
            270,
            cfg.hud_box_filter,
        );
        let chk_dub = create_checkbox(
            hwnd,
            hinst,
            3020,
            t(
                lang,
                "AI Türkçe Dublaj Aktif (Ctrl+Alt+D)",
                "Enable AI Voice Dubbing",
            ),
            18,
            290,
            280,
            cfg.dub_enabled,
        );
        let chk_duck = create_checkbox(
            hwnd,
            hinst,
            3021,
            t(
                lang,
                "Dublajda GTA Sesini Kıs (Ducking)",
                "Duck Game Audio During Dubbing",
            ),
            18,
            318,
            280,
            cfg.audio_ducking,
        );
        let chk_skip_obj = create_checkbox(
            hwnd,
            hinst,
            3022,
            t(
                lang,
                "Kısa Görev Hedeflerini Seslendirme",
                "Skip Short Mission Objectives in TTS",
            ),
            18,
            346,
            280,
            cfg.dub_skip_objectives,
        );
        let chk_startup = create_checkbox(
            hwnd,
            hinst,
            3023,
            t(
                lang,
                "Windows ile Otomatik Başlat",
                "Launch Automatically with Windows",
            ),
            18,
            374,
            280,
            is_run_at_startup(),
        );
        let chk_mask_players = create_checkbox(
            hwnd,
            hinst,
            3024,
            t(
                lang,
                "Oyuncu Adlarını Maskele (Gizlilik)",
                "Mask Player Names (Privacy)",
            ),
            18,
            402,
            280,
            cfg.mask_player_names,
        );

        let buttons = [
            (
                3106usize,
                t(lang, "Anlık Ekran Çevir (Snip)", "One-Shot Screen Snip"),
                306,
                16,
            ),
            (
                3109usize,
                t(
                    lang,
                    "Bölgeleri Sürükle / Boyutlandır",
                    "Move & Resize All Zones",
                ),
                306,
                52,
            ),
            (
                3110usize,
                t(lang, "API & Motor Ayarları", "API & Engine Settings"),
                306,
                88,
            ),
            (
                3111usize,
                t(lang, "Özel Sözlük Düzenleyici", "Custom Glossary Editor"),
                306,
                124,
            ),
            (
                3112usize,
                t(lang, "Oyun İçi Not Defteri", "Game Notes Pad"),
                306,
                160,
            ),
            (
                3101usize,
                t(lang, "Hızlı Sohbet (→ EN)", "Quick Chat (→ EN)"),
                306,
                196,
            ),
            (
                3102usize,
                t(lang, "Soygun & Sayaçlar", "Heist & Cooldowns"),
                306,
                232,
            ),
            (
                3103usize,
                t(lang, "Temiz Online Moduna Geç", "Switch to Clean Online"),
                306,
                268,
            ),
            (
                3104usize,
                t(lang, "Modlu Hikaye Moduna Geç", "Switch to Modded Story"),
                306,
                304,
            ),
            (
                3107usize,
                t(lang, "Kurulum / Sistem Kontrolü", "Setup / System Check"),
                306,
                340,
            ),
            (
                3108usize,
                t(lang, "Güncellemeleri Denetle", "Check for Updates"),
                306,
                376,
            ),
            (
                3105usize,
                t(lang, "Kaydet & Kapat", "Save & Close"),
                306,
                456,
            ),
        ];
        for (id, label, bx, by) in buttons {
            let wl = HSTRING::from(label);
            if let Ok(b) = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                PCWSTR(wl.as_ptr()),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                bx,
                by,
                204,
                30,
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::HMENU(id as *mut _),
                hinst,
                None,
            ) {
                apply_dialog_font(b);
            }
        }

        let ctx = Box::new(ControlPanelCtx {
            hwnd,
            state,
            chk_zones,
            chk_cover,
            chk_cinematic,
            chk_alttab,
            chk_hudbox,
            chk_dub,
            chk_duck,
            chk_skip_obj,
            chk_startup,
            chk_mask_players,
        });
        if let Ok(mut g) = CP_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn create_checkbox(
    parent: HWND,
    hinst: windows::Win32::Foundation::HMODULE,
    id: usize,
    label: &str,
    x: i32,
    y: i32,
    w: i32,
    checked: bool,
) -> HWND {
    let wl = HSTRING::from(label);
    let h = CreateWindowExW(
        Default::default(),
        w!("BUTTON"),
        PCWSTR(wl.as_ptr()),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        x,
        y,
        w,
        24,
        parent,
        windows::Win32::UI::WindowsAndMessaging::HMENU(id as *mut _),
        hinst,
        None,
    )
    .unwrap_or_default();
    SendMessageW(h, BM_SETCHECK, WPARAM(usize::from(checked)), LPARAM(0));
    apply_dialog_font(h);
    h
}

unsafe fn is_checked(hwnd: HWND) -> bool {
    SendMessageW(hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 != 0
}

unsafe extern "system" fn cp_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = CP_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const ControlPanelCtx);
                if id == 3101 {
                    open_quick_chat(ctx.state.clone());
                } else if id == 3102 {
                    open_heist_window(ctx.state.clone());
                } else if id == 3106 {
                    // Post asynchronously so we NEVER hold TRAY_PTR lock across the modal snip loop!
                    let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                    if th != 0 {
                        let _ = PostMessageW(
                            HWND(th as *mut _),
                            WM_COMMAND,
                            WPARAM(CMD_SNIP),
                            LPARAM(0),
                        );
                    }
                } else if id == 3107 {
                    run_setup_wizard(&ctx.state);
                } else if id == 3108 {
                    let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                    if th != 0 {
                        let _ = PostMessageW(
                            HWND(th as *mut _),
                            WM_COMMAND,
                            WPARAM(CMD_CHECK_UPDATE),
                            LPARAM(0),
                        );
                    }
                } else if id == 3109 {
                    let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                    if th != 0 {
                        let _ = PostMessageW(
                            HWND(th as *mut _),
                            WM_COMMAND,
                            WPARAM(CMD_EDIT_ZONES),
                            LPARAM(0),
                        );
                    }
                } else if id == 3110 {
                    open_api_settings(ctx.state.clone());
                } else if id == 3111 {
                    open_glossary_editor(ctx.state.clone());
                } else if id == 3112 {
                    open_notes_window(ctx.state.clone());
                } else if id == 3103 || id == 3104 {
                    let cfg = lock_safe(&ctx.state.config).clone();
                    let gdir = PathBuf::from(&cfg.gta_game_dir);
                    let bdir = ctx.state.base_dir.join("Yedek_Modlar");
                    let running = crate::capture::is_gta_window_open();
                    if id == 3103 {
                        match switch_to_online(&gdir, &bdir, running) {
                            Ok(n) => show_info_box(
                                "Online Modu",
                                &format!("{n} mod yedeklendi. Online'a güvenle girebilirsiniz."),
                                false,
                            ),
                            Err(e) => show_info_box("Hata", &e, true),
                        }
                    } else {
                        match switch_to_story(&gdir, &bdir, running) {
                            Ok(n) => show_info_box(
                                "Hikaye Modu",
                                &format!("{n} mod geri yüklendi."),
                                false,
                            ),
                            Err(e) => show_info_box("Hata", &e, true),
                        }
                    }
                } else if id == 3105 || (3000..=3025).contains(&id) {
                    {
                        let mut cfg = lock_safe(&ctx.state.config);
                        for (key, h) in &ctx.chk_zones {
                            if let Some(z) = cfg.zones.get_mut(key) {
                                z.enabled = is_checked(*h);
                            }
                        }
                        cfg.cover_mode = is_checked(ctx.chk_cover);
                        cfg.cinematic_subtitles = is_checked(ctx.chk_cinematic);
                        cfg.only_when_gta_focus = is_checked(ctx.chk_alttab);
                        cfg.hud_box_filter = is_checked(ctx.chk_hudbox);
                        cfg.dub_enabled = is_checked(ctx.chk_dub);
                        cfg.audio_ducking = is_checked(ctx.chk_duck);
                        cfg.dub_skip_objectives = is_checked(ctx.chk_skip_obj);
                        cfg.mask_player_names = is_checked(ctx.chk_mask_players);
                        if id == 3023 {
                            let _ = set_run_at_startup(is_checked(ctx.chk_startup));
                        }
                        if !cfg.dub_enabled {
                            ctx.state.dub.stop_playback();
                            ctx.state.dub.stop_worker();
                        }
                        let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                    }
                    let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                    if th != 0 {
                        let _ = PostMessageW(
                            HWND(th as *mut _),
                            WM_APPLY_VISUALS,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                    if id == 3105 {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = CP_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut ControlPanelCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === Custom Heist Cut Calculator & All 6 Cooldown Timers Window ===
struct HeistCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_base: HWND,
    edit_sec: HWND,
    edit_fee: HWND,
    chk_hard: HWND,
    edit_cuts: [HWND; 4],
    out_box: HWND,
}
static HEIST_CTX: Mutex<usize> = Mutex::new(0);

pub fn open_heist_window(state: Arc<SharedState>) {
    if let Ok(g) = HEIST_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const HeistCtx);
                render_heist_from_inputs(ctx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(heist_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrHeist"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let lang = ui_lang(&state);
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wtitle = HSTRING::from(t(
            lang,
            "GTA Online — Soygun Payı Hesaplayıcı & 6 Cooldown Sayacı",
            "GTA Online — Heist Cut Calculator & 6 Cooldown Timers",
        ));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrHeist"),
            PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            300,
            130,
            600,
            560,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        create_label(
            hwnd,
            hinst,
            t(lang, "Ana Ganimet ($):", "Primary Loot ($):"),
            16,
            12,
            130,
            18,
        );
        create_label(
            hwnd,
            hinst,
            t(lang, "İkincil ($):", "Secondary ($):"),
            162,
            12,
            120,
            18,
        );
        create_label(
            hwnd,
            hinst,
            t(lang, "Kesinti (%):", "Fee (%):"),
            298,
            12,
            90,
            18,
        );
        let edit_base = create_edit_box(hwnd, hinst, "1300000", 16, 32, 136, 24);
        let edit_sec = create_edit_box(hwnd, hinst, "450000", 162, 32, 126, 24);
        let edit_fee = create_edit_box(hwnd, hinst, "12", 298, 32, 72, 24);
        let chk_hard = create_checkbox(
            hwnd,
            hinst,
            4011,
            t(lang, "Hard Mode (+%10)", "Hard Mode (+10%)"),
            384,
            32,
            185,
            false,
        );

        create_label(hwnd, hinst, "Host (%):", 16, 64, 72, 18);
        create_label(
            hwnd,
            hinst,
            t(lang, "Oyuncu 2:", "Player 2:"),
            100,
            64,
            72,
            18,
        );
        create_label(
            hwnd,
            hinst,
            t(lang, "Oyuncu 3:", "Player 3:"),
            184,
            64,
            72,
            18,
        );
        create_label(
            hwnd,
            hinst,
            t(lang, "Oyuncu 4:", "Player 4:"),
            268,
            64,
            72,
            18,
        );
        let c0 = create_edit_box(hwnd, hinst, "85", 16, 84, 72, 24);
        let c1 = create_edit_box(hwnd, hinst, "15", 100, 84, 72, 24);
        let c2 = create_edit_box(hwnd, hinst, "0", 184, 84, 72, 24);
        let c3 = create_edit_box(hwnd, hinst, "0", 268, 84, 72, 24);
        create_button(
            hwnd,
            hinst,
            4010,
            t(lang, "Hesapla", "Calculate"),
            356,
            82,
            100,
            28,
        );
        create_button(hwnd, hinst, 4001, "Cayo 85/15", 466, 82, 102, 28);

        let out_box = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            118,
            552,
            235,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(out_box);

        let timer_btns = [
            (4003usize, t(lang, "Cayo Solo (144dk)", "Cayo Solo (144m)")),
            (4007usize, t(lang, "Cayo Ekip (48dk)", "Cayo Team (48m)")),
            (4004usize, t(lang, "Gece Kulübü (48dk)", "Nightclub (48m)")),
            (4005usize, t(lang, "Bunker (140dk)", "Bunker (140m)")),
            (4008usize, t(lang, "Asit Lab (180dk)", "Acid Lab (180m)")),
            (4009usize, t(lang, "Şans Çarkı (24s)", "Lucky Wheel (24h)")),
            (
                4002usize,
                t(lang, "Casino Elmas (50/50)", "Casino Diamonds (50/50)"),
            ),
            (4012usize, t(lang, "Sayaçları Sıfırla", "Reset All Timers")),
            (4006usize, t(lang, "Durumu Yenile", "Refresh Status")),
        ];
        for (i, (id, lbl)) in timer_btns.iter().enumerate() {
            let x = 16 + ((i % 3) as i32) * 188;
            let y = 366 + ((i / 3) as i32) * 38;
            create_button(hwnd, hinst, *id, lbl, x, y, 176, 30);
        }

        let ctx = Box::new(HeistCtx {
            hwnd,
            state,
            edit_base,
            edit_sec,
            edit_fee,
            chk_hard,
            edit_cuts: [c0, c1, c2, c3],
            out_box,
        });
        render_heist_from_inputs(&ctx);
        if let Ok(mut g) = HEIST_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe fn set_heist_preset(
    ctx: &HeistCtx,
    base: &str,
    sec: &str,
    fee: &str,
    hard: bool,
    cuts: [&str; 4],
) {
    let wb = HSTRING::from(base);
    let ws = HSTRING::from(sec);
    let wf = HSTRING::from(fee);
    let _ = SetWindowTextW(ctx.edit_base, PCWSTR(wb.as_ptr()));
    let _ = SetWindowTextW(ctx.edit_sec, PCWSTR(ws.as_ptr()));
    let _ = SetWindowTextW(ctx.edit_fee, PCWSTR(wf.as_ptr()));
    SendMessageW(
        ctx.chk_hard,
        BM_SETCHECK,
        WPARAM(usize::from(hard)),
        LPARAM(0),
    );
    for (i, c) in cuts.iter().enumerate() {
        let wc = HSTRING::from(*c);
        let _ = SetWindowTextW(ctx.edit_cuts[i], PCWSTR(wc.as_ptr()));
    }
}

unsafe fn render_heist_from_inputs(ctx: &HeistCtx) {
    let parse_f = |h: HWND, def: f64| -> f64 {
        read_edit_text(h)
            .replace(['.', ',', '$', ' '], "")
            .parse::<f64>()
            .unwrap_or(def)
    };
    let parse_u = |h: HWND| -> u32 {
        read_edit_text(h)
            .trim()
            .parse::<u32>()
            .unwrap_or(0)
            .min(100)
    };
    let base = parse_f(ctx.edit_base, 1_300_000.0);
    let sec = parse_f(ctx.edit_sec, 0.0);
    let fee = read_edit_text(ctx.edit_fee)
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .unwrap_or(12.0);
    let hard = is_checked(ctx.chk_hard);
    let cuts = [
        parse_u(ctx.edit_cuts[0]),
        parse_u(ctx.edit_cuts[1]),
        parse_u(ctx.edit_cuts[2]),
        parse_u(ctx.edit_cuts[3]),
    ];
    let r = calculate_heist(&HeistInput {
        base_loot: base,
        secondary_loot: sec,
        hard_mode: hard,
        fee_percent: fee,
        cuts,
    });
    let mut s = format!(
        "=== SOYGUN PAYI HESAPLAYICI {} ===\r\n\
         Brüt Ganimet : {}  |  Kesinti (%{fee}): -{}\r\n\
         Net Dağıtım  : {}  |  Toplam Pay: %{}{}\r\n\
         Host (%{}) : {}   |   Oyuncu 2 (%{}) : {}\r\n\
         Oyuncu 3 (%{}) : {}   |   Oyuncu 4 (%{}) : {}\r\n\r\n\
         === AKTİF COOLDOWN SAYAÇLARI (6 Adet) ===\r\n",
        if hard { "[HARD +%10]" } else { "[NORMAL]" },
        format_dollars(r.gross),
        format_dollars(r.fee_amount),
        format_dollars(r.net),
        r.total_cut_pct,
        if r.total_cut_pct != 100 {
            "  (UYARI: %100 değil!)"
        } else {
            ""
        },
        cuts[0],
        format_dollars(r.player_payouts[0]),
        cuts[1],
        format_dollars(r.player_payouts[1]),
        cuts[2],
        format_dollars(r.player_payouts[2]),
        cuts[3],
        format_dollars(r.player_payouts[3]),
    );
    if let Ok(cd) = ctx.state.cooldowns.lock() {
        for p in COOLDOWN_PRESETS {
            s.push_str(&format!("{:<38} : {}\r\n", p.name, cd.remaining_str(p.key)));
        }
    }
    let w = HSTRING::from(s);
    let _ = SetWindowTextW(ctx.out_box, PCWSTR(w.as_ptr()));
}

unsafe extern "system" fn heist_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = HEIST_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const HeistCtx);
                let tpath = ctx.state.base_dir.join("sayaclar.json");
                match id {
                    4001 => {
                        set_heist_preset(
                            ctx,
                            "1300000",
                            "450000",
                            "12",
                            false,
                            ["85", "15", "0", "0"],
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4002 => {
                        set_heist_preset(ctx, "3290000", "0", "25", false, ["50", "50", "0", "0"]);
                        render_heist_from_inputs(ctx);
                    }
                    4003 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "CayoSolo",
                            "Cayo Perico (Solo Bekleme)",
                            144,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4007 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "CayoTeam",
                            "Cayo Perico (Ekip Bekleme)",
                            48,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4004 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "Nightclub",
                            "Gece Kulübü Kasası",
                            48,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4005 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "Bunker",
                            "Bunker Üretim / İkmal",
                            140,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4008 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "AcidLab",
                            "Asit Laboratuvarı",
                            180,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4009 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "Wheel",
                            "Casino Şans Çarkı",
                            1440,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4012 => {
                        lock_safe(&ctx.state.cooldowns).clear_all(&tpath);
                        render_heist_from_inputs(ctx);
                    }
                    4006 | 4010 | 4011 => render_heist_from_inputs(ctx),
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = HEIST_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut HeistCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
