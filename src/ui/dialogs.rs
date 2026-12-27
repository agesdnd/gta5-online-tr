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
static API_CTX: CtxSlot<ApiSettingsCtx> = CtxSlot::new();

pub fn open_api_settings(state: Arc<SharedState>) {
    if let Some(ctx) = API_CTX.get() {
        unsafe {
            let _ = ShowWindow(ctx.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(ctx.hwnd);
        }
        return;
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

        let ctx = ApiSettingsCtx {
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
        };
        API_CTX.set(ctx);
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
            if let Some(ctx) = API_CTX.get() {
                let ctx = &*ctx;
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
                                crate::applog::register_secret(&new_llm_key);
                                cfg.llm_api_key = new_llm_key;
                            }
                            cfg.llm_model = new_llm_model;
                            if !new_deepl.is_empty() {
                                crate::applog::register_secret(&new_deepl);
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
            API_CTX.take();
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
static GLOSS_CTX: CtxSlot<GlossaryCtx> = CtxSlot::new();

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
    if let Some(ctx) = GLOSS_CTX.get() {
        unsafe {
            refresh_glossary_view(&ctx);
            let _ = ShowWindow(ctx.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(ctx.hwnd);
        }
        return;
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

        let ctx = GlossaryCtx {
            hwnd,
            state,
            list_box,
            edit_en,
            edit_tr,
        };
        refresh_glossary_view(&ctx);
        GLOSS_CTX.set(ctx);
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
            if let Some(ctx) = GLOSS_CTX.get() {
                let ctx = &*ctx;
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
            GLOSS_CTX.take();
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
static HIST_CTX: CtxSlot<HistoryCtx> = CtxSlot::new();

fn refresh_history_view(ctx: &HistoryCtx) {
    let txt = lock_safe(&ctx.state.history).format_text();
    let wt = HSTRING::from(txt);
    unsafe {
        let _ = SetWindowTextW(ctx.out_box, PCWSTR(wt.as_ptr()));
    }
}

pub fn open_history_window(state: Arc<SharedState>) {
    if let Some(ctx) = HIST_CTX.get() {
        unsafe {
            refresh_history_view(&ctx);
            let _ = ShowWindow(ctx.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(ctx.hwnd);
        }
        return;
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

        let ctx = HistoryCtx {
            hwnd,
            state,
            out_box,
            edit_src,
            edit_fix,
        };
        refresh_history_view(&ctx);
        HIST_CTX.set(ctx);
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
            if let Some(ctx) = HIST_CTX.get() {
                let ctx = &*ctx;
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
            HIST_CTX.take();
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
static NOTES_CTX: CtxSlot<NotesCtx> = CtxSlot::new();

unsafe fn read_edit_text_large(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 32768];
    let len = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

pub fn open_notes_window(state: Arc<SharedState>) {
    if let Some(ctx) = NOTES_CTX.get() {
        unsafe {
            let _ = ShowWindow(ctx.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(ctx.hwnd);
        }
        return;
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

        let ctx = NotesCtx {
            hwnd,
            state,
            edit_notes,
        };
        NOTES_CTX.set(ctx);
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
            if let Some(ctx) = NOTES_CTX.get() {
                let ctx = &*ctx;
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
            NOTES_CTX.take();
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
static SESS_CTX: CtxSlot<SessionCtx> = CtxSlot::new();

fn refresh_session_view(ctx: &SessionCtx) {
    let txt = lock_safe(&ctx.state.session).format_text();
    let wt = HSTRING::from(txt);
    unsafe {
        let _ = SetWindowTextW(ctx.out_box, PCWSTR(wt.as_ptr()));
    }
}

pub fn open_session_window(state: Arc<SharedState>) {
    if let Some(ctx) = SESS_CTX.get() {
        unsafe {
            refresh_session_view(&ctx);
            let _ = ShowWindow(ctx.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(ctx.hwnd);
        }
        return;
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

        let ctx = SessionCtx {
            hwnd,
            state,
            out_box,
            edit_label,
            edit_amt,
        };
        refresh_session_view(&ctx);
        SESS_CTX.set(ctx);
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
            if let Some(ctx) = SESS_CTX.get() {
                let ctx = &*ctx;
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
            SESS_CTX.take();
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === Visual Settings (Trackbars + Live Preview) & Hotkey Rebinding Window ===
struct VisualSettingsCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    trk_opacity: HWND,
    trk_font: HWND,
    trk_read: HWND,
    lbl_opacity: HWND,
    lbl_font: HWND,
    lbl_read: HWND,
    edit_hotkeys: Vec<(String, HWND)>,
    lbl_status: HWND,
}
static VIS_CTX: CtxSlot<VisualSettingsCtx> = CtxSlot::new();

#[allow(clippy::too_many_arguments)]
unsafe fn create_trackbar(
    parent: HWND,
    hinst: windows::Win32::Foundation::HMODULE,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    min_v: i32,
    max_v: i32,
    pos: i32,
) -> HWND {
    let tb = CreateWindowExW(
        Default::default(),
        w!("msctls_trackbar32"),
        w!(""),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP,
        x,
        y,
        w,
        h,
        parent,
        None,
        hinst,
        None,
    )
    .unwrap_or_default();
    SendMessageW(tb, TBM_SETRANGEMIN, WPARAM(0), LPARAM(min_v as isize));
    SendMessageW(tb, TBM_SETRANGEMAX, WPARAM(0), LPARAM(max_v as isize));
    SendMessageW(tb, TBM_SETPOS, WPARAM(1), LPARAM(pos as isize));
    tb
}

#[allow(clippy::too_many_arguments)]
unsafe fn create_label_hwnd(
    parent: HWND,
    hinst: windows::Win32::Foundation::HMODULE,
    text: &str,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> HWND {
    let wt = HSTRING::from(text);
    let lbl = CreateWindowExW(
        Default::default(),
        w!("STATIC"),
        PCWSTR(wt.as_ptr()),
        WS_CHILD | WS_VISIBLE,
        x,
        y,
        w,
        h,
        parent,
        None,
        hinst,
        None,
    )
    .unwrap_or_default();
    apply_dialog_font(lbl);
    lbl
}

pub fn open_visual_settings(state: Arc<SharedState>) {
    if let Some(ctx) = VIS_CTX.get() {
        unsafe {
            let _ = ShowWindow(ctx.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(ctx.hwnd);
        }
        return;
    }
    static INIT_CC: std::sync::Once = std::sync::Once::new();
    INIT_CC.call_once(|| unsafe {
        let icc = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES,
        };
        let _ = InitCommonControlsEx(&icc);
    });
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(vis_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrVisuals"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let cfg = lock_safe(&state.config).clone();
    let lang = cfg.ui_lang;
    let op_pct = (cfg.opacity * 100.0).round().clamp(50.0, 100.0) as i32;
    let font_pct = cfg.font_scale_pct.clamp(70, 160) as i32;
    let read_pct = cfg.read_time_scale_pct.clamp(50, 200) as i32;

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wtitle = HSTRING::from(t(
            lang,
            "GTA 5 Online TR — Görünüm Kaydırıcıları & Kısayol Atama",
            "GTA 5 Online TR — Visual Sliders & Hotkey Rebinding",
        ));
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrVisuals"),
            PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            310,
            120,
            560,
            515,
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

        let lbl_opacity = create_label_hwnd(
            hwnd,
            hinst,
            &format!(
                "{}: {op_pct}%",
                t(lang, "Altyazı Kutu Opaklığı", "Subtitle Box Opacity")
            ),
            16,
            14,
            350,
            20,
        );
        let trk_opacity = create_trackbar(hwnd, hinst, 16, 36, 512, 28, 50, 100, op_pct);

        let lbl_font = create_label_hwnd(
            hwnd,
            hinst,
            &format!(
                "{}: {font_pct}%",
                t(lang, "Yazı Boyutu Ölçeği", "Subtitle Font Scale")
            ),
            16,
            72,
            350,
            20,
        );
        let trk_font = create_trackbar(hwnd, hinst, 16, 94, 512, 28, 70, 160, font_pct);

        let lbl_read = create_label_hwnd(
            hwnd,
            hinst,
            &format!(
                "{}: {read_pct}%",
                t(
                    lang,
                    "Ekranda Kalma / Okuma Süresi",
                    "Subtitle Read Hold Time"
                )
            ),
            16,
            130,
            350,
            20,
        );
        let trk_read = create_trackbar(hwnd, hinst, 16, 152, 512, 28, 50, 200, read_pct);

        create_label(
            hwnd,
            hinst,
            &format!(
                "{} ({} + A-Z / 0-9):",
                t(
                    lang,
                    "Kısayol Tuşlarını Özelleştir",
                    "Customize Hotkey Letters"
                ),
                cfg.hotkey_modifier.prefix()
            ),
            16,
            194,
            512,
            20,
        );

        let mut edit_hotkeys = Vec::with_capacity(HOTKEY_KEYS.len());
        for (idx, &(key, lbl_tr, lbl_en)) in HOTKEY_KEYS.iter().enumerate() {
            let col = (idx % 3) as i32;
            let row = (idx / 3) as i32;
            let bx = 16 + col * 176;
            let by = 222 + row * 46;
            let short_lbl = t(lang, lbl_tr, lbl_en)
                .split('(')
                .next()
                .unwrap_or(key)
                .trim();
            create_label(hwnd, hinst, short_lbl, bx, by, 130, 18);
            let ch = effective_hotkey_char(&cfg, key).to_string();
            let ed = create_edit_box(hwnd, hinst, &ch, bx, by + 18, 42, 24);
            edit_hotkeys.push((key.to_string(), ed));
        }

        let lbl_status = create_label_hwnd(
            hwnd,
            hinst,
            t(
                lang,
                "Kaydırıcılar anlık önizleme uygular. Kısayollar için 'Kısayolları Kaydet'e basın.",
                "Sliders apply live preview. Click 'Save Hotkeys' to rebind keys.",
            ),
            16,
            372,
            512,
            36,
        );

        create_button(
            hwnd,
            hinst,
            9701,
            t(lang, "Kısayolları Kaydet", "Save Hotkeys"),
            16,
            422,
            165,
            32,
        );
        create_button(
            hwnd,
            hinst,
            9702,
            t(lang, "Varsayılana Sıfırla", "Reset Defaults"),
            192,
            422,
            165,
            32,
        );
        create_button(
            hwnd,
            hinst,
            9703,
            t(lang, "Kapat", "Close"),
            428,
            422,
            100,
            32,
        );

        VIS_CTX.set(VisualSettingsCtx {
            hwnd,
            state,
            trk_opacity,
            trk_font,
            trk_read,
            lbl_opacity,
            lbl_font,
            lbl_read,
            edit_hotkeys,
            lbl_status,
        });
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn vis_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HSCROLL => {
            if let Some(ctx) = VIS_CTX.get() {
                let op_pct =
                    SendMessageW(ctx.trk_opacity, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as i32;
                let font_pct =
                    SendMessageW(ctx.trk_font, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as i32;
                let read_pct =
                    SendMessageW(ctx.trk_read, TBM_GETPOS, WPARAM(0), LPARAM(0)).0 as i32;
                let lang = {
                    let mut cfg = lock_safe(&ctx.state.config);
                    cfg.opacity = (op_pct.clamp(50, 100) as f64) / 100.0;
                    cfg.font_scale_pct = font_pct.clamp(70, 160) as u32;
                    cfg.read_time_scale_pct = read_pct.clamp(50, 200) as u32;
                    let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                    cfg.ui_lang
                };
                let w1 = HSTRING::from(format!(
                    "{}: {op_pct}%",
                    t(lang, "Altyazı Kutu Opaklığı", "Subtitle Box Opacity")
                ));
                let w2 = HSTRING::from(format!(
                    "{}: {font_pct}%",
                    t(lang, "Yazı Boyutu Ölçeği", "Subtitle Font Scale")
                ));
                let w3 = HSTRING::from(format!(
                    "{}: {read_pct}%",
                    t(
                        lang,
                        "Ekranda Kalma / Okuma Süresi",
                        "Subtitle Read Hold Time"
                    )
                ));
                let _ = SetWindowTextW(ctx.lbl_opacity, PCWSTR(w1.as_ptr()));
                let _ = SetWindowTextW(ctx.lbl_font, PCWSTR(w2.as_ptr()));
                let _ = SetWindowTextW(ctx.lbl_read, PCWSTR(w3.as_ptr()));

                let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                if th != 0 {
                    let _ =
                        PostMessageW(HWND(th as *mut _), WM_APPLY_VISUALS, WPARAM(0), LPARAM(0));
                    let _ =
                        PostMessageW(HWND(th as *mut _), WM_COMMAND, WPARAM(CMD_TEST), LPARAM(0));
                }
            }
            return LRESULT(0);
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            if let Some(ctx) = VIS_CTX.get() {
                let lang = ui_lang(&ctx.state);
                match id {
                    9701 => {
                        let mut new_map = std::collections::BTreeMap::new();
                        let mut seen = std::collections::HashSet::new();
                        let mut err: Option<&'static str> = None;
                        for (key, ed) in &ctx.edit_hotkeys {
                            let raw = read_edit_text(*ed).trim().to_uppercase();
                            let mut chars = raw.chars();
                            match (chars.next(), chars.next()) {
                                (Some(c), None) if c.is_ascii_uppercase() || c.is_ascii_digit() => {
                                    if !seen.insert(c) {
                                        err = Some(t(
                                            lang,
                                            "Hata: Aynı harf/rakam birden fazla kısayola atanamaz!",
                                            "Error: Duplicate hotkey character detected!",
                                        ));
                                        break;
                                    }
                                    new_map.insert(key.clone(), c.to_string());
                                }
                                _ => {
                                    err = Some(t(
                                        lang,
                                        "Hata: Her kutuya tek bir A-Z harfi veya 0-9 rakamı yazın.",
                                        "Error: Enter a single A-Z letter or 0-9 digit per box.",
                                    ));
                                    break;
                                }
                            }
                        }
                        if let Some(msg) = err {
                            let wm = HSTRING::from(msg);
                            let _ = SetWindowTextW(ctx.lbl_status, PCWSTR(wm.as_ptr()));
                        } else {
                            {
                                let mut cfg = lock_safe(&ctx.state.config);
                                cfg.hotkey_overrides = new_map;
                                let _ =
                                    cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                            }
                            let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                            if th != 0 {
                                let _ = PostMessageW(
                                    HWND(th as *mut _),
                                    WM_RELOAD_HOTKEYS,
                                    WPARAM(0),
                                    LPARAM(0),
                                );
                            }
                            let wm = HSTRING::from(t(
                                lang,
                                "✓ Kısayollar kaydedildi ve yeniden etkinleştirildi.",
                                "✓ Hotkeys saved and re-registered.",
                            ));
                            let _ = SetWindowTextW(ctx.lbl_status, PCWSTR(wm.as_ptr()));
                        }
                    }
                    9702 => {
                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            cfg.opacity = 0.88;
                            cfg.font_scale_pct = 100;
                            cfg.read_time_scale_pct = 100;
                            cfg.hotkey_overrides.clear();
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        SendMessageW(ctx.trk_opacity, TBM_SETPOS, WPARAM(1), LPARAM(88));
                        SendMessageW(ctx.trk_font, TBM_SETPOS, WPARAM(1), LPARAM(100));
                        SendMessageW(ctx.trk_read, TBM_SETPOS, WPARAM(1), LPARAM(100));
                        let cfg = lock_safe(&ctx.state.config).clone();
                        for (key, ed) in &ctx.edit_hotkeys {
                            let ws = HSTRING::from(effective_hotkey_char(&cfg, key).to_string());
                            let _ = SetWindowTextW(*ed, PCWSTR(ws.as_ptr()));
                        }
                        let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                        if th != 0 {
                            let _ = PostMessageW(
                                HWND(th as *mut _),
                                WM_APPLY_VISUALS,
                                WPARAM(0),
                                LPARAM(0),
                            );
                            let _ = PostMessageW(
                                HWND(th as *mut _),
                                WM_RELOAD_HOTKEYS,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                        let wm = HSTRING::from(t(
                            lang,
                            "✓ Görünüm ve kısayollar varsayılana sıfırlandı.",
                            "✓ Visuals and hotkeys reset to defaults.",
                        ));
                        let _ = SetWindowTextW(ctx.lbl_status, PCWSTR(wm.as_ptr()));
                    }
                    9703 => {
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
            VIS_CTX.take();
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
