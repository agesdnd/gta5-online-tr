use crate::config::{AppConfig, ZoneRect};
use crate::overlay::ZONE_SPECS;
use crate::ui::{enable_dark_titlebar, lock_safe, set_clipboard_text};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetStockObject,
    InvalidateRect, Rectangle, SelectObject, SetBkColor, SetBkMode, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CENTER, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_NORMAL, HBRUSH, HDC, HFONT,
    NULL_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, LoadCursorW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetForegroundWindow, SetLayeredWindowAttributes, ShowWindow, TranslateMessage, BS_PUSHBUTTON,
    ES_MULTILINE, ES_READONLY, IDC_ARROW, IDC_CROSS, LWA_ALPHA, MSG, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_PAINT, WM_RBUTTONDOWN, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU,
    WS_VISIBLE, WS_VSCROLL,
};

struct SnipState {
    prompt: String,
    vx: i32,
    vy: i32,
    dragging: bool,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    done: bool,
    result: Option<(i32, i32, i32, i32)>,
}

static SNIP_STATE: Mutex<Option<SnipState>> = Mutex::new(None);
static SNIP_ACTIVE: AtomicBool = AtomicBool::new(false);

struct SnipGuard;

impl Drop for SnipGuard {
    fn drop(&mut self) {
        SNIP_ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// Opens a fullscreen translucent drag-to-select picker across all monitors.
/// Returns `Some((x, y, width, height))` in virtual screen coordinates, or `None` if canceled.
pub fn select_screen_region(prompt: &str) -> Option<(i32, i32, i32, i32)> {
    if SNIP_ACTIVE.swap(true, Ordering::SeqCst) {
        return None;
    }
    let _guard = SnipGuard;

    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(snip_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: w!("GTA5OnlineTrSnip"),
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(800),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(600),
        )
    };

    {
        let mut g = lock_safe(&SNIP_STATE);
        *g = Some(SnipState {
            prompt: prompt.to_string(),
            vx,
            vy,
            dragging: false,
            start_x: 0,
            start_y: 0,
            cur_x: 0,
            cur_y: 0,
            done: false,
            result: None,
        });
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            w!("GTA5OnlineTrSnip"),
            w!("Bölge Seç"),
            WS_POPUP | WS_VISIBLE,
            vx,
            vy,
            vw,
            vh,
            HWND::default(),
            None,
            GetModuleHandleW(None).unwrap_or_default(),
            None,
        )
        .ok()?
    };

    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 105, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, true);

        let mut msg = MSG::default();
        loop {
            let is_done = lock_safe(&SNIP_STATE)
                .as_ref()
                .map(|s| s.done)
                .unwrap_or(true);
            if is_done {
                break;
            }
            let r = GetMessageW(&mut msg, HWND::default(), 0, 0);
            if r.0 == 0 {
                // Preserve WM_QUIT for the outer application message loop!
                PostQuitMessage(msg.wParam.0 as i32);
                break;
            }
            if r.0 < 0 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = ReleaseCapture();
        let _ = DestroyWindow(hwnd);
    }

    lock_safe(&SNIP_STATE).take().and_then(|s| s.result)
}

unsafe extern "system" fn snip_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Ok(mut g) = SNIP_STATE.lock() {
                if let Some(s) = g.as_mut() {
                    s.dragging = true;
                    s.start_x = x;
                    s.start_y = y;
                    s.cur_x = x;
                    s.cur_y = y;
                }
            }
            let _ = SetCapture(hwnd);
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut redraw = false;
            if let Ok(mut g) = SNIP_STATE.lock() {
                if let Some(s) = g.as_mut() {
                    if s.dragging {
                        s.cur_x = x;
                        s.cur_y = y;
                        redraw = true;
                    }
                }
            }
            if redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if let Ok(mut g) = SNIP_STATE.lock() {
                if let Some(s) = g.as_mut() {
                    if s.dragging {
                        s.dragging = false;
                        let x0 = s.start_x.min(s.cur_x);
                        let y0 = s.start_y.min(s.cur_y);
                        let w = (s.start_x - s.cur_x).abs();
                        let h = (s.start_y - s.cur_y).abs();
                        if w >= 40 && h >= 20 {
                            s.result = Some((s.vx + x0, s.vy + y0, w, h));
                        }
                        s.done = true;
                    }
                }
            }
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            if let Ok(mut g) = SNIP_STATE.lock() {
                if let Some(s) = g.as_mut() {
                    s.result = None;
                    s.done = true;
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                if let Ok(mut g) = SNIP_STATE.lock() {
                    if let Some(s) = g.as_mut() {
                        s.result = None;
                        s.done = true;
                    }
                }
                return LRESULT(0);
            }
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
            let bg = CreateSolidBrush(COLORREF(0x00120C0A));
            FillRect(hdc, &rc, bg);
            let _ = DeleteObject(bg);

            if let Ok(g) = SNIP_STATE.lock() {
                if let Some(s) = g.as_ref() {
                    let banner_txt = if s.dragging {
                        let w = (s.start_x - s.cur_x).abs();
                        let h = (s.start_y - s.cur_y).abs();
                        format!("{w} x {h} px  —  Bırak: Seç  |  ESC / Sağ Tık: İptal")
                    } else {
                        format!("{}  —  Fareyle sürükle  |  ESC / Sağ Tık: İptal", s.prompt)
                    };
                    let banner = RECT {
                        left: 24,
                        top: 24,
                        right: (rc.right - 24).min(680),
                        bottom: 64,
                    };
                    let bbg = CreateSolidBrush(COLORREF(0x001A1414));
                    FillRect(hdc, &banner, bbg);
                    let _ = DeleteObject(bbg);
                    let font = make_font(16, true);
                    let old_f = SelectObject(hdc, font);
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(hdc, COLORREF(0x0080DE4A));
                    let mut wide: Vec<u16> = banner_txt.encode_utf16().collect();
                    let len = wide.len();
                    wide.push(0);
                    if len > 0 {
                        let mut brc = banner;
                        DrawTextW(
                            hdc,
                            &mut wide[..len],
                            &mut brc,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                    SelectObject(hdc, old_f);
                    let _ = DeleteObject(font);

                    if s.dragging {
                        let x0 = s.start_x.min(s.cur_x);
                        let y0 = s.start_y.min(s.cur_y);
                        let x1 = s.start_x.max(s.cur_x);
                        let y1 = s.start_y.max(s.cur_y);
                        let pen = CreatePen(PS_SOLID, 3, COLORREF(0x0080DE4A));
                        let old_p = SelectObject(hdc, pen);
                        let null_br = GetStockObject(NULL_BRUSH);
                        let old_b = SelectObject(hdc, null_br);
                        let _ = Rectangle(hdc, x0, y0, x1, y1);
                        SelectObject(hdc, old_b);
                        SelectObject(hdc, old_p);
                        let _ = DeleteObject(pen);
                    }
                }
            }
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn make_font(px: i32, bold: bool) -> HFONT {
    let face = HSTRING::from("Segoe UI");
    unsafe {
        CreateFontW(
            -px.abs().max(12),
            0,
            0,
            0,
            if bold { FW_BOLD.0 } else { FW_NORMAL.0 } as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            PCWSTR(face.as_ptr()),
        )
    }
}

fn popup_dark_brush() -> HBRUSH {
    static BR: once_cell::sync::Lazy<isize> =
        once_cell::sync::Lazy::new(|| unsafe { CreateSolidBrush(COLORREF(0x001B1818)).0 as isize });
    HBRUSH(*BR as *mut _)
}

/// Shows a topmost dark-mode popup with the one-shot snip translation (auto-copies target text).
pub fn show_snip_result_popup(source: &str, translated: &str) {
    set_clipboard_text(translated);

    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: w!("GTA5OnlineTrSnipPopup"),
            hbrBackground: popup_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrSnipPopup"),
            w!("Anlık Ekran Çevirisi (Panoya Kopyalandı ✓)"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            340,
            240,
            560,
            300,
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

        let body = format!("ÇEVİRİ (panoya kopyalandı):\r\n{translated}\r\n\r\n----------------------------------------\r\nKAYNAK (OCR):\r\n{source}");
        let wbody = HSTRING::from(body);
        if let Ok(edit) = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            PCWSTR(wbody.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            16,
            512,
            195,
            hwnd,
            None,
            hinst,
            None,
        ) {
            let f = make_font(15, false);
            SendMessageW(edit, WM_SETFONT, WPARAM(f.0 as usize), LPARAM(1));
        }

        if let Ok(btn) = CreateWindowExW(
            Default::default(),
            w!("BUTTON"),
            w!("Kapat"),
            WS_CHILD
                | WS_VISIBLE
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
            418,
            222,
            110,
            30,
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::HMENU(5001 as *mut _),
            hinst,
            None,
        ) {
            let f = make_font(14, true);
            SendMessageW(btn, WM_SETFONT, WPARAM(f.0 as usize), LPARAM(1));
        }

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            if (wparam.0 & 0xFFFF) == 5001 {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let hdc = HDC(wparam.0 as *mut _);
            SetTextColor(hdc, COLORREF(0x00F5F4F4));
            SetBkColor(hdc, COLORREF(0x001B1818));
            return LRESULT(popup_dark_brush().0 as isize);
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DragKind {
    Move,
    Resize,
}

struct ZoneEditorState {
    vx: i32,
    vy: i32,
    vw: i32,
    vh: i32,
    zones: BTreeMap<String, ZoneRect>,
    active_key: Option<String>,
    drag_kind: DragKind,
    grab_dx: i32,
    grab_dy: i32,
    done: bool,
    saved: bool,
}

static ZONE_ED_STATE: Mutex<Option<ZoneEditorState>> = Mutex::new(None);

/// Opens an interactive fullscreen editor showing all enabled zones simultaneously.
/// Drag inside any zone to move it, drag its bottom-right handle to resize, press ENTER to save or ESC/Right-Click to cancel.
pub fn edit_all_zones_interactive(cfg: &AppConfig) -> Option<BTreeMap<String, ZoneRect>> {
    if SNIP_ACTIVE.swap(true, Ordering::SeqCst) {
        return None;
    }
    let _guard = SnipGuard;

    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(zone_editor_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            lpszClassName: w!("GTA5OnlineTrZoneEditor"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(800),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(600),
        )
    };

    {
        let mut g = lock_safe(&ZONE_ED_STATE);
        *g = Some(ZoneEditorState {
            vx,
            vy,
            vw,
            vh,
            zones: cfg.zones.clone(),
            active_key: None,
            drag_kind: DragKind::Move,
            grab_dx: 0,
            grab_dy: 0,
            done: false,
            saved: false,
        });
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            w!("GTA5OnlineTrZoneEditor"),
            w!("Bölge Düzenleyici"),
            WS_POPUP | WS_VISIBLE,
            vx,
            vy,
            vw,
            vh,
            HWND::default(),
            None,
            GetModuleHandleW(None).unwrap_or_default(),
            None,
        )
        .ok()?
    };

    unsafe {
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 145, LWA_ALPHA);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, true);

        let mut msg = MSG::default();
        loop {
            let is_done = lock_safe(&ZONE_ED_STATE)
                .as_ref()
                .map(|s| s.done)
                .unwrap_or(true);
            if is_done {
                break;
            }
            let r = GetMessageW(&mut msg, HWND::default(), 0, 0);
            if r.0 == 0 {
                PostQuitMessage(msg.wParam.0 as i32);
                break;
            }
            if r.0 < 0 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = ReleaseCapture();
        let _ = DestroyWindow(hwnd);
    }

    lock_safe(&ZONE_ED_STATE)
        .take()
        .and_then(|s| if s.saved { Some(s.zones) } else { None })
}

unsafe extern "system" fn zone_editor_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const HANDLE_SZ: i32 = 18;
    match msg {
        WM_LBUTTONDOWN => {
            let mx = (lparam.0 & 0xFFFF) as i16 as i32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut hit = false;
            if let Ok(mut g) = ZONE_ED_STATE.lock() {
                if let Some(s) = g.as_mut() {
                    let sx = s.vx + mx;
                    let sy = s.vy + my;
                    for spec in ZONE_SPECS.iter().rev() {
                        if let Some(z) = s.zones.get(spec.key) {
                            if !z.enabled {
                                continue;
                            }
                            let right = z.x + z.width;
                            let bottom = z.y + z.height;
                            if sx >= right - HANDLE_SZ
                                && sx <= right + 6
                                && sy >= bottom - HANDLE_SZ
                                && sy <= bottom + 6
                            {
                                s.active_key = Some(spec.key.to_string());
                                s.drag_kind = DragKind::Resize;
                                s.grab_dx = right - sx;
                                s.grab_dy = bottom - sy;
                                hit = true;
                                break;
                            }
                            if sx >= z.x && sx <= right && sy >= z.y && sy <= bottom {
                                s.active_key = Some(spec.key.to_string());
                                s.drag_kind = DragKind::Move;
                                s.grab_dx = sx - z.x;
                                s.grab_dy = sy - z.y;
                                hit = true;
                                break;
                            }
                        }
                    }
                }
            }
            if hit {
                let _ = SetCapture(hwnd);
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let mx = (lparam.0 & 0xFFFF) as i16 as i32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut redraw = false;
            if let Ok(mut g) = ZONE_ED_STATE.lock() {
                if let Some(s) = g.as_mut() {
                    if let Some(key) = s.active_key.clone() {
                        let sx = s.vx + mx;
                        let sy = s.vy + my;
                        let min_x = s.vx;
                        let min_y = s.vy;
                        let max_x = s.vx + s.vw;
                        let max_y = s.vy + s.vh;
                        let kind = s.drag_kind;
                        let dx = s.grab_dx;
                        let dy = s.grab_dy;
                        if let Some(z) = s.zones.get_mut(&key) {
                            match kind {
                                DragKind::Move => {
                                    z.x = (sx - dx).clamp(min_x, (max_x - z.width).max(min_x));
                                    z.y = (sy - dy).clamp(min_y, (max_y - z.height).max(min_y));
                                }
                                DragKind::Resize => {
                                    z.width = (sx + dx - z.x).clamp(80, (max_x - z.x).max(80));
                                    z.height = (sy + dy - z.y).clamp(25, (max_y - z.y).max(25));
                                }
                            }
                            redraw = true;
                        }
                    }
                }
            }
            if redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if let Ok(mut g) = ZONE_ED_STATE.lock() {
                if let Some(s) = g.as_mut() {
                    s.active_key = None;
                }
            }
            let _ = InvalidateRect(hwnd, None, false);
            return LRESULT(0);
        }
        WM_RBUTTONDOWN => {
            if let Ok(mut g) = ZONE_ED_STATE.lock() {
                if let Some(s) = g.as_mut() {
                    s.saved = false;
                    s.done = true;
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_RETURN.0 || vk == VK_ESCAPE.0 {
                if let Ok(mut g) = ZONE_ED_STATE.lock() {
                    if let Some(s) = g.as_mut() {
                        s.saved = vk == VK_RETURN.0;
                        s.done = true;
                    }
                }
                return LRESULT(0);
            }
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);

            let mem_dc = CreateCompatibleDC(hdc);
            let mem_bm = CreateCompatibleBitmap(hdc, w, h);
            let old_bm = SelectObject(mem_dc, mem_bm);

            let bg = CreateSolidBrush(COLORREF(0x00140E0C));
            FillRect(mem_dc, &rc, bg);
            let _ = DeleteObject(bg);

            if let Ok(g) = ZONE_ED_STATE.lock() {
                if let Some(s) = g.as_ref() {
                    // Top instruction bar
                    let banner = RECT {
                        left: 24,
                        top: 16,
                        right: (w - 24).min(860),
                        bottom: 56,
                    };
                    let bbg = CreateSolidBrush(COLORREF(0x001C1614));
                    FillRect(mem_dc, &banner, bbg);
                    let _ = DeleteObject(bbg);

                    let bfont = make_font(16, true);
                    let old_f = SelectObject(mem_dc, bfont);
                    SetBkMode(mem_dc, TRANSPARENT);
                    SetTextColor(mem_dc, COLORREF(0x0080DE4A));
                    let msg_txt = "Kutuyu sürükle: Taşı  |  Sağ-alt kare: Boyutlandır  |  ENTER: Kaydet  |  ESC / Sağ Tık: İptal";
                    let mut wide: Vec<u16> = msg_txt.encode_utf16().collect();
                    let len = wide.len();
                    wide.push(0);
                    if len > 0 {
                        let mut brc = banner;
                        DrawTextW(
                            mem_dc,
                            &mut wide[..len],
                            &mut brc,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                        );
                    }
                    SelectObject(mem_dc, old_f);
                    let _ = DeleteObject(bfont);

                    let lbl_font = make_font(14, true);
                    let old_lf = SelectObject(mem_dc, lbl_font);
                    for spec in ZONE_SPECS {
                        let Some(z) = s.zones.get(spec.key) else {
                            continue;
                        };
                        if !z.enabled {
                            continue;
                        }
                        let lx = z.x - s.vx;
                        let ly = z.y - s.vy;
                        let rx = lx + z.width;
                        let by = ly + z.height;
                        let is_active = s.active_key.as_deref() == Some(spec.key);

                        let pen = CreatePen(
                            PS_SOLID,
                            if is_active { 4 } else { 3 },
                            COLORREF(spec.accent_rgb),
                        );
                        let old_p = SelectObject(mem_dc, pen);
                        let null_br = GetStockObject(NULL_BRUSH);
                        let old_b = SelectObject(mem_dc, null_br);
                        let _ = Rectangle(mem_dc, lx, ly, rx, by);
                        SelectObject(mem_dc, old_b);
                        SelectObject(mem_dc, old_p);
                        let _ = DeleteObject(pen);

                        // Label chip inside top-left of zone
                        let chip = RECT {
                            left: lx + 4,
                            top: ly + 4,
                            right: (lx + 260).min(rx - 4),
                            bottom: (ly + 28).min(by - 4),
                        };
                        let cbg = CreateSolidBrush(COLORREF(0x00181212));
                        FillRect(mem_dc, &chip, cbg);
                        let _ = DeleteObject(cbg);

                        SetTextColor(mem_dc, COLORREF(spec.accent_rgb));
                        let label = format!("{} ({}x{})", spec.title, z.width, z.height);
                        let mut lw: Vec<u16> = label.encode_utf16().collect();
                        let llen = lw.len();
                        lw.push(0);
                        if llen > 0 {
                            let mut trc = RECT {
                                left: chip.left + 6,
                                top: chip.top + 2,
                                right: chip.right - 4,
                                bottom: chip.bottom,
                            };
                            DrawTextW(mem_dc, &mut lw[..llen], &mut trc, DT_LEFT | DT_NOPREFIX);
                        }

                        // Bright bottom-right resize handle
                        let hrc = RECT {
                            left: (rx - HANDLE_SZ).max(lx + 4),
                            top: (by - HANDLE_SZ).max(ly + 4),
                            right: rx,
                            bottom: by,
                        };
                        let hbr = CreateSolidBrush(COLORREF(spec.accent_rgb));
                        FillRect(mem_dc, &hrc, hbr);
                        let _ = DeleteObject(hbr);
                    }
                    SelectObject(mem_dc, old_lf);
                    let _ = DeleteObject(lbl_font);
                }
            }

            let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bm);
            let _ = DeleteObject(mem_bm);
            let _ = DeleteDC(mem_dc);
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
