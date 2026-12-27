use crate::config::{AppConfig, ZONE_KEYS};
use std::collections::HashMap;
use std::sync::Mutex;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect,
    Rectangle, SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DT_CALCRECT, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_WORDBREAK,
    FF_SWISS, FW_BOLD, NONANTIALIASED_QUALITY, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetLayeredWindowAttributes,
    SetWindowDisplayAffinity, SetWindowPos, ShowWindow, HWND_TOPMOST, LWA_ALPHA, LWA_COLORKEY,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WDA_EXCLUDEFROMCAPTURE, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

#[derive(Clone, Copy)]
pub struct ZoneSpec {
    pub key: &'static str,
    pub title: &'static str,
    pub keep_lines: bool,
    pub base_font_pt: f32,
    pub accent_rgb: u32, // COLORREF = 0x00BBGGRR
    pub hide_after_ms: u64,
    pub speakable: bool,
    pub small_text: bool,
    pub needs_dark_hud: bool,
    pub sample_text: &'static str,
}

pub const ZONE_SPECS: [ZoneSpec; 5] = [
    ZoneSpec {
        key: "Subtitle",
        title: "1. Alt Altyazı",
        keep_lines: false,
        base_font_pt: 16.0,
        accent_rgb: 0x0080DE4A, // #4ADE80
        hide_after_ms: 2400,
        speakable: true,
        small_text: false,
        needs_dark_hud: false,
        sample_text: "Lester: Harika iş! Şimdi kaçış aracına bin ve polislerden kurtul.",
    },
    ZoneSpec {
        key: "TopLeft",
        title: "2. Sol Üst Yönerge",
        keep_lines: false,
        base_font_pt: 11.5,
        accent_rgb: 0x00FAA560, // #60A5FA
        hide_after_ms: 1900,
        speakable: false,
        small_text: true,
        needs_dark_hud: true,
        sample_text: "Soygun planlama panosuna erişmek için [E] tuşuna basın.",
    },
    ZoneSpec {
        key: "Feed",
        title: "3. Sol Alt Bildirimler",
        keep_lines: true,
        base_font_pt: 10.5,
        accent_rgb: 0x00FC84C0, // #C084FC
        hide_after_ms: 2400,
        speakable: false,
        small_text: true,
        needs_dark_hud: true,
        sample_text: "SecuroServ Bildirimi:\nCEO görevi başladı. Kargoyu depoya ulaştırın.",
    },
    ZoneSpec {
        key: "Chat",
        title: "4. Oyun İçi Sohbet",
        keep_lines: true,
        base_font_pt: 10.5,
        accent_rgb: 0x00EED322, // #22D3EE
        hide_after_ms: 3000,
        speakable: false,
        small_text: true,
        needs_dark_hud: false,
        sample_text: "Lobi Sohbeti:\nAlex: Cayo Perico soygunu için 1 kişi lazım.",
    },
    ZoneSpec {
        key: "Phone",
        title: "5. Telefon / Mesajlar",
        keep_lines: true,
        base_font_pt: 11.0,
        accent_rgb: 0x0024BFFB, // #FBBF24
        hide_after_ms: 2000,
        speakable: true,
        small_text: true,
        needs_dark_hud: false,
        sample_text: "Pavel (Mesaj):\nKaptan, Kosatka hazır. Denizaltıya gel.",
    },
];

pub fn spec_for(key: &str) -> &'static ZoneSpec {
    ZONE_SPECS
        .iter()
        .find(|s| s.key == key)
        .unwrap_or(&ZONE_SPECS[0])
}

#[derive(Clone)]
struct OverlayPaintData {
    text: String,
    accent_rgb: u32,
    speaker_rgb: Option<u32>,
    text_rgb: u32,
    bg_rgb: u32,
    font_family: String,
    font_px: i32,
    centered: bool,
    cinematic: bool,
    wireframe_title: Option<String>,
}

static OVERLAY_DATA: once_cell::sync::Lazy<Mutex<HashMap<isize, OverlayPaintData>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(HashMap::new()));

fn scaled_font_px(base_pt: f32, cfg: &AppConfig) -> i32 {
    let base_px = pt_to_px(base_pt + cfg.font_scale.delta_pt());
    let pct = cfg.font_scale_pct.clamp(70, 160) as i32;
    ((base_px * pct) / 100).max(12)
}

pub struct OverlayManager {
    hwnds: HashMap<String, HWND>,
    wireframes: Vec<HWND>,
    pub can_exclude_capture: bool,
}

impl OverlayManager {
    pub fn new(cfg: &AppConfig) -> Self {
        register_overlay_class();
        let mut hwnds = HashMap::new();
        let mut can_exclude = false;
        let alpha = (cfg.opacity.clamp(0.5, 1.0) * 255.0).round() as u8;

        for spec in ZONE_SPECS {
            let ex = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TOPMOST;
            let hwnd = unsafe {
                CreateWindowExW(
                    ex,
                    w!("GTA5OnlineTrOverlay"),
                    w!(""),
                    WS_POPUP,
                    0,
                    0,
                    300,
                    60,
                    HWND::default(),
                    None,
                    GetModuleHandleW(None).unwrap_or_default(),
                    None,
                )
                .unwrap_or_default()
            };
            if !hwnd.0.is_null() {
                let cinematic = spec.key == "Subtitle" && cfg.cinematic_subtitles;
                unsafe {
                    if cinematic {
                        let _ = SetLayeredWindowAttributes(
                            hwnd,
                            COLORREF(0x00FF00FF),
                            255,
                            LWA_COLORKEY,
                        );
                    } else {
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
                    }
                    if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok() {
                        can_exclude = true;
                    }
                }
                if let Ok(mut map) = OVERLAY_DATA.lock() {
                    map.insert(
                        hwnd.0 as isize,
                        OverlayPaintData {
                            text: String::new(),
                            accent_rgb: spec.accent_rgb,
                            speaker_rgb: None,
                            text_rgb: cfg.subtitle_theme.text_rgb(),
                            bg_rgb: cfg.subtitle_theme.bg_rgb(),
                            font_family: cfg.font_family.clone(),
                            font_px: scaled_font_px(spec.base_font_pt, cfg),
                            centered: spec.key == "Subtitle",
                            cinematic,
                            wireframe_title: None,
                        },
                    );
                }
                hwnds.insert(spec.key.to_string(), hwnd);
            }
        }
        Self {
            hwnds,
            wireframes: Vec::new(),
            can_exclude_capture: can_exclude,
        }
    }

    pub fn apply_visuals(&self, cfg: &AppConfig) {
        let alpha = (cfg.opacity.clamp(0.5, 1.0) * 255.0).round() as u8;
        for spec in ZONE_SPECS {
            if let Some(&hwnd) = self.hwnds.get(spec.key) {
                let cinematic = spec.key == "Subtitle" && cfg.cinematic_subtitles;
                unsafe {
                    if cinematic {
                        let _ = SetLayeredWindowAttributes(
                            hwnd,
                            COLORREF(0x00FF00FF),
                            255,
                            LWA_COLORKEY,
                        );
                    } else {
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
                    }
                }
                if let Ok(mut map) = OVERLAY_DATA.lock() {
                    if let Some(d) = map.get_mut(&(hwnd.0 as isize)) {
                        d.font_px = scaled_font_px(spec.base_font_pt, cfg);
                        d.cinematic = cinematic;
                        d.text_rgb = cfg.subtitle_theme.text_rgb();
                        d.bg_rgb = cfg.subtitle_theme.bg_rgb();
                        d.font_family = cfg.font_family.clone();
                    }
                }
                unsafe {
                    let _ = InvalidateRect(hwnd, None, true);
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn show_text(&self, key: &str, text: &str, cfg: &AppConfig) {
        self.show_text_ex(key, text, cfg, None);
    }

    pub fn show_text_ex(&self, key: &str, text: &str, cfg: &AppConfig, speaker_rgb: Option<u32>) {
        let Some(&hwnd) = self.hwnds.get(key) else {
            return;
        };
        if text.trim().is_empty() {
            self.hide_zone(key);
            return;
        }
        let spec = spec_for(key);
        let Some(zr) = cfg.zones.get(key) else {
            return;
        };
        let cinematic = key == "Subtitle" && cfg.cinematic_subtitles;
        let alpha = (cfg.opacity.clamp(0.5, 1.0) * 255.0).round() as u8;
        let font_px = scaled_font_px(spec.base_font_pt, cfg);
        let (x, y, w, h) = compute_bounds(key, zr, text, font_px, cfg, self.can_exclude_capture);

        unsafe {
            if cinematic {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0x00FF00FF), 255, LWA_COLORKEY);
            } else {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
            }
        }

        if let Ok(mut map) = OVERLAY_DATA.lock() {
            map.insert(
                hwnd.0 as isize,
                OverlayPaintData {
                    text: text.to_string(),
                    accent_rgb: speaker_rgb.unwrap_or(spec.accent_rgb),
                    speaker_rgb,
                    text_rgb: cfg.subtitle_theme.text_rgb(),
                    bg_rgb: cfg.subtitle_theme.bg_rgb(),
                    font_family: cfg.font_family.clone(),
                    font_px,
                    centered: key == "Subtitle",
                    cinematic,
                    wireframe_title: None,
                },
            );
        }
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(hwnd, None, true);
        }
    }

    pub fn hide_zone(&self, key: &str) {
        if let Some(&hwnd) = self.hwnds.get(key) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    pub fn hide_all(&self) {
        for key in ZONE_KEYS {
            self.hide_zone(key);
        }
    }

    pub fn show_wireframes(&mut self, cfg: &AppConfig) {
        self.close_wireframes();
        for spec in ZONE_SPECS {
            let Some(zr) = cfg.zones.get(spec.key) else {
                continue;
            };
            if !zr.enabled {
                continue;
            }
            let ex = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_TOPMOST;
            let hwnd = unsafe {
                CreateWindowExW(
                    ex,
                    w!("GTA5OnlineTrOverlay"),
                    w!(""),
                    WS_POPUP,
                    zr.x,
                    zr.y,
                    zr.width,
                    zr.height,
                    HWND::default(),
                    None,
                    GetModuleHandleW(None).unwrap_or_default(),
                    None,
                )
                .unwrap_or_default()
            };
            if !hwnd.0.is_null() {
                unsafe {
                    let _ =
                        SetLayeredWindowAttributes(hwnd, COLORREF(0x00FF00FF), 255, LWA_COLORKEY);
                    let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
                }
                if let Ok(mut map) = OVERLAY_DATA.lock() {
                    map.insert(
                        hwnd.0 as isize,
                        OverlayPaintData {
                            text: String::new(),
                            accent_rgb: spec.accent_rgb,
                            speaker_rgb: None,
                            text_rgb: cfg.subtitle_theme.text_rgb(),
                            bg_rgb: cfg.subtitle_theme.bg_rgb(),
                            font_family: cfg.font_family.clone(),
                            font_px: 16,
                            centered: false,
                            cinematic: false,
                            wireframe_title: Some(spec.title.to_string()),
                        },
                    );
                }
                unsafe {
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    let _ = InvalidateRect(hwnd, None, true);
                }
                self.wireframes.push(hwnd);
            }
        }
    }

    pub fn close_wireframes(&mut self) {
        for hwnd in self.wireframes.drain(..) {
            if let Ok(mut map) = OVERLAY_DATA.lock() {
                map.remove(&(hwnd.0 as isize));
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    pub fn destroy_all(&mut self) {
        self.close_wireframes();
        for (_, hwnd) in self.hwnds.drain() {
            if let Ok(mut map) = OVERLAY_DATA.lock() {
                map.remove(&(hwnd.0 as isize));
            }
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

fn pt_to_px(pt: f32) -> i32 {
    (pt.max(8.5) * 1.45).round() as i32
}

fn compute_bounds(
    key: &str,
    zr: &crate::config::ZoneRect,
    text: &str,
    font_px: i32,
    cfg: &AppConfig,
    can_exclude: bool,
) -> (i32, i32, i32, i32) {
    let cover = cfg.cover_mode && can_exclude;
    let mon_l = cfg.monitor_left;
    let mon_t = cfg.monitor_top;
    let sw = cfg.screen_width.max(800);
    let sh = cfg.screen_height.max(600);
    let mut x = zr.x;
    let y;
    let mut w = zr.width;
    let h;

    match key {
        "Subtitle" => {
            let text_h = measure_text_height(text, (w - 32).max(120), font_px, &cfg.font_family);
            h = (text_h + 24).clamp(62, zr.height.max(120));
            y = if cover {
                zr.y + ((zr.height - h) / 2).max(0)
            } else {
                (zr.y - h - 8).max(mon_t + 10)
            };
        }
        "TopLeft" => {
            let text_h = measure_text_height(text, (w - 32).max(120), font_px, &cfg.font_family);
            h = (text_h + 22).clamp(52, zr.height.max(180));
            y = if cover {
                zr.y
            } else {
                (zr.y + zr.height + 8).min(mon_t + sh - h - 10)
            };
        }
        "Feed" => {
            let text_h = measure_text_height(text, (w - 32).max(120), font_px, &cfg.font_family);
            h = (text_h + 22).clamp(54, zr.height.max(200));
            y = (zr.y + zr.height - h).max(mon_t + 10);
            x = if cover {
                zr.x
            } else {
                (zr.x + zr.width + 10).min(mon_l + sw - w - 10)
            };
        }
        _ => {
            w = ((sw as f64 * 0.24) as i32).clamp(300, 440);
            let text_h = measure_text_height(text, (w - 32).max(120), font_px, &cfg.font_family);
            h = (text_h + 24).clamp(58, zr.height.max(220));
            x = (zr.x - w - 12).max(mon_l + 10);
            y = (zr.y + 8).min(mon_t + sh - h - 16);
        }
    }
    (x, y, w, h)
}

fn measure_text_height(text: &str, max_w: i32, font_px: i32, font_family: &str) -> i32 {
    if text.trim().is_empty() {
        return 24;
    }
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return 48;
        }
        let font = create_ui_font(font_px, false, font_family);
        let old = SelectObject(hdc, font);
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: max_w.max(100),
            bottom: 0,
        };
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let len = wide.len();
        wide.push(0);
        if len > 0 {
            DrawTextW(
                hdc,
                &mut wide[..len],
                &mut rc,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            );
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(font);
        let _ = DeleteDC(hdc);
        (rc.bottom - rc.top).max(24)
    }
}

unsafe fn create_ui_font(
    px: i32,
    aliased_for_colorkey: bool,
    font_family: &str,
) -> windows::Win32::Graphics::Gdi::HFONT {
    let face_name = if font_family.trim().is_empty() {
        "Segoe UI"
    } else {
        font_family.trim()
    };
    let face = HSTRING::from(face_name);
    let qual = if aliased_for_colorkey {
        NONANTIALIASED_QUALITY.0
    } else {
        CLEARTYPE_QUALITY.0
    };
    CreateFontW(
        -px.abs().max(12),
        0,
        0,
        0,
        FW_BOLD.0 as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.0 as u32,
        OUT_DEFAULT_PRECIS.0 as u32,
        CLIP_DEFAULT_PRECIS.0 as u32,
        qual as u32,
        (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
        PCWSTR(face.as_ptr()),
    )
}

fn register_overlay_class() {
    static REGISTERED: std::sync::Once = std::sync::Once::new();
    REGISTERED.call_once(|| unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: w!("GTA5OnlineTrOverlay"),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == windows::Win32::UI::WindowsAndMessaging::WM_PAINT {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);

        let data = OVERLAY_DATA
            .lock()
            .ok()
            .and_then(|m| m.get(&(hwnd.0 as isize)).cloned());

        if let Some(d) = data {
            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bm = CreateCompatibleBitmap(hdc, w, h);
            let old_bm = SelectObject(mem_dc, mem_bm);

            if let Some(ref wf_title) = d.wireframe_title {
                let mag = CreateSolidBrush(COLORREF(0x00FF00FF));
                FillRect(mem_dc, &rc, mag);
                let _ = DeleteObject(mag);

                let pen = CreatePen(PS_SOLID, 4, COLORREF(d.accent_rgb));
                let old_pen = SelectObject(mem_dc, pen);
                let null_brush = windows::Win32::Graphics::Gdi::GetStockObject(
                    windows::Win32::Graphics::Gdi::NULL_BRUSH,
                );
                let old_br = SelectObject(mem_dc, null_brush);
                let _ = Rectangle(mem_dc, 2, 2, w - 2, h - 2);
                SelectObject(mem_dc, old_br);
                SelectObject(mem_dc, old_pen);
                let _ = DeleteObject(pen);

                let tag_rc = RECT {
                    left: 6,
                    top: 6,
                    right: 230.min(w - 6),
                    bottom: 32.min(h - 6),
                };
                let bg = CreateSolidBrush(COLORREF(0x00181212));
                FillRect(mem_dc, &tag_rc, bg);
                let _ = DeleteObject(bg);

                let font = create_ui_font(15, true, &d.font_family);
                let old_f = SelectObject(mem_dc, font);
                SetBkMode(mem_dc, TRANSPARENT);
                SetTextColor(mem_dc, COLORREF(d.accent_rgb));
                let mut trc = RECT {
                    left: tag_rc.left + 8,
                    top: tag_rc.top + 3,
                    right: tag_rc.right - 4,
                    bottom: tag_rc.bottom - 2,
                };
                let mut wide: Vec<u16> = wf_title.encode_utf16().collect();
                let len = wide.len();
                wide.push(0);
                if len > 0 {
                    DrawTextW(mem_dc, &mut wide[..len], &mut trc, DT_LEFT | DT_NOPREFIX);
                }
                SelectObject(mem_dc, old_f);
                let _ = DeleteObject(font);
            } else if d.cinematic {
                // Borderless transparent background (magenta chroma key) with 8-way black stroke outline
                let mag = CreateSolidBrush(COLORREF(0x00FF00FF));
                FillRect(mem_dc, &rc, mag);
                let _ = DeleteObject(mag);

                let mut wide: Vec<u16> = d.text.encode_utf16().collect();
                let len = wide.len();
                if len > 0 {
                    wide.push(0);
                    let font = create_ui_font(d.font_px + 3, true, &d.font_family);
                    let old_f = SelectObject(mem_dc, font);
                    SetBkMode(mem_dc, TRANSPARENT);
                    let flags = DT_CENTER | DT_WORDBREAK | DT_NOPREFIX;

                    let mut calc_rc = RECT {
                        left: 0,
                        top: 0,
                        right: (w - 28).max(20),
                        bottom: 0,
                    };
                    DrawTextW(
                        mem_dc,
                        &mut wide[..len],
                        &mut calc_rc,
                        DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
                    );
                    let th = (calc_rc.bottom - calc_rc.top).max(16);
                    let top_y = ((h - th) / 2).max(6);

                    // 8-direction thick black outline (use 0x00010101 so it never hits chroma key)
                    SetTextColor(mem_dc, COLORREF(0x00010101));
                    for &(ox, oy) in &[
                        (-2, 0),
                        (2, 0),
                        (0, -2),
                        (0, 2),
                        (-2, -2),
                        (2, -2),
                        (-2, 2),
                        (2, 2),
                    ] {
                        let mut orc = RECT {
                            left: 14 + ox,
                            top: top_y + oy,
                            right: (w - 14 + ox).max(20),
                            bottom: (h - 6 + oy).max(20),
                        };
                        DrawTextW(mem_dc, &mut wide[..len], &mut orc, flags);
                    }

                    // Foreground text (theme text color, or speaker highlight)
                    SetTextColor(mem_dc, COLORREF(d.speaker_rgb.unwrap_or(d.text_rgb)));
                    let mut text_rc = RECT {
                        left: 14,
                        top: top_y,
                        right: (w - 14).max(20),
                        bottom: (h - 6).max(20),
                    };
                    DrawTextW(mem_dc, &mut wide[..len], &mut text_rc, flags);

                    SelectObject(mem_dc, old_f);
                    let _ = DeleteObject(font);
                }
            } else {
                // Modern boxed background (theme-aware)
                let bg = CreateSolidBrush(COLORREF(d.bg_rgb));
                FillRect(mem_dc, &rc, bg);
                let _ = DeleteObject(bg);

                let bar_rc = if d.centered {
                    RECT {
                        left: 0,
                        top: h - 3,
                        right: w,
                        bottom: h,
                    }
                } else {
                    RECT {
                        left: 0,
                        top: 0,
                        right: 4,
                        bottom: h,
                    }
                };
                let bar_br = CreateSolidBrush(COLORREF(d.accent_rgb));
                FillRect(mem_dc, &bar_rc, bar_br);
                let _ = DeleteObject(bar_br);

                let mut wide: Vec<u16> = d.text.encode_utf16().collect();
                let len = wide.len();
                if len > 0 {
                    wide.push(0);
                    let font = create_ui_font(d.font_px, false, &d.font_family);
                    let old_f = SelectObject(mem_dc, font);
                    SetBkMode(mem_dc, TRANSPARENT);
                    let flags = if d.centered {
                        DT_CENTER | DT_WORDBREAK | DT_NOPREFIX
                    } else {
                        DT_LEFT | DT_WORDBREAK | DT_NOPREFIX
                    };

                    let mut top_y = 10;
                    if d.centered {
                        let mut calc_rc = RECT {
                            left: 0,
                            top: 0,
                            right: (w - 28).max(20),
                            bottom: 0,
                        };
                        DrawTextW(
                            mem_dc,
                            &mut wide[..len],
                            &mut calc_rc,
                            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
                        );
                        let th = (calc_rc.bottom - calc_rc.top).max(16);
                        top_y = ((h - 3 - th) / 2).max(6);
                    }

                    // Crisp drop shadow (+1,+1)
                    SetTextColor(mem_dc, COLORREF(0x00000000));
                    let mut shadow_rc = RECT {
                        left: 15,
                        top: top_y + 1,
                        right: (w - 13).max(20),
                        bottom: (h - 6).max(20),
                    };
                    DrawTextW(mem_dc, &mut wide[..len], &mut shadow_rc, flags);

                    // Main themed text
                    SetTextColor(mem_dc, COLORREF(d.text_rgb));
                    let mut text_rc = RECT {
                        left: 14,
                        top: top_y,
                        right: (w - 14).max(20),
                        bottom: (h - 7).max(20),
                    };
                    DrawTextW(mem_dc, &mut wide[..len], &mut text_rc, flags);

                    SelectObject(mem_dc, old_f);
                    let _ = DeleteObject(font);
                }
            }

            let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bm);
            let _ = DeleteObject(mem_bm);
            let _ = DeleteDC(mem_dc);
        }

        let _ = EndPaint(hwnd, &ps);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
