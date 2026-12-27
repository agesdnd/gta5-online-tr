use super::*;

// === API & Engine Settings Window (LLM OpenAI/Groq/Gemini + DeepL + LibreTranslate + Ollama) ===
struct ApiSettingsCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_llm_url: HWND,
    edit_llm_key: HWND,
    edit_llm_model: HWND,
    edit_deepl: HWND,
    edit_libre: HWND,
    edit_ollama: HWND,
    edit_opacity: HWND,
    status_box: HWND,
}
static API_CTX: Mutex<usize> = Mutex::new(0);

pub fn open_api_settings(state: Arc<SharedState>) {
    if let Ok(g) = API_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const ApiSettingsCtx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(api_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrApiSettings"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let cfg = lock_safe(&state.config).clone();
    let lang = cfg.ui_lang;
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wtitle = HSTRING::from(t(
            lang,
            "API & Çeviri Motoru Ayarları (LLM / DeepL / LibreTranslate / Ollama)",
            "API & Translation Engine Settings (LLM / DeepL / LibreTranslate / Ollama)",
        ));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrApiSettings"),
            PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            310,
            110,
            580,
            575,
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
            t(
                lang,
                "Evrensel LLM URL (Groq / Gemini / OpenRouter / DeepSeek / LM Studio):",
                "Universal LLM URL (Groq / Gemini / OpenRouter / DeepSeek / LM Studio):",
            ),
            16,
            12,
            535,
            20,
        );
        let edit_llm_url = create_edit_box(hwnd, hinst, &cfg.llm_api_url, 16, 34, 534, 26);

        let llm_k_lbl = if cfg.llm_api_key.trim().is_empty() {
            t(
                lang,
                "LLM API Anahtarı (LM Studio için boş bırakılabilir):",
                "LLM API Key (leave empty for local LM Studio):",
            )
        } else {
            t(
                lang,
                "LLM API Anahtarı (Ayarlı ✓ — değiştirmek için yeni anahtar girin):",
                "LLM API Key (Configured ✓ — enter a new key to replace):",
            )
        };
        create_label(hwnd, hinst, llm_k_lbl, 16, 68, 430, 20);
        let edit_llm_key = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_AUTOHSCROLL | ES_PASSWORD) as u32,
                ),
            16,
            90,
            425,
            26,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_llm_key);
        create_button(
            hwnd,
            hinst,
            6006,
            t(lang, "LLM Sil", "Clear LLM"),
            450,
            89,
            100,
            28,
        );

        create_label(
            hwnd,
            hinst,
            t(
                lang,
                "LLM Model Adı (örn. llama-3.3-70b-versatile / gemini-2.5-flash):",
                "LLM Model Name (e.g. llama-3.3-70b-versatile / gemini-2.5-flash):",
            ),
            16,
            124,
            535,
            20,
        );
        let edit_llm_model = create_edit_box(hwnd, hinst, &cfg.llm_model, 16, 146, 534, 26);

        let deepl_lbl = if cfg.deepl_api_key.trim().is_empty() {
            t(
                lang,
                "DeepL API Anahtarı (boş = kapalı, :fx ücretsiz destekli):",
                "DeepL API Key (empty = off, supports :fx Free keys):",
            )
        } else {
            t(
                lang,
                "DeepL API Anahtarı (Ayarlı ✓ — değiştirmek için yeni anahtar girin):",
                "DeepL API Key (Configured ✓ — enter a new key to replace):",
            )
        };
        create_label(hwnd, hinst, deepl_lbl, 16, 182, 430, 20);
        let edit_deepl = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_AUTOHSCROLL | ES_PASSWORD) as u32,
                ),
            16,
            204,
            425,
            26,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_deepl);
        create_button(
            hwnd,
            hinst,
            6002,
            t(lang, "DeepL Sil", "Clear DeepL"),
            450,
            203,
            100,
            28,
        );

        create_label(
            hwnd,
            hinst,
            t(
                lang,
                "LibreTranslate Sunucu URL (örn. http://127.0.0.1:5000):",
                "LibreTranslate Server URL (e.g. http://127.0.0.1:5000):",
            ),
            16,
            238,
            535,
            20,
        );
        let edit_libre = create_edit_box(hwnd, hinst, &cfg.libretranslate_url, 16, 260, 534, 26);

        create_label(
            hwnd,
            hinst,
            t(
                lang,
                "Ollama Yerel Model Adı (Gizlilik Modu / Yedek CPU):",
                "Ollama Local Model Name (Privacy Mode / CPU Fallback):",
            ),
            16,
            294,
            420,
            20,
        );
        let edit_ollama = create_edit_box(hwnd, hinst, &cfg.ollama_model, 16, 316, 425, 26);
        create_button(
            hwnd,
            hinst,
            6003,
            t(lang, "Ollama Tara", "Scan Ollama"),
            450,
            315,
            100,
            28,
        );

        create_label(
            hwnd,
            hinst,
            t(
                lang,
                "Altyazı Kutu Opaklığı (50 - 100 %):",
                "Subtitle Box Opacity (50 - 100 %):",
            ),
            16,
            352,
            260,
            20,
        );
        let edit_opacity = create_edit_box(
            hwnd,
            hinst,
            &format!("{}", (cfg.opacity * 100.0).round() as i32),
            280,
            350,
            80,
            26,
        );

        let wnote = HSTRING::from(t(
            lang,
            "Not: API anahtarlarınız asla loglara veya ZIP yedeklerine yazılmaz.",
            "Note: API keys are never written to logs or exported ZIP backups.",
        ));
        let status_box = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            PCWSTR(wnote.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            390,
            534,
            80,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(status_box);

        create_button(
            hwnd,
            hinst,
            6001,
            t(lang, "Ayarları Kaydet", "Save Settings"),
            16,
            484,
            165,
            32,
        );
        create_button(
            hwnd,
            hinst,
            6004,
            t(lang, "Motoru Test Et", "Test Engine"),
            196,
            484,
            165,
            32,
        );
        create_button(
            hwnd,
            hinst,
            6005,
            t(lang, "Kapat", "Close"),
            440,
            484,
            110,
            32,
        );

        let ctx = Box::new(ApiSettingsCtx {
            hwnd,
            state,
            edit_llm_url,
            edit_llm_key,
            edit_llm_model,
            edit_deepl,
            edit_libre,
            edit_ollama,
            edit_opacity,
            status_box,
        });
        if let Ok(mut g) = API_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn api_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = API_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const ApiSettingsCtx);
                match id {
                    6001 => {
                        let new_llm_url = read_edit_text(ctx.edit_llm_url).trim().to_string();
                        let new_llm_key = read_edit_text(ctx.edit_llm_key).trim().to_string();
                        let new_llm_model = read_edit_text(ctx.edit_llm_model).trim().to_string();
                        let new_deepl = read_edit_text(ctx.edit_deepl).trim().to_string();
                        let new_libre = read_edit_text(ctx.edit_libre).trim().to_string();
                        let new_oll = read_edit_text(ctx.edit_ollama).trim().to_string();
                        let op_raw = read_edit_text(ctx.edit_opacity).trim().to_string();
                        let parsed_op = op_raw
                            .parse::<f64>()
                            .ok()
                            .map(|v| (v.clamp(50.0, 100.0)) / 100.0);

                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            cfg.llm_api_url = new_llm_url;
                            if !new_llm_key.is_empty() {
                                cfg.llm_api_key = new_llm_key;
                            }
                            cfg.llm_model = new_llm_model;
                            if !new_deepl.is_empty() {
                                cfg.deepl_api_key = new_deepl;
                            }
                            cfg.libretranslate_url = new_libre;
                            if !new_oll.is_empty() {
                                cfg.ollama_model = new_oll.clone();
                                *lock_safe(&ctx.state.translator.ollama_model) = new_oll;
                            }
                            if let Some(op) = parsed_op {
                                cfg.opacity = op;
                            }
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        let _ = SetWindowTextW(ctx.edit_llm_key, w!(""));
                        let _ = SetWindowTextW(ctx.edit_deepl, w!(""));
                        let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                        if th != 0 {
                            let _ = PostMessageW(
                                HWND(th as *mut _),
                                WM_APPLY_VISUALS,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                        let wmsg = HSTRING::from("✓ Ayarlar kaydedildi ve uygulandı.");
                        let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                    }
                    6006 => {
                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            cfg.llm_api_key.clear();
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        let _ = SetWindowTextW(ctx.edit_llm_key, w!(""));
                        let wmsg = HSTRING::from("LLM API anahtarı temizlendi.");
                        let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                    }
                    6002 => {
                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            cfg.deepl_api_key.clear();
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        let _ = SetWindowTextW(ctx.edit_deepl, w!(""));
                        let wmsg = HSTRING::from("DeepL API anahtarı temizlendi.");
                        let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                    }
                    6003 => {
                        if let Some(model) = ctx.state.translator.probe_ollama() {
                            let wm = HSTRING::from(model.as_str());
                            let _ = SetWindowTextW(ctx.edit_ollama, PCWSTR(wm.as_ptr()));
                            let wmsg =
                                HSTRING::from(format!("Ollama bulundu ✓ Aktif model: {model}"));
                            let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                        } else {
                            let wmsg = HSTRING::from(
                                "Ollama (127.0.0.1:11434) yanıt vermedi. Ollama'nın açık olduğundan emin olun.",
                            );
                            let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                        }
                    }
                    6004 => {
                        if API_TEST_BUSY.swap(true, Ordering::SeqCst) {
                            return LRESULT(0);
                        }
                        let wbusy = HSTRING::from("Çeviri motoru test ediliyor...");
                        let _ = SetWindowTextW(ctx.status_box, PCWSTR(wbusy.as_ptr()));
                        let st = ctx.state.clone();
                        let status_raw = ctx.status_box.0 as isize;
                        std::thread::spawn(move || {
                            struct TestGuard;
                            impl Drop for TestGuard {
                                fn drop(&mut self) {
                                    API_TEST_BUSY.store(false, Ordering::SeqCst);
                                }
                            }
                            let _g = TestGuard;
                            let cfg = lock_safe(&st.config).clone();
                            let t0 = std::time::Instant::now();
                            let res = st.translator.translate_en_to_target_ex(&TranslateRequest {
                                text: "The vault door is open, grab the loot!",
                                source_lang: "en",
                                target_lang: &cfg.target_lang,
                                zone_key: "Subtitle",
                                mode: cfg.engine_mode,
                                mask_player_names: cfg.mask_player_names,
                                deepl_api_key: &cfg.deepl_api_key,
                                libretranslate_url: &cfg.libretranslate_url,
                                llm_api_url: &cfg.llm_api_url,
                                llm_api_key: &cfg.llm_api_key,
                                llm_model: &cfg.llm_model,
                                llm_system_prompt: &cfg.llm_system_prompt,
                            });
                            let ms = t0.elapsed().as_millis();
                            let prov = lock_safe(&st.translator.last_provider).clone();
                            let err = lock_safe(&st.translator.last_error).clone();
                            let text = match res {
                                Some(tr) => format!("✓ Başarılı ({ms} ms | {prov}):\r\n{tr}"),
                                None => format!("✗ Çeviri başarısız ({ms} ms).\r\nSon hata: {err}"),
                            };
                            let target = HWND(status_raw as *mut _);
                            unsafe {
                                if IsWindow(target).as_bool() {
                                    let wmsg = HSTRING::from(text);
                                    let _ = SetWindowTextW(target, PCWSTR(wmsg.as_ptr()));
                                }
                            }
                        });
                    }
                    6005 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = API_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut ApiSettingsCtx);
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

// === Custom Glossary Editor Window (sozluk.json) ===
struct GlossaryCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    list_box: HWND,
    edit_en: HWND,
    edit_tr: HWND,
}
static GLOSS_CTX: Mutex<usize> = Mutex::new(0);

fn refresh_glossary_view(ctx: &GlossaryCtx) {
    let entries = ctx.state.translator.list_glossary_entries();
    let mut text = format!("Toplam {} özel terim (sozluk.json):\r\n\r\n", entries.len());
    for (en, tr) in entries {
        text.push_str(&format!("{en}  →  {tr}\r\n"));
    }
    let wt = HSTRING::from(text);
    unsafe {
        let _ = SetWindowTextW(ctx.list_box, PCWSTR(wt.as_ptr()));
    }
}

pub fn open_glossary_editor(state: Arc<SharedState>) {
    if let Ok(g) = GLOSS_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const GlossaryCtx);
                refresh_glossary_view(ctx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(glossary_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrGlossary"),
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
            "GTA 5 Online TR — Özel Sözlük Düzenleyici (sozluk.json)",
            "GTA 5 Online TR — Custom Glossary Editor (sozluk.json)",
        ));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrGlossary"),
            PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            340,
            170,
            560,
            468,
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

        let list_box = CreateWindowExW(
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
            16,
            514,
            235,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(list_box);

        create_label(
            hwnd,
            hinst,
            t(lang, "İngilizce Terim:", "Source Term:"),
            16,
            262,
            240,
            20,
        );
        create_label(
            hwnd,
            hinst,
            t(lang, "Türkçe Karşılık:", "Translation:"),
            274,
            262,
            240,
            20,
        );

        let edit_en = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            16,
            284,
            246,
            26,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_en);

        let edit_tr = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            274,
            284,
            256,
            26,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_tr);

        create_button(
            hwnd,
            hinst,
            7001,
            t(lang, "Ekle / Güncelle", "Add / Update"),
            16,
            326,
            150,
            32,
        );
        create_button(
            hwnd,
            hinst,
            7002,
            t(lang, "Terimi Sil", "Delete Term"),
            178,
            326,
            120,
            32,
        );
        create_button(
            hwnd,
            hinst,
            7003,
            t(lang, "Diskten Yenile", "Reload Disk"),
            310,
            326,
            120,
            32,
        );
        create_button(
            hwnd,
            hinst,
            7004,
            t(lang, "Kapat", "Close"),
            442,
            326,
            88,
            32,
        );
        create_button(
            hwnd,
            hinst,
            7005,
            t(
                lang,
                "Topluluk Sözlüğü İçe Aktar (.json)",
                "Import Community Dict (.json)",
            ),
            16,
            370,
            250,
            30,
        );
        create_button(
            hwnd,
            hinst,
            7006,
            t(
                lang,
                "Sözlüğü Dışa Aktar (.json)",
                "Export Dictionary (.json)",
            ),
            280,
            370,
            250,
            30,
        );

        let ctx = Box::new(GlossaryCtx {
            hwnd,
            state,
            list_box,
            edit_en,
            edit_tr,
        });
        refresh_glossary_view(&ctx);
        if let Ok(mut g) = GLOSS_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn glossary_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = GLOSS_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const GlossaryCtx);
                match id {
                    7001 => {
                        let en = read_edit_text(ctx.edit_en);
                        let tr = read_edit_text(ctx.edit_tr);
                        match ctx.state.translator.add_glossary_entry(&en, &tr) {
                            Ok(_) => {
                                let _ = SetWindowTextW(ctx.edit_en, w!(""));
                                let _ = SetWindowTextW(ctx.edit_tr, w!(""));
                                refresh_glossary_view(ctx);
                            }
                            Err(e) => show_info_box("Sözlük Hatası", &e, true),
                        }
                    }
                    7002 => {
                        let en = read_edit_text(ctx.edit_en);
                        match ctx.state.translator.remove_glossary_entry(&en) {
                            Ok(true) => {
                                let _ = SetWindowTextW(ctx.edit_en, w!(""));
                                refresh_glossary_view(ctx);
                            }
                            Ok(false) => show_info_box(
                                "Bulunamadı",
                                "Silmek için İngilizce terim kutusuna mevcut bir terim yazın.",
                                false,
                            ),
                            Err(e) => show_info_box("Sözlük Hatası", &e, true),
                        }
                    }
                    7003 => {
                        let _ = ctx.state.translator.reload_glossary();
                        refresh_glossary_view(ctx);
                    }
                    7004 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    7005 => {
                        if let Some(p) = pick_json_file_dialog(hwnd, false) {
                            match ctx.state.translator.import_merge_glossary_from(&p) {
                                Ok((added, total)) => {
                                    refresh_glossary_view(ctx);
                                    show_info_box(
                                        "Sözlük Birleştirildi ✓",
                                        &format!("{added} yeni terim eklendi (Toplam: {total})."),
                                        false,
                                    );
                                }
                                Err(e) => show_info_box("İçe Aktarma Hatası", &e, true),
                            }
                        }
                    }
                    7006 => {
                        if let Some(p) = pick_json_file_dialog(hwnd, true) {
                            match ctx.state.translator.export_glossary_to(&p) {
                                Ok(n) => show_info_box(
                                    "Dışa Aktarıldı ✓",
                                    &format!("{n} terim kaydedildi:\n{}", p.display()),
                                    false,
                                ),
                                Err(e) => show_info_box("Dışa Aktarma Hatası", &e, true),
                            }
                        }
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = GLOSS_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut GlossaryCtx);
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

// === Scrollable Translation History, Cache Override & Export Window ===
struct HistoryCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    out_box: HWND,
    edit_src: HWND,
    edit_fix: HWND,
}
static HIST_CTX: Mutex<usize> = Mutex::new(0);

fn refresh_history_view(ctx: &HistoryCtx) {
    let txt = lock_safe(&ctx.state.history).format_text();
    let wt = HSTRING::from(txt);
    unsafe {
        let _ = SetWindowTextW(ctx.out_box, PCWSTR(wt.as_ptr()));
    }
}

pub fn open_history_window(state: Arc<SharedState>) {
    if let Ok(g) = HIST_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const HistoryCtx);
                refresh_history_view(ctx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(history_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrHistory"),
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
            "GTA Online Çeviri Geçmişi, Önbellek Düzeltme & Dışa Aktar",
            "GTA Online Translation History, Cache Override & Export",
        ));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrHistory"),
            PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            300,
            130,
            620,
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
            16,
            572,
            260,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(out_box);

        create_label(
            hwnd,
            hinst,
            t(
                lang,
                "Yanlış Çeviriyi Düzelt & Önbelleğe Kilitle — Kaynak Metin:",
                "Fix Translation & Pin to Cache — Source Text:",
            ),
            16,
            286,
            420,
            20,
        );
        let edit_src = create_edit_box(hwnd, hinst, "", 16, 308, 572, 26);
        create_label(
            hwnd,
            hinst,
            t(
                lang,
                "Doğru Çeviri (kalıcı önbelleğe yazılır):",
                "Corrected Translation (pinned to disk cache):",
            ),
            16,
            342,
            340,
            20,
        );
        let edit_fix = create_edit_box(hwnd, hinst, "", 16, 364, 572, 26);

        create_button(
            hwnd,
            hinst,
            8007,
            t(lang, "Son Çeviriyi Doldur", "Fill Latest Line"),
            16,
            402,
            165,
            30,
        );
        create_button(
            hwnd,
            hinst,
            8006,
            t(lang, "Önbelleğe Kilitle ✓", "Pin to Cache ✓"),
            192,
            402,
            175,
            30,
        );

        create_button(
            hwnd,
            hinst,
            8001,
            t(lang, "Panoya Kopyala", "Copy All"),
            16,
            452,
            130,
            32,
        );
        create_button(
            hwnd,
            hinst,
            8002,
            t(lang, "Kaydet (.txt)", "Export (.txt)"),
            156,
            452,
            120,
            32,
        );
        create_button(
            hwnd,
            hinst,
            8003,
            t(lang, "Temizle", "Clear"),
            286,
            452,
            90,
            32,
        );
        create_button(
            hwnd,
            hinst,
            8004,
            t(lang, "Yenile", "Refresh"),
            386,
            452,
            92,
            32,
        );
        create_button(
            hwnd,
            hinst,
            8005,
            t(lang, "Kapat", "Close"),
            488,
            452,
            100,
            32,
        );

        let ctx = Box::new(HistoryCtx {
            hwnd,
            state,
            out_box,
            edit_src,
            edit_fix,
        });
        refresh_history_view(&ctx);
        if let Ok(mut g) = HIST_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn history_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = HIST_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const HistoryCtx);
                match id {
                    8001 => {
                        let txt = lock_safe(&ctx.state.history).format_text();
                        if set_clipboard_text(&txt) {
                            show_info_box("Kopyalandı", "Çeviri geçmişi panoya kopyalandı.", false);
                        }
                    }
                    8002 => {
                        let txt = lock_safe(&ctx.state.history).format_text();
                        let fname =
                            format!("ceviri_gecmisi_{}.txt", crate::tools::local_backup_stamp());
                        let path = ctx.state.base_dir.join(&fname);
                        match atomic_write_text(&path, &txt) {
                            Ok(()) => show_info_box(
                                "Kaydedildi",
                                &format!("Çeviri geçmişi kaydedildi:\n{}", path.display()),
                                false,
                            ),
                            Err(e) => show_info_box("Kayıt Hatası", &e, true),
                        }
                    }
                    8003 => {
                        lock_safe(&ctx.state.history).clear();
                        refresh_history_view(ctx);
                    }
                    8004 => refresh_history_view(ctx),
                    8005 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    8007 => {
                        if let Some(last) = lock_safe(&ctx.state.history).latest() {
                            let ws = HSTRING::from(last.source);
                            let wt = HSTRING::from(last.target);
                            let _ = SetWindowTextW(ctx.edit_src, PCWSTR(ws.as_ptr()));
                            let _ = SetWindowTextW(ctx.edit_fix, PCWSTR(wt.as_ptr()));
                        } else {
                            show_info_box("Bilgi", "Henüz geçmişte çeviri yok.", false);
                        }
                    }
                    8006 => {
                        let src = read_edit_text(ctx.edit_src);
                        let fix = read_edit_text(ctx.edit_fix);
                        let tl = lock_safe(&ctx.state.config).target_lang.clone();
                        match ctx.state.translator.pin_cache_override(&src, &tl, &fix) {
                            Ok(()) => show_info_box(
                                "Önbelleğe Kilitlendi ✓",
                                "Düzeltilmiş çeviri kalıcı önbelleğe kaydedildi. Aynı cümle bir daha geldiğinde 0 ms ile bu çeviri gösterilecek.",
                                false,
                            ),
                            Err(e) => show_info_box("Düzeltme Hatası", &e, true),
                        }
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = HIST_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut HistoryCtx);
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

// === In-App Game Notes Pad (gta_notlar.txt) ===
struct NotesCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_notes: HWND,
}
static NOTES_CTX: Mutex<usize> = Mutex::new(0);

unsafe fn read_edit_text_large(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 32768];
    let len = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

pub fn open_notes_window(state: Arc<SharedState>) {
    if let Ok(g) = NOTES_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const NotesCtx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(notes_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrNotes"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let notes_path = state.base_dir.join("gta_notlar.txt");
    let initial = std::fs::read_to_string(&notes_path)
        .unwrap_or_else(|_| {
            "=== GTA ONLINE NOTLARIM ===\r\n\
             - Cayo Perico: Drenaj tüneli → Ana hedef → İkincil ganimet\r\n\
             - Gece Kulübü kasası her 48 dk'da bir birikir.\r\n\
             - Buraya kendi görev notlarınızı yazıp 'Kaydet'e tıklayın."
                .into()
        })
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");

    let lang = ui_lang(&state);
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wtitle = HSTRING::from(t(
            lang,
            "GTA 5 Online TR — Oyun İçi Not Defteri (gta_notlar.txt)",
            "GTA 5 Online TR — In-Game Notes Pad (gta_notlar.txt)",
        ));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrNotes"),
            PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            320,
            180,
            580,
            430,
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

        let winit = HSTRING::from(initial);
        let edit_notes = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            PCWSTR(winit.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_MULTILINE as u32),
            16,
            16,
            532,
            310,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_notes);

        create_button(
            hwnd,
            hinst,
            9001,
            t(lang, "Notları Kaydet", "Save Notes"),
            16,
            340,
            150,
            32,
        );
        create_button(
            hwnd,
            hinst,
            9002,
            t(lang, "Panoya Kopyala", "Copy to Clipboard"),
            178,
            340,
            150,
            32,
        );
        create_button(
            hwnd,
            hinst,
            9003,
            t(lang, "Kapat", "Close"),
            448,
            340,
            100,
            32,
        );

        let ctx = Box::new(NotesCtx {
            hwnd,
            state,
            edit_notes,
        });
        if let Ok(mut g) = NOTES_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn notes_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = NOTES_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const NotesCtx);
                match id {
                    9001 => {
                        let txt = read_edit_text_large(ctx.edit_notes).replace("\r\n", "\n");
                        let path = ctx.state.base_dir.join("gta_notlar.txt");
                        match atomic_write_text(&path, &txt) {
                            Ok(()) => {
                                show_info_box("Kaydedildi", "Oyun notları kaydedildi ✓", false)
                            }
                            Err(e) => show_info_box("Kayıt Hatası", &e, true),
                        }
                    }
                    9002 => {
                        let txt = read_edit_text_large(ctx.edit_notes);
                        if set_clipboard_text(&txt) {
                            show_info_box("Kopyalandı", "Notlar panoya kopyalandı.", false);
                        }
                    }
                    9003 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = NOTES_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut NotesCtx);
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

// === Session Earnings Tracker Window (oturum_kazanc.json) ===
struct SessionCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    out_box: HWND,
    edit_label: HWND,
    edit_amt: HWND,
}
static SESS_CTX: Mutex<usize> = Mutex::new(0);

fn refresh_session_view(ctx: &SessionCtx) {
    let txt = lock_safe(&ctx.state.session).format_text();
    let wt = HSTRING::from(txt);
    unsafe {
        let _ = SetWindowTextW(ctx.out_box, PCWSTR(wt.as_ptr()));
    }
}

pub fn open_session_window(state: Arc<SharedState>) {
    if let Ok(g) = SESS_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const SessionCtx);
                refresh_session_view(ctx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(session_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrSession"),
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
            "GTA Online — Oturum Kazanç Takipçisi ($)",
            "GTA Online — Session Earnings Tracker ($)",
        ));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrSession"),
            PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            330,
            180,
            560,
            455,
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
            16,
            514,
            215,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(out_box);

        create_label(
            hwnd,
            hinst,
            t(lang, "Görev / Satış Adı:", "Mission / Sale Label:"),
            16,
            242,
            240,
            20,
        );
        create_label(
            hwnd,
            hinst,
            t(lang, "Kazanç ($):", "Payout ($):"),
            274,
            242,
            130,
            20,
        );
        let edit_label = create_edit_box(hwnd, hinst, "Cayo Perico", 16, 264, 246, 26);
        let edit_amt = create_edit_box(hwnd, hinst, "1400000", 274, 264, 140, 26);
        create_button(
            hwnd,
            hinst,
            9501,
            t(lang, "+ Ekle", "+ Add"),
            424,
            263,
            106,
            28,
        );

        create_button(hwnd, hinst, 9510, "+Cayo $1.4M", 16, 304, 122, 30);
        create_button(hwnd, hinst, 9511, "+Casino $1.6M", 146, 304, 124, 30);
        create_button(
            hwnd,
            hinst,
            9512,
            t(lang, "+Asit $351K", "+Acid $351K"),
            278,
            304,
            122,
            30,
        );
        create_button(
            hwnd,
            hinst,
            9513,
            t(lang, "+Kulüp $250K", "+Club $250K"),
            408,
            304,
            122,
            30,
        );

        create_button(
            hwnd,
            hinst,
            9502,
            t(lang, "Oturumu Sıfırla", "Reset Session"),
            16,
            356,
            150,
            32,
        );
        create_button(
            hwnd,
            hinst,
            9503,
            t(lang, "Kapat", "Close"),
            430,
            356,
            100,
            32,
        );

        let ctx = Box::new(SessionCtx {
            hwnd,
            state,
            out_box,
            edit_label,
            edit_amt,
        });
        refresh_session_view(&ctx);
        if let Ok(mut g) = SESS_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn session_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = SESS_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const SessionCtx);
                let spath = ctx.state.base_dir.join("oturum_kazanc.json");
                match id {
                    9501 => {
                        let lbl = read_edit_text(ctx.edit_label);
                        let amt = read_edit_text(ctx.edit_amt)
                            .replace(['.', ',', '$', ' '], "")
                            .parse::<i64>()
                            .unwrap_or(0);
                        if !lbl.trim().is_empty() && amt > 0 {
                            lock_safe(&ctx.state.session).add(&lbl, amt, &spath);
                            refresh_session_view(ctx);
                        }
                    }
                    9510 => {
                        lock_safe(&ctx.state.session).add("Cayo Perico Soygunu", 1_400_000, &spath);
                        refresh_session_view(ctx);
                    }
                    9511 => {
                        lock_safe(&ctx.state.session).add(
                            "Diamond Casino Soygunu",
                            1_600_000,
                            &spath,
                        );
                        refresh_session_view(ctx);
                    }
                    9512 => {
                        lock_safe(&ctx.state.session).add(
                            "Asit Laboratuvarı Satışı",
                            351_000,
                            &spath,
                        );
                        refresh_session_view(ctx);
                    }
                    9513 => {
                        lock_safe(&ctx.state.session).add("Gece Kulübü Kasası", 250_000, &spath);
                        refresh_session_view(ctx);
                    }
                    9502 => {
                        lock_safe(&ctx.state.session).clear(&spath);
                        refresh_session_view(ctx);
                    }
                    9503 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = SESS_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut SessionCtx);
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
