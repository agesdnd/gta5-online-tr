use super::*;

pub struct TrayController {
    pub hwnd: HWND,
    pub overlays: OverlayManager,
    pub wireframe_until: Option<std::time::Instant>,
    pub test_until: Option<std::time::Instant>,
    pub hotkeys_ok: usize,
    pub state: Arc<SharedState>,
}

static TRAY_PTR: Mutex<usize> = Mutex::new(0);

impl TrayController {
    pub fn create(state: Arc<SharedState>) -> Box<Self> {
        register_tray_class();
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("GTA5OnlineTrTrayHost"),
                w!("GTA 5 Online TR"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                HWND::default(),
                None,
                GetModuleHandleW(None).unwrap_or_default(),
                None,
            )
            .expect("tray window failed")
        };

        state.tray_hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
        let cfg = lock_safe(&state.config).clone();
        let overlays = OverlayManager::new(&cfg);

        add_tray_icon(hwnd);

        let mut boxed = Box::new(Self {
            hwnd,
            overlays,
            wireframe_until: None,
            test_until: None,
            hotkeys_ok: 0,
            state,
        });
        boxed.register_hotkeys(cfg.hotkey_modifier, &cfg.disabled_hotkeys);
        *lock_safe(&TRAY_PTR) = (&mut *boxed as *mut TrayController) as usize;
        boxed
    }

    pub fn register_hotkeys(&mut self, modifier: HotkeyModifier, disabled: &[String]) -> usize {
        let bindings = [
            ("Panel", HK_PANEL, 0x4Du32),         // M
            ("Snip", HK_SNIP, 0x54u32),           // T
            ("Region", HK_REGION, 0x52u32),       // R
            ("QuickChat", HK_QUICKCHAT, 0x59u32), // Y
            ("Heist", HK_HEIST, 0x4Eu32),         // N
            ("Dub", HK_DUB, 0x44u32),             // D
            ("History", HK_HISTORY, 0x48u32),     // H
            ("Pause", HK_PAUSE, 0x50u32),         // P
            ("Exit", HK_EXIT, 0x51u32),           // Q
        ];
        let mods = modifier_bits(modifier);
        let mut ok_count = 0usize;
        unsafe {
            for (_, hk, _) in bindings {
                let _ = UnregisterHotKey(self.hwnd, hk);
            }
            for (name, hk, vk) in bindings {
                if disabled.iter().any(|d| d.eq_ignore_ascii_case(name)) {
                    continue;
                }
                if RegisterHotKey(self.hwnd, hk, mods, vk).is_ok() {
                    ok_count += 1;
                }
            }
        }
        self.hotkeys_ok = ok_count;
        ok_count
    }

    pub fn show_balloon(&self, title: &str, body: &str) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_INFO,
            ..Default::default()
        };
        write_utf16_slice(&mut nid.szInfoTitle, title);
        write_utf16_slice(&mut nid.szInfo, body);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn cleanup(&mut self) {
        if let Ok(mut p) = TRAY_PTR.lock() {
            *p = 0;
        }
        unsafe {
            for hk in [
                HK_PAUSE,
                HK_EXIT,
                HK_HISTORY,
                HK_QUICKCHAT,
                HK_DUB,
                HK_PANEL,
                HK_HEIST,
                HK_REGION,
                HK_SNIP,
            ] {
                let _ = UnregisterHotKey(self.hwnd, hk);
            }
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.state.dub.stop_playback();
        self.state.dub.stop_worker();
        self.state.translator.save_cache_now();
        self.overlays.destroy_all();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    pub fn drain_ui_events(&mut self) {
        let now = std::time::Instant::now();
        if let Some(until) = self.wireframe_until {
            if now >= until {
                self.wireframe_until = None;
                self.overlays.close_wireframes();
            }
        }
        if let Some(until) = self.test_until {
            if now >= until {
                self.test_until = None;
                self.overlays.hide_all();
            }
        }

        let events = {
            let Ok(mut q) = self.state.pending_ui_events.lock() else {
                return;
            };
            std::mem::take(&mut *q)
        };
        if events.is_empty() {
            return;
        }
        let cfg = lock_safe(&self.state.config).clone();
        for ev in events {
            match ev {
                UiEvent::ShowZone {
                    key,
                    text,
                    speaker_rgb,
                } => {
                    if self.test_until.is_none() {
                        self.overlays.show_text_ex(&key, &text, &cfg, speaker_rgb);
                    }
                }
                UiEvent::HideZone { key } => {
                    if self.test_until.is_none() {
                        self.overlays.hide_zone(&key);
                    }
                }
                UiEvent::HideAll => {
                    if self.test_until.is_none() {
                        self.overlays.hide_all();
                    }
                }
                UiEvent::Balloon { title, body } => {
                    self.show_balloon(&title, &body);
                }
            }
        }
    }

    fn save_cfg(&self, cfg: &AppConfig) {
        let _ = cfg.save_atomic(&self.state.base_dir.join("altyazi_ayar.json"));
    }

    fn show_context_menu(&self) -> usize {
        let cfg = lock_safe(&self.state.config).clone();
        let lang = cfg.ui_lang;
        let hk = cfg.hotkey_modifier.prefix();
        let paused = *lock_safe(&self.state.paused);
        let backend = lock_safe(&self.state.capture_backend).clone();
        let active_zones = ZONE_KEYS
            .iter()
            .filter(|k| cfg.zones.get(**k).map(|z| z.enabled).unwrap_or(false))
            .count();

        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return 0;
            };
            let status_txt = if paused {
                format!("v{CURRENT_VERSION} — {}", t(lang, "Duraklatıldı", "Paused"))
            } else {
                format!(
                    "v{CURRENT_VERSION} — {} ({active_zones} {}{} | {backend})",
                    t(lang, "Aktif", "Active"),
                    t(lang, "Bölge", "Zones"),
                    if cfg.dub_enabled { " + Dublaj" } else { "" }
                )
            };
            append_item(menu, 0, &status_txt, MF_GRAYED);
            let ocr_txt = format!(
                "OCR: {} {} | {}: {} | {}: {}",
                self.state.ocr_lang,
                if self.state.ocr_is_english {
                    "✓"
                } else {
                    "(en-US)"
                },
                t(lang, "Dil", "Lang"),
                target_lang_name(&cfg.target_lang),
                t(lang, "Önbellek", "Cache"),
                self.state.translator.cache_count()
            );
            append_item(menu, 0, &ocr_txt, MF_GRAYED);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            append_item(
                menu,
                CMD_PANEL,
                &format!(
                    "{} ({hk}+M)",
                    t(lang, "Kontrol Panelini Aç", "Open Control Panel")
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_SNIP,
                &format!(
                    "{} ({hk}+T)",
                    t(lang, "Anlık Menü / Ekran Çevirisi", "One-Shot Screen Snip")
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_QUICKCHAT,
                &format!(
                    "{} ({hk}+Y)",
                    t(lang, "Hızlı Sohbet → EN", "Quick Chat → EN")
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_HEIST,
                &format!(
                    "{} ({hk}+N)",
                    t(
                        lang,
                        "Soygun Hesaplayıcı & Sayaçlar",
                        "Heist Calculator & Cooldowns"
                    )
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_NOTES,
                t(
                    lang,
                    "Oyun İçi Not Defteri (gta_notlar.txt)",
                    "Game Notes Pad (gta_notlar.txt)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_SESSION,
                t(
                    lang,
                    "Oturum Kazanç Takipçisi ($)",
                    "Session Earnings Tracker ($)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_HISTORY,
                &format!(
                    "{} ({hk}+H)",
                    t(
                        lang,
                        "Çeviri Geçmişi & Dışa Aktar",
                        "Translation History & Export"
                    )
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_GLOSSARY,
                t(
                    lang,
                    "Özel Sözlük Düzenleyici (sozluk.json)",
                    "Custom Glossary Editor (sozluk.json)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_API_SETTINGS,
                t(
                    lang,
                    "API & Motor Ayarları (DeepL / Libre / Ollama)",
                    "API & Engine Settings (DeepL / Libre / Ollama)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_DIAG,
                t(
                    lang,
                    "Tanılama, Metrikler & Kısayollar",
                    "Diagnostics, Metrics & Hotkeys",
                ),
                MF_STRING,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            // Profiles submenu
            if let Ok(sub_prof) = CreatePopupMenu() {
                append_item(
                    sub_prof,
                    CMD_PROF_STORY,
                    AppProfile::StoryMission.label(),
                    MF_STRING,
                );
                append_item(
                    sub_prof,
                    CMD_PROF_ONLINE,
                    AppProfile::OnlineFreemode.label(),
                    MF_STRING,
                );
                append_item(
                    sub_prof,
                    CMD_PROF_PRIVACY,
                    AppProfile::StreamerPrivacy.label(),
                    MF_STRING,
                );
                append_popup(
                    menu,
                    sub_prof,
                    t(lang, "Hazır Profiller (Tek Tık)", "Presets / Profiles"),
                );
            }

            // Target Game submenu (Multi-Game Support)
            if let Ok(sub_game) = CreatePopupMenu() {
                append_check(
                    sub_game,
                    CMD_GAME_GTA5,
                    &TargetGame::Gta5.label(lang),
                    matches!(cfg.target_game, TargetGame::Gta5),
                );
                append_check(
                    sub_game,
                    CMD_GAME_RDR2,
                    &TargetGame::Rdr2.label(lang),
                    matches!(cfg.target_game, TargetGame::Rdr2),
                );
                append_check(
                    sub_game,
                    CMD_GAME_ANY,
                    &TargetGame::AnyWindow.label(lang),
                    matches!(cfg.target_game, TargetGame::AnyWindow),
                );
                append_popup(
                    menu,
                    sub_game,
                    t(
                        lang,
                        "Hedef Oyun (GTA 5 / RDR2 / Evrensel)",
                        "Target Game (GTA 5 / RDR2 / Universal)",
                    ),
                );
            }

            // Dublaj submenu
            if let Ok(sub_dub) = CreatePopupMenu() {
                append_check(
                    sub_dub,
                    CMD_DUB_TOGGLE,
                    "AI Dublaj Aktif (Ctrl+Alt+D)",
                    cfg.dub_enabled,
                );
                let _ = AppendMenuW(sub_dub, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_dub,
                    CMD_DUB_LOCAL,
                    DubMode::Local.label(),
                    cfg.dub_mode == DubMode::Local,
                );
                append_check(
                    sub_dub,
                    CMD_DUB_PIPER,
                    DubMode::Piper.label(),
                    cfg.dub_mode == DubMode::Piper,
                );
                append_check(
                    sub_dub,
                    CMD_DUB_NEURAL,
                    DubMode::Neural.label(),
                    cfg.dub_mode == DubMode::Neural,
                );
                let _ = AppendMenuW(sub_dub, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_dub,
                    CMD_DUB_DUCK,
                    "Dublajda GTA Sesini Kıs (Audio Ducking)",
                    cfg.audio_ducking,
                );
                append_check(
                    sub_dub,
                    CMD_DUB_SKIP_OBJ,
                    "Kısa Görev Hedeflerini Seslendirme (Sadece Diyalog)",
                    cfg.dub_skip_objectives,
                );
                append_item(
                    sub_dub,
                    CMD_DUB_TEST,
                    t(
                        lang,
                        "Test Dublajı Dinle (Lester)",
                        "Play Test Dubbing (Lester)",
                    ),
                    MF_STRING,
                );
                let _ = AppendMenuW(sub_dub, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_dub,
                    CMD_STT_TOGGLE,
                    t(
                        lang,
                        "Canlı Oyun Sesi Altyazısı — WASAPI Loopback + Whisper (Beta)",
                        "Live Game Audio Subtitles — WASAPI Loopback + Whisper (Beta)",
                    ),
                    cfg.stt_enabled,
                );
                append_popup(
                    menu,
                    sub_dub,
                    t(
                        lang,
                        "AI Türkçe Dublaj & Canlı Ses (STT)",
                        "AI Voice Dubbing & Live Audio (STT)",
                    ),
                );
            }

            // Zones & Picker submenu
            if let Ok(sub_zones) = CreatePopupMenu() {
                for (i, spec) in ZONE_SPECS.iter().enumerate() {
                    let en = cfg.zones.get(spec.key).map(|z| z.enabled).unwrap_or(false);
                    append_check(sub_zones, CMD_ZONE_BASE + i, spec.title, en);
                }
                let _ = AppendMenuW(sub_zones, MF_SEPARATOR, 0, PCWSTR::null());
                append_item(
                    sub_zones,
                    CMD_EDIT_ZONES,
                    "Tüm Bölgeleri Ekranda Sürükle & Boyutlandır",
                    MF_STRING,
                );
                append_item(
                    sub_zones,
                    CMD_WIREFRAME,
                    "Tüm Bölgeleri Çerçeveli Göster (5 sn)",
                    MF_STRING,
                );
                for (i, spec) in ZONE_SPECS.iter().enumerate() {
                    let lbl = if i == 0 {
                        format!("{} Bölgesini Fareyle Seç (Ctrl+Alt+R)", spec.title)
                    } else {
                        format!("{} Bölgesini Fareyle Seç", spec.title)
                    };
                    append_item(sub_zones, CMD_PICK_ZONE_BASE + i, &lbl, MF_STRING);
                }
                let _ = AppendMenuW(sub_zones, MF_SEPARATOR, 0, PCWSTR::null());
                append_item(
                    sub_zones,
                    CMD_RESET_MONITOR,
                    "Ultrawide / Aktif Monitöre Sıfırla",
                    MF_STRING,
                );
                append_popup(menu, sub_zones, "Çeviri Bölgeleri & Seçici");
            }

            // Target Language submenu
            if let Ok(sub_lang) = CreatePopupMenu() {
                for (i, (code, name)) in TARGET_LANGS.iter().enumerate() {
                    let label = format!("{name} ({code})");
                    append_check(
                        sub_lang,
                        CMD_LANG_BASE + i,
                        &label,
                        cfg.target_lang.eq_ignore_ascii_case(code),
                    );
                }
                append_popup(menu, sub_lang, "Hedef Dil (Target Language)");
            }

            // Source OCR Language submenu (Multi-language OCR!)
            let avail_ocr = crate::capture::available_ocr_languages();
            if !avail_ocr.is_empty() {
                if let Ok(sub_src) = CreatePopupMenu() {
                    for (i, tag) in avail_ocr.iter().take(24).enumerate() {
                        append_check(
                            sub_src,
                            CMD_SRC_OCR_BASE + i,
                            tag,
                            cfg.source_ocr_lang.eq_ignore_ascii_case(tag),
                        );
                    }
                    append_popup(
                        menu,
                        sub_src,
                        t(
                            lang,
                            "Kaynak OCR Dili (Oyun Dili)",
                            "Source OCR Language (Game Language)",
                        ),
                    );
                }
            }

            // Engine & Privacy submenu
            if let Ok(sub_eng) = CreatePopupMenu() {
                append_check(
                    sub_eng,
                    CMD_ENG_AUTO,
                    EngineMode::Auto.label(),
                    cfg.engine_mode == EngineMode::Auto,
                );
                append_check(
                    sub_eng,
                    CMD_ENG_ONLINE,
                    EngineMode::OnlineOnly.label(),
                    cfg.engine_mode == EngineMode::OnlineOnly,
                );
                append_check(
                    sub_eng,
                    CMD_ENG_OLLAMA,
                    EngineMode::OllamaFirst.label(),
                    cfg.engine_mode == EngineMode::OllamaFirst,
                );
                append_check(
                    sub_eng,
                    CMD_ENG_OLLAMA_ONLY,
                    EngineMode::OllamaOnly.label(),
                    cfg.engine_mode == EngineMode::OllamaOnly,
                );
                let _ = AppendMenuW(sub_eng, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_eng,
                    CMD_MASK_PLAYERS,
                    "Sohbet/Bildirimde Oyuncu Adlarını Maskele (Gizlilik)",
                    cfg.mask_player_names,
                );
                append_popup(menu, sub_eng, "Çeviri Motoru & Gizlilik");
            }

            // Visuals & OCR submenu
            if let Ok(sub_vis) = CreatePopupMenu() {
                append_check(
                    sub_vis,
                    CMD_CINEMATIC,
                    t(
                        lang,
                        "Sinematik Kutusuz Altyazı (Siyah Kenarlıklı)",
                        "Cinematic Borderless Subtitles (Outlined)",
                    ),
                    cfg.cinematic_subtitles,
                );
                append_check(
                    sub_vis,
                    CMD_DYNAMIC_HOLD,
                    t(
                        lang,
                        "Dinamik Okuma Süresi (Uzun Cümle Koruması)",
                        "Dynamic Read Time (Hold Longer Lines)",
                    ),
                    cfg.dynamic_read_time,
                );
                append_check(
                    sub_vis,
                    CMD_TWO_LINE_SUB,
                    t(
                        lang,
                        "2 Satırlı Altyazı Geçmişi (Önceki + Yeni)",
                        "2-Line Subtitle History (Prev + Current)",
                    ),
                    cfg.subtitle_two_line_history,
                );
                append_check(
                    sub_vis,
                    CMD_FONT_S,
                    "Yazı Boyutu: Küçük",
                    cfg.font_scale == FontScale::Kucuk,
                );
                append_check(
                    sub_vis,
                    CMD_FONT_M,
                    "Yazı Boyutu: Orta",
                    cfg.font_scale == FontScale::Orta,
                );
                append_check(
                    sub_vis,
                    CMD_FONT_L,
                    "Yazı Boyutu: Büyük",
                    cfg.font_scale == FontScale::Buyuk,
                );
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_vis,
                    CMD_CAP_AUTO,
                    CaptureMode::Auto.label(),
                    cfg.capture_mode == CaptureMode::Auto,
                );
                append_check(
                    sub_vis,
                    CMD_CAP_DXGI,
                    CaptureMode::Dxgi.label(),
                    cfg.capture_mode == CaptureMode::Dxgi,
                );
                append_check(
                    sub_vis,
                    CMD_CAP_GDI,
                    CaptureMode::Gdi.label(),
                    cfg.capture_mode == CaptureMode::Gdi,
                );
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_vis,
                    CMD_COVER,
                    "İngilizce Metnin Üstünü Ört",
                    cfg.cover_mode,
                );
                append_check(
                    sub_vis,
                    CMD_ALTTAB,
                    "Yalnızca GTA 5 Öndeyken Çevir (Alt+Tab)",
                    cfg.only_when_gta_focus,
                );
                append_check(
                    sub_vis,
                    CMD_AUTOEXIT,
                    "GTA 5 Kapanınca Otomatik Kapat",
                    cfg.auto_exit_with_gta,
                );
                append_check(
                    sub_vis,
                    CMD_HUDBOX,
                    "HUD Kutu Filtresi (3D Tabela Engeli)",
                    cfg.hud_box_filter,
                );
                append_check(
                    sub_vis,
                    CMD_UPSCALE,
                    "Küçük Metin 2x OCR Büyütme",
                    cfg.upscale_small_ocr,
                );
                append_check(
                    sub_vis,
                    CMD_HIGHC,
                    "Yüksek Kontrast OCR Filtresi",
                    cfg.high_contrast_ocr,
                );
                append_check(
                    sub_vis,
                    CMD_DUAL_PASS_OCR,
                    t(
                        lang,
                        "Çift-Geçiş Renk İzolasyonlu OCR (Parlak Sahne)",
                        "Dual-Pass Color-Isolated OCR (Bright Scenes)",
                    ),
                    cfg.dual_pass_ocr,
                );
                append_check(
                    sub_vis,
                    CMD_TRACK_WINDOW,
                    t(
                        lang,
                        "Pencereli Modda Oyun Penceresini Takip Et",
                        "Track Windowed Game Position Automatically",
                    ),
                    cfg.track_game_window,
                );
                append_check(
                    sub_vis,
                    CMD_CLIPBOARD_WATCH,
                    t(
                        lang,
                        "Pano İzleyici Modu (Ctrl+C Otomatik Çeviri)",
                        "Clipboard Watcher Mode (Auto-Translate Ctrl+C)",
                    ),
                    cfg.clipboard_translate,
                );
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                // Font family submenu
                if let Ok(sub_ff) = CreatePopupMenu() {
                    for (i, &ff) in FONT_FAMILIES.iter().enumerate() {
                        append_check(
                            sub_ff,
                            CMD_FONT_FACE_BASE + i,
                            ff,
                            cfg.font_family.eq_ignore_ascii_case(ff),
                        );
                    }
                    append_popup(
                        sub_vis,
                        sub_ff,
                        t(lang, "Altyazı Yazı Tipi (Font)", "Subtitle Font Family"),
                    );
                }
                // Subtitle color theme submenu
                if let Ok(sub_th) = CreatePopupMenu() {
                    append_check(
                        sub_th,
                        CMD_THEME_WHITE,
                        SubtitleTheme::ClassicWhite.label(lang),
                        cfg.subtitle_theme == SubtitleTheme::ClassicWhite,
                    );
                    append_check(
                        sub_th,
                        CMD_THEME_YELLOW,
                        SubtitleTheme::GtaYellow.label(lang),
                        cfg.subtitle_theme == SubtitleTheme::GtaYellow,
                    );
                    append_check(
                        sub_th,
                        CMD_THEME_HC,
                        SubtitleTheme::HighContrast.label(lang),
                        cfg.subtitle_theme == SubtitleTheme::HighContrast,
                    );
                    append_popup(
                        sub_vis,
                        sub_th,
                        t(lang, "Altyazı Renk Teması", "Subtitle Color Theme"),
                    );
                }
                // Hotkey modifier submenu
                if let Ok(sub_hk) = CreatePopupMenu() {
                    append_check(
                        sub_hk,
                        CMD_HK_CTRL_ALT,
                        "Ctrl + Alt + (M/T/R/Y/N/D/H/P/Q)",
                        cfg.hotkey_modifier == HotkeyModifier::CtrlAlt,
                    );
                    append_check(
                        sub_hk,
                        CMD_HK_CTRL_SHIFT,
                        "Ctrl + Shift + (M/T/R/Y/N/D/H/P/Q)",
                        cfg.hotkey_modifier == HotkeyModifier::CtrlShift,
                    );
                    append_check(
                        sub_hk,
                        CMD_HK_ALT_SHIFT,
                        "Alt + Shift + (M/T/R/Y/N/D/H/P/Q)",
                        cfg.hotkey_modifier == HotkeyModifier::AltShift,
                    );
                    let _ = AppendMenuW(sub_hk, MF_SEPARATOR, 0, PCWSTR::null());
                    for (idx, &(key, lbl_tr, lbl_en)) in HOTKEY_KEYS.iter().enumerate() {
                        let enabled = !cfg
                            .disabled_hotkeys
                            .iter()
                            .any(|d| d.eq_ignore_ascii_case(key));
                        append_check(
                            sub_hk,
                            CMD_HK_TOGGLE_BASE + idx,
                            t(lang, lbl_tr, lbl_en),
                            enabled,
                        );
                    }
                    append_popup(
                        sub_vis,
                        sub_hk,
                        t(lang, "Kısayol Tuş Grubu (Hotkeys)", "Hotkey Modifier Group"),
                    );
                }
                // UI Language submenu
                if let Ok(sub_uil) = CreatePopupMenu() {
                    append_check(sub_uil, CMD_UILANG_TR, "Türkçe", lang == UiLang::Tr);
                    append_check(sub_uil, CMD_UILANG_EN, "English", lang == UiLang::En);
                    append_popup(
                        sub_vis,
                        sub_uil,
                        t(
                            lang,
                            "Arayüz Dili (TR / EN)",
                            "Interface Language (TR / EN)",
                        ),
                    );
                }
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_vis,
                    CMD_STARTUP_TOGGLE,
                    t(
                        lang,
                        "Windows ile Otomatik Başlat",
                        "Start Automatically with Windows",
                    ),
                    is_run_at_startup(),
                );
                append_popup(
                    menu,
                    sub_vis,
                    t(lang, "Görünüm, Kısayollar & OCR", "Visuals, Hotkeys & OCR"),
                );
            }

            // Mod Switcher submenu
            if let Ok(sub_mod) = CreatePopupMenu() {
                append_item(
                    sub_mod,
                    CMD_MOD_STATUS,
                    "Oyun Klasörü Mod Durumunu Göster",
                    MF_STRING,
                );
                append_item(
                    sub_mod,
                    CMD_MOD_ONLINE,
                    "Temiz GTA Online Moduna Geç (Modları Yedekle)",
                    MF_STRING,
                );
                append_item(sub_mod, CMD_MOD_STORY, "Modlu Hikaye Moduna Geç", MF_STRING);
                let _ = AppendMenuW(sub_mod, MF_SEPARATOR, 0, PCWSTR::null());
                append_item(
                    sub_mod,
                    CMD_CREATE_SHORTCUTS,
                    t(
                        lang,
                        "Masaüstüne Online & Hikaye Kısayolları Oluştur",
                        "Create Desktop Shortcuts (Online & Story)",
                    ),
                    MF_STRING,
                );
                append_popup(menu, sub_mod, "GTA 5 Mod Geçişi (Online ↔ Hikaye)");
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            append_item(
                menu,
                CMD_SETUP_WIZARD,
                t(
                    lang,
                    "Kurulum Kontrolü / Sistem Sihirbazı",
                    "Setup Check / System Wizard",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_CHECK_UPDATE,
                t(
                    lang,
                    "Güncellemeleri Denetle (GitHub)",
                    "Check for Updates (GitHub)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_BUG_REPORT,
                t(
                    lang,
                    "Hata Raporu Oluştur (.zip + GitHub)",
                    "Create Bug Report (.zip + GitHub)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_OPEN_LOGS,
                t(lang, "Log Klasörünü Aç", "Open Logs Folder"),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_BACKUP_ZIP,
                t(lang, "Ayarları Yedekle (.zip)", "Backup Settings (.zip)"),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_RESTORE_ZIP,
                t(
                    lang,
                    "Ayarları Yedekten Geri Yükle (.zip)",
                    "Restore Settings from Backup (.zip)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_TEST,
                t(lang, "Test Göster (Tüm Bölgeler)", "Show Test Overlays"),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_PAUSE,
                &format!(
                    "{} ({hk}+P)",
                    t(lang, "Duraklat / Devam Et", "Pause / Resume")
                ),
                MF_STRING,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            append_item(
                menu,
                CMD_EXIT,
                &format!("{} ({hk}+Q)", t(lang, "Kapat", "Exit")),
                MF_STRING,
            );

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            chosen.0 as usize
        }
    }

    fn handle_command(&mut self, cmd: usize) {
        match cmd {
            CMD_PANEL => open_control_panel(self.state.clone()),
            CMD_SNIP => self.run_one_shot_snip(),
            CMD_QUICKCHAT => open_quick_chat(self.state.clone()),
            CMD_HEIST => open_heist_window(self.state.clone()),
            CMD_NOTES => open_notes_window(self.state.clone()),
            CMD_SESSION => open_session_window(self.state.clone()),
            CMD_HISTORY => open_history_window(self.state.clone()),
            CMD_GLOSSARY => open_glossary_editor(self.state.clone()),
            CMD_API_SETTINGS => open_api_settings(self.state.clone()),
            CMD_EDIT_ZONES => self.run_interactive_zone_editor(),
            CMD_PROF_STORY | CMD_PROF_ONLINE | CMD_PROF_PRIVACY => {
                let prof = match cmd {
                    CMD_PROF_ONLINE => AppProfile::OnlineFreemode,
                    CMD_PROF_PRIVACY => AppProfile::StreamerPrivacy,
                    _ => AppProfile::StoryMission,
                };
                {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.apply_profile(prof);
                    if !cfg.dub_enabled {
                        self.state.dub.stop_playback();
                        self.state.dub.stop_worker();
                    }
                    self.save_cfg(&cfg);
                    self.overlays.apply_visuals(&cfg);
                }
                self.overlays.hide_all();
                self.show_balloon("Profil Uygulandı", prof.label());
            }
            CMD_DIAG => self.show_diagnostics(),
            CMD_BUG_REPORT => self.create_bug_report(),
            CMD_OPEN_LOGS => {
                let logs_dir = self.state.base_dir.join("logs");
                let _ = std::fs::create_dir_all(&logs_dir);
                let _ = std::process::Command::new("explorer.exe")
                    .arg(&logs_dir)
                    .spawn();
            }
            CMD_SETUP_WIZARD => run_setup_wizard(&self.state),
            CMD_CHECK_UPDATE => self.check_updates_interactive(),
            CMD_STARTUP_TOGGLE => {
                let next = !is_run_at_startup();
                match set_run_at_startup(next) {
                    Ok(()) => self.show_balloon(
                        "Otomatik Başlatma",
                        if next {
                            "Windows açılışında otomatik başlatma AÇIK."
                        } else {
                            "Windows açılışında otomatik başlatma KAPALI."
                        },
                    ),
                    Err(e) => show_info_box("Başlangıç Ayarı Hatası", &e, true),
                }
            }
            CMD_WIREFRAME => {
                let cfg = lock_safe(&self.state.config).clone();
                self.overlays.show_wireframes(&cfg);
                self.wireframe_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
            }
            CMD_TEST => {
                let cfg = lock_safe(&self.state.config).clone();
                self.test_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
                for spec in ZONE_SPECS {
                    if cfg.zones.get(spec.key).map(|z| z.enabled).unwrap_or(false) {
                        self.overlays
                            .show_text_ex(spec.key, spec.sample_text, &cfg, None);
                    }
                }
            }
            CMD_PAUSE => self.toggle_pause(),
            CMD_EXIT => unsafe { PostQuitMessage(0) },

            CMD_DUB_TOGGLE => self.toggle_dub(),
            CMD_DUB_LOCAL | CMD_DUB_PIPER | CMD_DUB_NEURAL => {
                let mode = match cmd {
                    CMD_DUB_PIPER => DubMode::Piper,
                    CMD_DUB_NEURAL => DubMode::Neural,
                    _ => DubMode::Local,
                };
                if mode == DubMode::Local {
                    self.state.dub.stop_worker();
                }
                let mut cfg = lock_safe(&self.state.config);
                cfg.dub_mode = mode;
                self.save_cfg(&cfg);
            }
            CMD_DUB_DUCK => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.audio_ducking = !cfg.audio_ducking;
                if !cfg.audio_ducking {
                    self.state.dub.ducker.restore_gta();
                }
                self.save_cfg(&cfg);
            }
            CMD_DUB_SKIP_OBJ => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.dub_skip_objectives = !cfg.dub_skip_objectives;
                self.save_cfg(&cfg);
            }
            CMD_DUB_TEST => {
                let cfg = lock_safe(&self.state.config).clone();
                let sample = "Lester: Harika iş! Şimdi kaçış aracına bin ve polislerden kurtul.";
                self.test_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
                self.overlays
                    .show_text_ex("Subtitle", sample, &cfg, Some(0x0080DE4A));
                let st = self.state.clone();
                std::thread::spawn(move || {
                    st.dub.speak_blocking(
                        sample,
                        "Lester: Nice work!",
                        "Subtitle",
                        cfg.dub_mode,
                        &cfg.target_lang,
                        "male",
                        &cfg.piper_model,
                        cfg.dub_volume,
                        cfg.audio_ducking,
                        false,
                        cfg.allow_custom_dub_script,
                        true,
                    );
                });
            }

            c if (CMD_ZONE_BASE..CMD_ZONE_BASE + ZONE_KEYS.len()).contains(&c) => {
                let key = ZONE_KEYS[c - CMD_ZONE_BASE];
                let mut cfg = lock_safe(&self.state.config);
                if let Some(z) = cfg.zones.get_mut(key) {
                    z.enabled = !z.enabled;
                    if !z.enabled {
                        self.overlays.hide_zone(key);
                    }
                }
                self.save_cfg(&cfg);
            }

            c if (CMD_PICK_ZONE_BASE..CMD_PICK_ZONE_BASE + ZONE_KEYS.len()).contains(&c) => {
                let idx = c - CMD_PICK_ZONE_BASE;
                let spec = ZONE_SPECS[idx];
                self.pick_zone_region(spec.key, spec.title);
            }

            CMD_RESET_MONITOR => {
                let (ml, mt, mw, mh) = crate::capture::active_gta_monitor_rect();
                let mut cfg = lock_safe(&self.state.config);
                cfg.reset_zones_for_monitor(ml, mt, mw, mh);
                self.save_cfg(&cfg);
                self.show_balloon(
                    "Bölgeler Sıfırlandı",
                    &format!("Aktif monitöre göre ayarlandı: {mw}x{mh} (x={ml}, y={mt})"),
                );
            }

            c if (CMD_LANG_BASE..CMD_LANG_BASE + TARGET_LANGS.len()).contains(&c) => {
                let (code, name) = TARGET_LANGS[c - CMD_LANG_BASE];
                let mut cfg = lock_safe(&self.state.config);
                cfg.target_lang = code.to_string();
                self.save_cfg(&cfg);
                self.show_balloon("Hedef Dil Değiştirildi", &format!("Yeni hedef dil: {name}"));
            }

            CMD_ENG_AUTO | CMD_ENG_ONLINE | CMD_ENG_OLLAMA | CMD_ENG_OLLAMA_ONLY => {
                let mode = match cmd {
                    CMD_ENG_ONLINE => EngineMode::OnlineOnly,
                    CMD_ENG_OLLAMA => EngineMode::OllamaFirst,
                    CMD_ENG_OLLAMA_ONLY => EngineMode::OllamaOnly,
                    _ => EngineMode::Auto,
                };
                let mut cfg = lock_safe(&self.state.config);
                cfg.engine_mode = mode;
                self.save_cfg(&cfg);
                if mode == EngineMode::OllamaOnly {
                    self.show_balloon(
                        "Gizlilik Modu Aktif",
                        "Yalnızca yerel Ollama (127.0.0.1) kullanılacak; dış bulut isteği atılmayacak.",
                    );
                }
            }
            CMD_MASK_PLAYERS => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.mask_player_names = !cfg.mask_player_names;
                self.save_cfg(&cfg);
            }

            c if (CMD_FONT_FACE_BASE..CMD_FONT_FACE_BASE + FONT_FAMILIES.len()).contains(&c) => {
                let face = FONT_FAMILIES[c - CMD_FONT_FACE_BASE];
                let mut cfg = lock_safe(&self.state.config);
                cfg.font_family = face.to_string();
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
                self.show_balloon("Yazı Tipi Güncellendi", face);
            }
            CMD_THEME_WHITE | CMD_THEME_YELLOW | CMD_THEME_HC => {
                let th = match cmd {
                    CMD_THEME_YELLOW => SubtitleTheme::GtaYellow,
                    CMD_THEME_HC => SubtitleTheme::HighContrast,
                    _ => SubtitleTheme::ClassicWhite,
                };
                let mut cfg = lock_safe(&self.state.config);
                cfg.subtitle_theme = th;
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
                self.show_balloon("Altyazı Teması", th.label(cfg.ui_lang));
            }
            CMD_GAME_GTA5 | CMD_GAME_RDR2 | CMD_GAME_ANY => {
                let tg = match cmd {
                    CMD_GAME_RDR2 => TargetGame::Rdr2,
                    CMD_GAME_ANY => TargetGame::AnyWindow,
                    _ => TargetGame::Gta5,
                };
                let (lbl, ul) = {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.target_game = tg.clone();
                    self.save_cfg(&cfg);
                    (tg.label(cfg.ui_lang), cfg.ui_lang)
                };
                self.show_balloon(t(ul, "Hedef Oyun Değiştirildi", "Target Game Changed"), &lbl);
            }
            c if (CMD_HK_TOGGLE_BASE..CMD_HK_TOGGLE_BASE + HOTKEY_KEYS.len()).contains(&c) => {
                let (key, _, _) = HOTKEY_KEYS[c - CMD_HK_TOGGLE_BASE];
                let (hk_mod, disabled_snap) = {
                    let mut cfg = lock_safe(&self.state.config);
                    if let Some(pos) = cfg
                        .disabled_hotkeys
                        .iter()
                        .position(|d| d.eq_ignore_ascii_case(key))
                    {
                        cfg.disabled_hotkeys.remove(pos);
                    } else {
                        cfg.disabled_hotkeys.push(key.to_string());
                    }
                    self.save_cfg(&cfg);
                    (cfg.hotkey_modifier, cfg.disabled_hotkeys.clone())
                };
                self.register_hotkeys(hk_mod, &disabled_snap);
            }
            CMD_HK_CTRL_ALT | CMD_HK_CTRL_SHIFT | CMD_HK_ALT_SHIFT => {
                let hk = match cmd {
                    CMD_HK_CTRL_SHIFT => HotkeyModifier::CtrlShift,
                    CMD_HK_ALT_SHIFT => HotkeyModifier::AltShift,
                    _ => HotkeyModifier::CtrlAlt,
                };
                let disabled_snap = {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.hotkey_modifier = hk;
                    self.save_cfg(&cfg);
                    cfg.disabled_hotkeys.clone()
                };
                let ok_n = self.register_hotkeys(hk, &disabled_snap);
                let expected = 9usize.saturating_sub(disabled_snap.len());
                let msg = if ok_n == expected {
                    format!("{ok_n}/{expected} kısayol aktif: {}+(...)", hk.prefix())
                } else {
                    format!(
                        "{ok_n}/{expected} kısayol kaydedildi ({}). Bazı tuşlar başka uygulama tarafından kullanılıyor.",
                        hk.prefix()
                    )
                };
                self.show_balloon("Kısayollar Güncellendi", &msg);
            }
            CMD_UILANG_TR | CMD_UILANG_EN => {
                let ul = if cmd == CMD_UILANG_EN {
                    UiLang::En
                } else {
                    UiLang::Tr
                };
                {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.ui_lang = ul;
                    self.save_cfg(&cfg);
                }
                self.show_balloon(
                    t(ul, "Arayüz Dili", "Interface Language"),
                    t(
                        ul,
                        "Arayüz dili Türkçe olarak ayarlandı.",
                        "Interface language set to English.",
                    ),
                );
            }
            CMD_RESTORE_ZIP => {
                if let Some(zip_path) = pick_zip_file_dialog(self.hwnd) {
                    match restore_settings_zip(&self.state.base_dir, &zip_path) {
                        Ok(n) => {
                            let (ml, mt, mw, mh) = crate::capture::active_gta_monitor_rect();
                            let reloaded = AppConfig::load_or_default(
                                &self.state.base_dir.join("altyazi_ayar.json"),
                                ml,
                                mt,
                                mw,
                                mh,
                            );
                            let hk = reloaded.hotkey_modifier;
                            let dis = reloaded.disabled_hotkeys.clone();
                            {
                                let mut cfg = lock_safe(&self.state.config);
                                *cfg = reloaded.clone();
                            }
                            let _ = self.state.translator.reload_glossary();
                            self.register_hotkeys(hk, &dis);
                            self.overlays.apply_visuals(&reloaded);
                            self.show_balloon(
                                "Yedek Geri Yüklendi",
                                &format!("{n} ayar dosyası başarıyla geri yüklendi."),
                            );
                        }
                        Err(e) => show_info_box("Geri Yükleme Hatası", &e, true),
                    }
                }
            }
            CMD_FONT_S | CMD_FONT_M | CMD_FONT_L => {
                let fs = match cmd {
                    CMD_FONT_S => FontScale::Kucuk,
                    CMD_FONT_L => FontScale::Buyuk,
                    _ => FontScale::Orta,
                };
                let mut cfg = lock_safe(&self.state.config);
                cfg.font_scale = fs;
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
            }
            CMD_CINEMATIC => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.cinematic_subtitles = !cfg.cinematic_subtitles;
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
            }
            CMD_DYNAMIC_HOLD => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.dynamic_read_time = !cfg.dynamic_read_time;
                self.save_cfg(&cfg);
            }
            CMD_TWO_LINE_SUB => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.subtitle_two_line_history = !cfg.subtitle_two_line_history;
                self.save_cfg(&cfg);
            }
            CMD_CREATE_SHORTCUTS => match std::env::current_exe() {
                Ok(exe) => match create_desktop_shortcuts(&exe) {
                    Ok((on_p, st_p)) => show_info_box(
                        "Masaüstü Kısayolları Oluşturuldu ✓",
                        &format!(
                            "İki kısayol masaüstünüze eklendi:\n\n1) {}\n2) {}\n\nOnline kısayolu modları otomatik yedekleyip oyunu ve çeviriciyi birlikte açar.",
                            on_p.display(),
                            st_p.display()
                        ),
                        false,
                    ),
                    Err(e) => show_info_box("Kısayol Hatası", &e, true),
                },
                Err(e) => show_info_box("Kısayol Hatası", &e.to_string(), true),
            },
            CMD_CAP_AUTO | CMD_CAP_DXGI | CMD_CAP_GDI => {
                let cm = match cmd {
                    CMD_CAP_DXGI => CaptureMode::Dxgi,
                    CMD_CAP_GDI => CaptureMode::Gdi,
                    _ => CaptureMode::Auto,
                };
                let mut cfg = lock_safe(&self.state.config);
                cfg.capture_mode = cm;
                self.save_cfg(&cfg);
            }
            CMD_COVER => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.cover_mode = !cfg.cover_mode;
                self.save_cfg(&cfg);
            }
            CMD_ALTTAB => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.only_when_gta_focus = !cfg.only_when_gta_focus;
                self.save_cfg(&cfg);
            }
            CMD_AUTOEXIT => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.auto_exit_with_gta = !cfg.auto_exit_with_gta;
                self.save_cfg(&cfg);
            }
            CMD_HUDBOX => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.hud_box_filter = !cfg.hud_box_filter;
                self.save_cfg(&cfg);
            }
            CMD_UPSCALE => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.upscale_small_ocr = !cfg.upscale_small_ocr;
                self.save_cfg(&cfg);
            }
            c if (CMD_SRC_OCR_BASE..CMD_SRC_OCR_BASE + 24).contains(&c) => {
                let avail = crate::capture::available_ocr_languages();
                if let Some(tag) = avail.get(c - CMD_SRC_OCR_BASE) {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.source_ocr_lang = tag.clone();
                    self.save_cfg(&cfg);
                    self.show_balloon("Kaynak OCR Dili", &format!("Yeni OCR dili: {tag}"));
                }
            }
            CMD_DUAL_PASS_OCR => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.dual_pass_ocr = !cfg.dual_pass_ocr;
                self.save_cfg(&cfg);
            }
            CMD_TRACK_WINDOW => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.track_game_window = !cfg.track_game_window;
                self.save_cfg(&cfg);
            }
            CMD_STT_TOGGLE => {
                let (on, lang) = {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.stt_enabled = !cfg.stt_enabled;
                    self.save_cfg(&cfg);
                    (cfg.stt_enabled, cfg.ui_lang)
                };
                self.show_balloon(
                    t(lang, "Canlı Ses Köprüsü (STT)", "Live Audio Bridge (STT)"),
                    if on {
                        t(
                            lang,
                            "WASAPI Loopback + Whisper etkinleştirildi (0 VRAM, BattlEye dostu).",
                            "WASAPI Loopback + Whisper enabled (0 VRAM, BattlEye-safe).",
                        )
                    } else {
                        t(
                            lang,
                            "Canlı ses altyazı köprüsü kapatıldı.",
                            "Live audio subtitle bridge disabled.",
                        )
                    },
                );
            }
            CMD_CLIPBOARD_WATCH => {
                let enabled = {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.clipboard_translate = !cfg.clipboard_translate;
                    self.save_cfg(&cfg);
                    cfg.clipboard_translate
                };
                self.show_balloon(
                    "Pano İzleyici (Clipboard)",
                    if enabled {
                        "Açık: Ctrl+C ile kopyaladığınız metinler otomatik çevrilecek."
                    } else {
                        "Kapalı."
                    },
                );
            }
            CMD_HIGHC => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.high_contrast_ocr = !cfg.high_contrast_ocr;
                self.save_cfg(&cfg);
            }

            CMD_MOD_STATUS => self.handle_mod_action("status"),
            CMD_MOD_ONLINE => self.handle_mod_action("online"),
            CMD_MOD_STORY => self.handle_mod_action("story"),
            CMD_BACKUP_ZIP => {
                let fname = format!(
                    "GTA5_Ceviri_Yedek_{}.zip",
                    crate::tools::local_backup_stamp()
                );
                let dst = self.state.base_dir.join(&fname);
                match crate::config::backup_settings_zip(&self.state.base_dir, &dst) {
                    Ok(n) => self.show_balloon(
                        "Yedekleme Başarılı",
                        &format!("{n} dosya yedeklendi: {fname}"),
                    ),
                    Err(e) => show_info_box("Yedekleme Hatası", &e, true),
                }
            }
            _ => {}
        }
    }

    fn run_interactive_zone_editor(&mut self) {
        self.overlays.hide_all();
        let snap = lock_safe(&self.state.config).clone();
        if let Some(updated) = edit_all_zones_interactive(&snap) {
            let mut cfg = lock_safe(&self.state.config);
            cfg.zones = updated;
            self.save_cfg(&cfg);
            self.show_balloon(
                "Bölgeler Güncellendi",
                "Tüm çeviri bölgelerinin konum ve boyutları kaydedildi.",
            );
        }
    }

    fn pick_zone_region(&mut self, key: &str, title: &str) {
        self.overlays.hide_all();
        if let Some((x, y, w, h)) = select_screen_region(&format!("{title} alanını seç")) {
            let mut cfg = lock_safe(&self.state.config);
            if let Some(z) = cfg.zones.get_mut(key) {
                z.enabled = true;
                z.x = x;
                z.y = y;
                z.width = w;
                z.height = h;
            }
            self.save_cfg(&cfg);
            self.show_balloon(
                "Bölge Kaydedildi",
                &format!("{title}: {w}x{h} (x={x}, y={y})"),
            );
        }
    }

    fn run_one_shot_snip(&mut self) {
        self.overlays.hide_all();
        let Some((x, y, w, h)) = select_screen_region("Çevrilecek menü / ekran alanını seç")
        else {
            return;
        };
        let Some(img) = crate::capture::capture_rect(x, y, w, h) else {
            show_info_box("Ekran Yakalama Hatası", "Seçilen alan yakalanamadı.", true);
            return;
        };
        let Ok(mut ocr) = crate::capture::WinRtOcr::new() else {
            show_info_box("OCR Hatası", "Windows OCR başlatılamadı.", true);
            return;
        };
        let raw = ocr.recognize(&img, true, true, false).unwrap_or_default();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            show_info_box(
                "Metin Bulunamadı",
                "Seçilen alanda okunabilir bir İngilizce metin algılanamadı.",
                false,
            );
            return;
        }
        let cfg = lock_safe(&self.state.config).clone();
        let src_iso = cfg
            .source_ocr_lang
            .split('-')
            .next()
            .unwrap_or("en")
            .to_lowercase();
        let translated = self
            .state
            .translator
            .translate_en_to_target_ex(&TranslateRequest {
                text: trimmed,
                source_lang: &src_iso,
                target_lang: &cfg.target_lang,
                zone_key: "Snip",
                mode: cfg.engine_mode,
                mask_player_names: cfg.mask_player_names,
                deepl_api_key: &cfg.deepl_api_key,
                libretranslate_url: &cfg.libretranslate_url,
                llm_api_url: &cfg.llm_api_url,
                llm_api_key: &cfg.llm_api_key,
                llm_model: &cfg.llm_model,
                llm_system_prompt: &cfg.llm_system_prompt,
            })
            .unwrap_or_else(|| "Çeviri yapılamadı (internet/Ollama kontrol edin).".into());
        show_snip_result_popup(trimmed, &translated);
    }

    fn check_updates_interactive(&self) {
        if UPDATE_CHECK_BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        let state = self.state.clone();
        std::thread::spawn(move || {
            struct BusyGuard;
            impl Drop for BusyGuard {
                fn drop(&mut self) {
                    UPDATE_CHECK_BUSY.store(false, Ordering::SeqCst);
                }
            }
            let _guard = BusyGuard;

            if let Some(info) = check_github_latest() {
                if is_newer(CURRENT_VERSION, &info.latest_tag) {
                    let title = HSTRING::from("Yeni Sürüm Bulundu!");
                    let body = HSTRING::from(format!(
                        "Mevcut sürüm: v{CURRENT_VERSION}\nYeni sürüm: {}\n\nGitHub Releases sayfasını açmak ister misiniz?",
                        info.latest_tag
                    ));
                    let res = unsafe {
                        MessageBoxW(
                            HWND::default(),
                            PCWSTR(body.as_ptr()),
                            PCWSTR(title.as_ptr()),
                            MB_YESNO | MB_ICONINFORMATION,
                        )
                    };
                    if res.0 == 6
                    /* IDYES */
                    {
                        open_url(&info.html_url);
                    }
                } else {
                    show_info_box(
                        "Güncelsiniz ✓",
                        &format!("En son sürümü kullanıyorsunuz: v{CURRENT_VERSION}"),
                        false,
                    );
                }
            } else {
                let raw = state.tray_hwnd.load(Ordering::SeqCst);
                if raw != 0 {
                    lock_safe(&state.pending_ui_events).push(UiEvent::Balloon {
                        title: "Güncelleme Kontrolü".into(),
                        body: "GitHub'a ulaşılamadı. İnternet bağlantınızı kontrol edin.".into(),
                    });
                    unsafe {
                        let _ = PostMessageW(
                            HWND(raw as *mut _),
                            WM_SHOW_BALLOON,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
        });
    }

    fn toggle_pause(&mut self) {
        let mut p = lock_safe(&self.state.paused);
        *p = !*p;
        if *p {
            self.overlays.hide_all();
            self.state.dub.stop_playback();
            self.show_balloon("GTA Online TR", "Çeviri duraklatıldı.");
        } else {
            self.show_balloon("GTA Online TR", "Çeviri devam ediyor.");
        }
    }

    fn toggle_dub(&mut self) {
        let enabled = {
            let mut cfg = lock_safe(&self.state.config);
            cfg.dub_enabled = !cfg.dub_enabled;
            if !cfg.dub_enabled {
                self.state.dub.stop_playback();
                self.state.dub.stop_worker();
            }
            self.save_cfg(&cfg);
            cfg.dub_enabled
        };
        let cfg = lock_safe(&self.state.config).clone();
        self.test_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
        let msg = if enabled {
            "AI Türkçe Dublaj AÇIK (Altyazı ve Telefon)"
        } else {
            "AI Türkçe Dublaj KAPALI"
        };
        self.overlays.show_text_ex("Subtitle", msg, &cfg, None);
    }

    fn diagnostics_text(&self) -> String {
        let cfg = lock_safe(&self.state.config).clone();
        let ms = *lock_safe(&self.state.last_ocr_ms);
        let prov = lock_safe(&self.state.translator.last_provider).clone();
        let err = lock_safe(&self.state.translator.last_error).clone();
        let dub_eng = lock_safe(&self.state.dub.last_engine).clone();
        let stt_status = lock_safe(&self.state.last_stt_status).clone();
        let backend = lock_safe(&self.state.capture_backend).clone();
        let excl_fs = self
            .state
            .exclusive_fullscreen_active
            .load(Ordering::SeqCst);
        let restarts = self.state.scanner_restarts.load(Ordering::SeqCst);
        let m = self.state.translator.metrics_snapshot();
        let _ = self.state.translator.reload_glossary();
        let hk = cfg.hotkey_modifier.prefix();
        format!(
            "=== KISAYOLLAR ({}/9 Aktif — {hk}+...) ===\n\
            {hk}+M : Kontrol Paneli\n\
            {hk}+R : Alt Altyazı Bölgesini Fareyle Seç\n\
            {hk}+T : Anlık Menü / Ekran Çevirisi\n\
            {hk}+Y : Hızlı Sohbet (TR → EN)\n\
            {hk}+N : Soygun Hesaplayıcı & Sayaçlar\n\
            {hk}+D : AI Dublaj Aç / Kapat\n\
            {hk}+H : Çeviri Geçmişi & Dışa Aktar\n\
            {hk}+P : Duraklat / Devam Et\n\
            {hk}+Q : Kapat\n\n\
            === SİSTEM DURUMU (Rust v{CURRENT_VERSION}) ===\n\
            Hedef Oyun : {}\n\
            Monitör : {}x{} (x={}, y={}) | Capture Exclude: {}\n\
            Yakalama Motoru : {backend} (Mod: {})\n\
            Özel Tam Ekran : {} | Watchdog Restart: {restarts}\n\
            OCR Dili : {} (Son hız: {} ms) | Hedef Dil: {}\n\
            Yazı Tipi / Tema : {} / {} | Sinematik: {} | Opaklık: %{} | HUD: {}\n\
            Çeviri Motoru : {} (Son: {})\n\
            Performans : {} istek | Önbellek İsabeti: %{} ({} deyim + {} önbellek)\n\
            Ağ Gecikmesi : Son {} ms | Ortalama {} ms ({} ağ, {} hata)\n\
            Resmi/Özel API : LLM {} | DeepL {} | LibreTranslate {}\n\
            Gizlilik : Oyuncu Maskeleme={} | Pano İzleyici={} | Python Köprü={}\n\
            Önbellek / Sözlük : {} cümle / {} terim\n\
            AI Dublaj : {} (Son ses: {})\n\
            Canlı Ses (STT) : {}\n\
            Son Hata : {}",
            self.hotkeys_ok,
            cfg.target_game.label(cfg.ui_lang),
            cfg.screen_width,
            cfg.screen_height,
            cfg.monitor_left,
            cfg.monitor_top,
            self.overlays.can_exclude_capture,
            cfg.capture_mode.label(),
            if excl_fs {
                "UYARI (Kenarlıksız Pencere önerilir)"
            } else {
                "Hayır ✓"
            },
            self.state.ocr_lang,
            ms,
            target_lang_name(&cfg.target_lang),
            cfg.font_family,
            cfg.subtitle_theme.label(cfg.ui_lang),
            if cfg.cinematic_subtitles {
                "Açık"
            } else {
                "Kapalı"
            },
            (cfg.opacity * 100.0).round() as i32,
            if cfg.hud_box_filter {
                "Açık"
            } else {
                "Kapalı"
            },
            cfg.engine_mode.label(),
            prov,
            m.total_requests,
            m.cache_hit_pct,
            m.idiom_hits,
            m.cache_hits,
            m.last_translate_ms,
            m.avg_network_ms,
            m.network_calls,
            m.network_failures,
            if cfg.llm_api_url.trim().is_empty() || cfg.llm_model.trim().is_empty() {
                "Yok"
            } else {
                "Ayarlı ✓"
            },
            if cfg.deepl_api_key.trim().is_empty() {
                "Yok"
            } else {
                "Ayarlı ✓"
            },
            if cfg.libretranslate_url.trim().is_empty() {
                "Yok"
            } else {
                "Ayarlı ✓"
            },
            if cfg.mask_player_names {
                "Açık"
            } else {
                "Kapalı"
            },
            if cfg.clipboard_translate {
                "Açık"
            } else {
                "Kapalı"
            },
            if cfg.allow_custom_dub_script {
                "Özel Betik İzinli"
            } else {
                "SHA-256 Doğrulamalı ✓"
            },
            self.state.translator.cache_count(),
            self.state.translator.glossary_count(),
            if cfg.dub_enabled {
                cfg.dub_mode.label()
            } else {
                "Kapalı"
            },
            dub_eng,
            stt_status,
            err
        )
    }

    fn show_diagnostics(&self) {
        let body = self.diagnostics_text();
        show_info_box("GTA 5 Online TR — Tanılama & Kısayollar", &body, false);
    }

    fn create_bug_report(&self) {
        let lang = ui_lang(&self.state);
        let diag = self.diagnostics_text();
        let fname = format!("hata_raporu_{}.zip", crate::tools::local_backup_stamp());
        let dest = self.state.base_dir.join(&fname);
        match build_bug_report_zip(&self.state.base_dir, &diag, &dest) {
            Ok(count) => {
                let select_arg = format!("/select,\"{}\"", dest.display());
                let _ = std::process::Command::new("explorer.exe")
                    .arg(&select_arg)
                    .spawn();
                open_url(
                    "https://github.com/agesdnd/gta5-online-tr/issues/new?template=bug_report.yml",
                );
                let msg = if matches!(lang, UiLang::En) {
                    format!(
                        "Bug report archive created ({count} file(s), API keys scrubbed):\n{}\n\nAttach this ZIP file to the opened GitHub Issue form.",
                        dest.display()
                    )
                } else {
                    format!(
                        "Hata raporu arşivi oluşturuldu ({count} dosya, API anahtarları temizlendi):\n{}\n\nAçılan GitHub hata formuna bu ZIP dosyasını ekleyebilirsiniz.",
                        dest.display()
                    )
                };
                show_info_box(
                    t(lang, "Hata Raporu Hazır ✓", "Bug Report Ready ✓"),
                    &msg,
                    false,
                );
            }
            Err(e) => show_info_box(
                t(lang, "Hata Raporu Oluşturulamadı", "Bug Report Failed"),
                &e,
                true,
            ),
        }
    }

    fn handle_mod_action(&self, action: &str) {
        let cfg = lock_safe(&self.state.config).clone();
        let game_dir = PathBuf::from(&cfg.gta_game_dir);
        let backup_dir = self.state.base_dir.join("Yedek_Modlar");
        let running = crate::capture::is_gta_window_open();

        match action {
            "status" => {
                let msg = match inspect_status(&game_dir, &backup_dir) {
                    GameModeStatus::CleanOnline { backed_up_count } => format!(
                        "Durum: [TEMİZ ONLINE MODU]\n\nOyun klasörü temiz (BattlEye uyumlu — tüm hikaye modları yedekte).\nYedekte bekleyen mod öğesi: {backed_up_count}\nKlasör: {}",
                        game_dir.display()
                    ),
                    GameModeStatus::ModdedStory { active_mod_items } => format!(
                        "Durum: [MODLU HİKAYE MODU]\n\nUyarı: Online'a girmeden önce Temiz Online Moduna geçin!\nAktif modlar ({}): {}",
                        active_mod_items.len(),
                        active_mod_items.join(", ")
                    ),
                    GameModeStatus::GameDirMissing => {
                        format!("GTA 5 klasörü bulunamadı:\n{}", game_dir.display())
                    }
                };
                show_info_box("GTA 5 Mod Durumu", &msg, false);
            }
            "online" => match switch_to_online(&game_dir, &backup_dir, running) {
                Ok(n) => show_info_box(
                    "Temiz Online Modu Hazır",
                    &format!("{n} mod öğesi güvenle yedeklendi.\nGTA Online'a temiz oyun klasörüyle girebilirsiniz."),
                    false,
                ),
                Err(e) => show_info_box("Online Geçiş Hatası", &e, true),
            },
            "story" => match switch_to_story(&game_dir, &backup_dir, running) {
                Ok(n) => show_info_box(
                    "Modlu Hikaye Modu Hazır",
                    &format!("{n} mod öğesi oyun klasörüne geri yüklendi.\nYalnızca Hikaye Modunda oynayın!"),
                    false,
                ),
                Err(e) => show_info_box("Hikaye Geçiş Hatası", &e, true),
            },
            _ => {}
        }
    }
}

fn add_tray_icon(hwnd: HWND) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: load_app_icon(),
        ..Default::default()
    };
    write_utf16_slice(
        &mut nid.szTip,
        &format!("GTA 5 Online TR v{CURRENT_VERSION} — Canlı Çeviri & AI Dublaj"),
    );
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn write_utf16_slice(dst: &mut [u16], src: &str) {
    let mut i = 0;
    for u in src.encode_utf16() {
        if i + 1 >= dst.len() {
            break;
        }
        dst[i] = u;
        i += 1;
    }
    if i < dst.len() {
        dst[i] = 0;
    }
}

unsafe fn append_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    text: &str,
    flags: windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS,
) {
    let w = HSTRING::from(text);
    let _ = AppendMenuW(menu, flags, id, PCWSTR(w.as_ptr()));
}

unsafe fn append_check(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    text: &str,
    checked: bool,
) {
    let w = HSTRING::from(text);
    let fl = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
    let _ = AppendMenuW(menu, fl, id, PCWSTR(w.as_ptr()));
}

unsafe fn append_popup(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    sub: windows::Win32::UI::WindowsAndMessaging::HMENU,
    text: &str,
) {
    let w = HSTRING::from(text);
    let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
}

fn register_tray_class() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinst.into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrTrayHost"),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = *lock_safe(&TRAY_PTR);
    if ptr != 0 {
        let ctrl = &mut *(ptr as *mut TrayController);
        match msg {
            WM_TRAY => {
                let ev = (lparam.0 & 0xFFFF) as u32;
                if ev == WM_RBUTTONUP {
                    let chosen = ctrl.show_context_menu();
                    if chosen != 0 {
                        ctrl.handle_command(chosen);
                    }
                } else if ev == WM_LBUTTONDBLCLK {
                    ctrl.handle_command(CMD_PANEL);
                }
                return LRESULT(0);
            }
            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                ctrl.handle_command(cmd);
                return LRESULT(0);
            }
            WM_HOTKEY => {
                match wparam.0 as i32 {
                    HK_PAUSE => ctrl.handle_command(CMD_PAUSE),
                    HK_EXIT => ctrl.handle_command(CMD_EXIT),
                    HK_HISTORY => ctrl.handle_command(CMD_HISTORY),
                    HK_QUICKCHAT => ctrl.handle_command(CMD_QUICKCHAT),
                    HK_DUB => ctrl.handle_command(CMD_DUB_TOGGLE),
                    HK_PANEL => ctrl.handle_command(CMD_PANEL),
                    HK_HEIST => ctrl.handle_command(CMD_HEIST),
                    HK_REGION => ctrl.handle_command(CMD_PICK_ZONE_BASE),
                    HK_SNIP => ctrl.handle_command(CMD_SNIP),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_APPLY_TRANSLATION | WM_HIDE_ZONE | WM_HIDE_ALL | WM_SHOW_BALLOON => {
                ctrl.drain_ui_events();
                return LRESULT(0);
            }
            WM_APPLY_VISUALS => {
                let cfg = lock_safe(&ctrl.state.config).clone();
                ctrl.overlays.apply_visuals(&cfg);
                return LRESULT(0);
            }
            WM_REQUEST_EXIT => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
