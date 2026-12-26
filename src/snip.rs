use crate::ui::{enable_dark_titlebar, lock_safe, set_clipboard_text};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
    FillRect, GetStockObject, InvalidateRect, Rectangle, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_NORMAL, HBRUSH, HDC,
    HFONT, NULL_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, LoadCursorW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetForegroundWindow, SetLayeredWindowAttributes, ShowWindow, TranslateMessage, BS_PUSHBUTTON,
    ES_MULTILINE, ES_READONLY, IDC_CROSS, LWA_ALPHA, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLORSTATIC, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONDOWN, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_LAYERED,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_VISIBLE, WS_VSCROLL,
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
