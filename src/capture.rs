use crate::config::{CaptureMode, TargetGame};
use std::time::Instant;
use windows::core::Interface;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::Foundation::{BOOL, HMODULE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
    D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIOutput1, IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST,
    DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    GetDC, GetDIBits, GetMonitorInfoW, MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST, SRCCOPY,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClientRect, GetForegroundWindow, GetSystemMetrics, GetWindowTextW, IsIconic,
    IsWindowVisible, SM_CXSCREEN, SM_CYSCREEN,
};

pub struct CapturedImage {
    pub width: i32,
    pub height: i32,
    /// BGRA8 top-down pixel buffer (4 bytes per pixel).
    pub bgra: Vec<u8>,
}

pub fn screen_size() -> (i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN).max(800),
            GetSystemMetrics(SM_CYSCREEN).max(600),
        )
    }
}

fn find_target_hwnd(target: &TargetGame) -> Option<HWND> {
    if matches!(target, TargetGame::AnyWindow) {
        let fg = unsafe { GetForegroundWindow() };
        if !fg.0.is_null() && target.matches_title(&window_title(fg)) {
            return Some(fg);
        }
        return None;
    }
    struct SearchCtx<'a> {
        target: &'a TargetGame,
        found: isize,
    }
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut SearchCtx<'_>);
        if IsWindowVisible(hwnd).as_bool() && ctx.target.matches_title(&window_title(hwnd)) {
            ctx.found = hwnd.0 as isize;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut ctx = SearchCtx { target, found: 0 };
    unsafe {
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut ctx as *mut SearchCtx<'_> as isize),
        );
    }
    if ctx.found != 0 {
        Some(HWND(ctx.found as *mut _))
    } else {
        None
    }
}

/// Returns `(left, top, width, height)` of the target game's client window (when in Windowed mode
/// and `track_window` is true) or its host monitor rect (when Borderless Fullscreen / not found).
pub fn active_target_bounds(target: &TargetGame, track_window: bool) -> (i32, i32, i32, i32) {
    if track_window && !matches!(target, TargetGame::AnyWindow) {
        if let Some(hwnd) = find_target_hwnd(target) {
            unsafe {
                if !IsIconic(hwnd).as_bool() {
                    let mut rc = RECT::default();
                    let mut pt = POINT { x: 0, y: 0 };
                    if GetClientRect(hwnd, &mut rc).is_ok()
                        && ClientToScreen(hwnd, &mut pt).as_bool()
                    {
                        let cw = rc.right - rc.left;
                        let ch = rc.bottom - rc.top;
                        if cw >= 640 && ch >= 400 {
                            return (pt.x, pt.y, cw, ch);
                        }
                    }
                }
            }
        }
    }
    active_target_monitor_rect(target)
}

/// Returns `(left, top, width, height)` of the monitor currently hosting the target game (falls back to primary).
pub fn active_target_monitor_rect(target: &TargetGame) -> (i32, i32, i32, i32) {
    if let Some(hwnd) = find_target_hwnd(target) {
        unsafe {
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                let w = (mi.rcMonitor.right - mi.rcMonitor.left).max(800);
                let h = (mi.rcMonitor.bottom - mi.rcMonitor.top).max(600);
                return (mi.rcMonitor.left, mi.rcMonitor.top, w, h);
            }
        }
    }
    let (w, h) = screen_size();
    (0, 0, w, h)
}

/// Returns `(left, top, width, height)` of the monitor currently hosting GTA 5 (falls back to primary).
pub fn active_gta_monitor_rect() -> (i32, i32, i32, i32) {
    active_target_monitor_rect(&TargetGame::Gta5)
}

/// Checks foreground window title ONLY (never calls OpenProcess).
pub fn is_target_foreground(target: &TargetGame) -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        target.matches_title(&window_title(hwnd))
    }
}

#[allow(dead_code)]
pub fn is_gta_foreground() -> bool {
    is_target_foreground(&TargetGame::Gta5)
}

/// Detects whether a Direct3D exclusive fullscreen app is active (overlays cannot render over it).
pub fn is_exclusive_fullscreen_active() -> bool {
    unsafe {
        matches!(
            SHQueryUserNotificationState(),
            Ok(QUNS_RUNNING_D3D_FULL_SCREEN)
        )
    }
}

pub fn is_target_window_open(target: &TargetGame) -> bool {
    find_target_hwnd(target).is_some()
}

/// Checks if any visible top-level window is GTA 5 (exact title match - ignores browser tabs/folders).
pub fn is_gta_window_open() -> bool {
    is_target_window_open(&TargetGame::Gta5)
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

pub enum CaptureOutcome {
    Image(CapturedImage),
    Unchanged,
    Failed,
}

enum DxgiErr {
    AccessLost,
    UnsupportedFormat,
    WaitTimeout,
    Other,
}

/// Safe DXGI Desktop Duplication capturer (copies only requested sub-region; zero GTA process access).
pub struct DxgiCapturer {
    context: ID3D11DeviceContext,
    device: ID3D11Device,
    dupl: IDXGIOutputDuplication,
    staging: Option<ID3D11Texture2D>,
    staging_w: u32,
    staging_h: u32,
    out_left: i32,
    out_top: i32,
    out_w: i32,
    out_h: i32,
}

impl DxgiCapturer {
    pub fn try_new(target_left: i32, target_top: i32) -> Option<Self> {
        unsafe {
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            let levels = [D3D_FEATURE_LEVEL_11_0];
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .ok()?;
            let device = device?;
            let context = context?;
            let dxgi_dev: IDXGIDevice = device.cast().ok()?;
            let adapter = dxgi_dev.GetAdapter().ok()?;

            // Pick output matching target monitor origin, else output 0
            let mut chosen_out = None;
            let mut chosen_rect = (0i32, 0i32, 1920i32, 1080i32);
            let mut idx = 0u32;
            while let Ok(output) = adapter.EnumOutputs(idx) {
                if let Ok(desc) = output.GetDesc() {
                    let l = desc.DesktopCoordinates.left;
                    let t = desc.DesktopCoordinates.top;
                    let w = (desc.DesktopCoordinates.right - l).max(1);
                    let h = (desc.DesktopCoordinates.bottom - t).max(1);
                    if idx == 0 {
                        chosen_out = Some(output.clone());
                        chosen_rect = (l, t, w, h);
                    }
                    if l == target_left && t == target_top {
                        chosen_out = Some(output);
                        chosen_rect = (l, t, w, h);
                        break;
                    }
                }
                idx += 1;
            }
            let output = chosen_out?;
            let output1: IDXGIOutput1 = output.cast().ok()?;
            let dupl = output1.DuplicateOutput(&device).ok()?;

            Some(Self {
                context,
                device,
                dupl,
                staging: None,
                staging_w: 0,
                staging_h: 0,
                out_left: chosen_rect.0,
                out_top: chosen_rect.1,
                out_w: chosen_rect.2,
                out_h: chosen_rect.3,
            })
        }
    }

    pub fn matches_monitor(&self, left: i32, top: i32, w: i32, h: i32) -> bool {
        self.out_left == left && self.out_top == top && self.out_w == w && self.out_h == h
    }

    /// Captures ONLY the requested rectangle via `CopySubresourceRegion` (~100-800 KB instead of full 9-33 MB frame).
    /// Rejects non-BGRA8 (e.g. HDR 10-bit / FP16) textures so caller falls back cleanly to GDI.
    fn capture_region(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> Result<CapturedImage, DxgiErr> {
        if width <= 4 || height <= 4 {
            return Err(DxgiErr::Other);
        }
        unsafe {
            let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            let acq = self
                .dupl
                .AcquireNextFrame(12, &mut frame_info, &mut resource);
            match acq {
                Ok(()) => {
                    let result = (|| -> Result<CapturedImage, DxgiErr> {
                        let res = resource.ok_or(DxgiErr::Other)?;
                        let tex = res.cast::<ID3D11Texture2D>().map_err(|_| DxgiErr::Other)?;
                        let mut desc = D3D11_TEXTURE2D_DESC::default();
                        tex.GetDesc(&mut desc);

                        // Validate format: reject HDR / FP16 / 10-bit surfaces so colors aren't corrupted
                        if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                            && desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM_SRGB
                        {
                            return Err(DxgiErr::UnsupportedFormat);
                        }

                        self.out_w = desc.Width as i32;
                        self.out_h = desc.Height as i32;

                        let rx = (x - self.out_left).clamp(0, self.out_w.saturating_sub(1)) as u32;
                        let ry = (y - self.out_top).clamp(0, self.out_h.saturating_sub(1)) as u32;
                        let cw = (width.max(1) as u32).min(desc.Width.saturating_sub(rx));
                        let ch = (height.max(1) as u32).min(desc.Height.saturating_sub(ry));
                        if cw <= 4 || ch <= 4 {
                            return Err(DxgiErr::Other);
                        }

                        let need_staging =
                            self.staging.is_none() || self.staging_w < cw || self.staging_h < ch;
                        if need_staging {
                            let sw = self.staging_w.max(cw);
                            let sh = self.staging_h.max(ch);
                            let sd = D3D11_TEXTURE2D_DESC {
                                Width: sw,
                                Height: sh,
                                MipLevels: 1,
                                ArraySize: 1,
                                Format: desc.Format,
                                SampleDesc: DXGI_SAMPLE_DESC {
                                    Count: 1,
                                    Quality: 0,
                                },
                                Usage: D3D11_USAGE_STAGING,
                                BindFlags: 0,
                                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                                MiscFlags: 0,
                            };
                            let mut st_opt = None;
                            self.device
                                .CreateTexture2D(&sd, None, Some(&mut st_opt))
                                .map_err(|_| DxgiErr::Other)?;
                            self.staging = st_opt;
                            self.staging_w = sw;
                            self.staging_h = sh;
                        }

                        let st = self.staging.as_ref().ok_or(DxgiErr::Other)?;
                        let src_box = D3D11_BOX {
                            left: rx,
                            top: ry,
                            front: 0,
                            right: rx + cw,
                            bottom: ry + ch,
                            back: 1,
                        };
                        self.context
                            .CopySubresourceRegion(st, 0, 0, 0, 0, &tex, 0, Some(&src_box));

                        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                        self.context
                            .Map(st, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                            .map_err(|_| DxgiErr::Other)?;

                        let pitch = mapped.RowPitch as usize;
                        let cw_us = cw as usize;
                        let ch_us = ch as usize;
                        let mut out = vec![0u8; cw_us * ch_us * 4];
                        let src_ptr = mapped.pData as *const u8;
                        for row in 0..ch_us {
                            let src =
                                std::slice::from_raw_parts(src_ptr.add(row * pitch), cw_us * 4);
                            let dst = &mut out[row * cw_us * 4..(row + 1) * cw_us * 4];
                            dst.copy_from_slice(src);
                        }
                        self.context.Unmap(st, 0);

                        for px in out.as_chunks_mut::<4>().0 {
                            px[3] = 255;
                        }
                        Ok(CapturedImage {
                            width: cw as i32,
                            height: ch as i32,
                            bgra: out,
                        })
                    })();
                    let _ = self.dupl.ReleaseFrame();
                    result
                }
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => Err(DxgiErr::WaitTimeout),
                Err(e) if e.code() == DXGI_ERROR_ACCESS_LOST => Err(DxgiErr::AccessLost),
                Err(_) => Err(DxgiErr::Other),
            }
        }
    }
}

/// Hybrid capturer: tries regional DXGI Desktop Duplication first (when Auto/Dxgi), falls back to GDI on HDR/loss/error.
pub struct ScreenCapturer {
    dxgi: Option<DxgiCapturer>,
    last_backend: &'static str,
    retry_after: Option<Instant>,
}

impl ScreenCapturer {
    pub fn new() -> Self {
        Self {
            dxgi: None,
            last_backend: "GDI (BitBlt)",
            retry_after: None,
        }
    }

    pub fn backend_name(&self) -> &'static str {
        self.last_backend
    }

    #[allow(clippy::too_many_arguments)]
    pub fn capture(
        &mut self,
        mode: CaptureMode,
        mon_left: i32,
        mon_top: i32,
        mon_w: i32,
        mon_h: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        allow_unchanged: bool,
    ) -> CaptureOutcome {
        if mode != CaptureMode::Gdi {
            let can_init = self
                .retry_after
                .map(|t| Instant::now() >= t)
                .unwrap_or(true);
            let need_new = self
                .dxgi
                .as_ref()
                .map(|d| !d.matches_monitor(mon_left, mon_top, mon_w, mon_h))
                .unwrap_or(true);
            if need_new && can_init {
                self.dxgi = DxgiCapturer::try_new(mon_left, mon_top);
                if self.dxgi.is_none() {
                    self.retry_after = Some(Instant::now() + std::time::Duration::from_secs(15));
                }
            }
            if let Some(d) = self.dxgi.as_mut() {
                match d.capture_region(x, y, w, h) {
                    Ok(img) => {
                        self.last_backend = "DXGI (GPU Bölgesel)";
                        return CaptureOutcome::Image(img);
                    }
                    Err(DxgiErr::WaitTimeout) if allow_unchanged => {
                        self.last_backend = "DXGI (GPU Bölgesel)";
                        return CaptureOutcome::Unchanged;
                    }
                    Err(DxgiErr::UnsupportedFormat) => {
                        self.dxgi = None;
                        self.last_backend = "GDI (HDR Uyumlu)";
                        self.retry_after =
                            Some(Instant::now() + std::time::Duration::from_secs(60));
                    }
                    Err(DxgiErr::AccessLost) => {
                        self.dxgi = None;
                        self.retry_after = Some(Instant::now() + std::time::Duration::from_secs(5));
                    }
                    Err(DxgiErr::WaitTimeout | DxgiErr::Other) => {}
                }
            }
        }
        if self.last_backend != "GDI (HDR Uyumlu)" {
            self.last_backend = "GDI (BitBlt)";
        }
        match capture_rect(x, y, w, h) {
            Some(img) => CaptureOutcome::Image(img),
            None => CaptureOutcome::Failed,
        }
    }
}

/// Captures a screen rectangle using standard GDI BitBlt (respects WDA_EXCLUDEFROMCAPTURE).
pub fn capture_rect(x: i32, y: i32, width: i32, height: i32) -> Option<CapturedImage> {
    if width <= 4 || height <= 4 {
        return None;
    }
    unsafe {
        let hdc_screen = GetDC(HWND::default());
        if hdc_screen.is_invalid() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, width, height);
        if hdc_mem.is_invalid() || hbm.is_invalid() {
            if !hbm.is_invalid() {
                let _ = DeleteObject(hbm);
            }
            if !hdc_mem.is_invalid() {
                let _ = DeleteDC(hdc_mem);
            }
            ReleaseDC(HWND::default(), hdc_screen);
            return None;
        }

        let old = SelectObject(hdc_mem, hbm);
        let ok = BitBlt(hdc_mem, 0, 0, width, height, hdc_screen, x, y, SRCCOPY).is_ok();

        let mut bgra = vec![0u8; (width as usize) * (height as usize) * 4];
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = width;
        bi.bmiHeader.biHeight = -height; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB.0;

        let got = if ok {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                height as u32,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(HWND::default(), hdc_screen);

        if got == 0 {
            return None;
        }
        for px in bgra.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        Some(CapturedImage {
            width,
            height,
            bgra,
        })
    }
}

/// Computes a fast 24x10 bright-pixel signature + total bright pixel count (<0.5 ms).
pub fn compute_bright_signature(img: &CapturedImage) -> (Vec<u8>, usize) {
    const COLS: usize = 24;
    const ROWS: usize = 10;
    let mut sig = vec![0u8; COLS * ROWS];
    let mut bright = 0usize;
    let w = img.width as usize;
    let h = img.height as usize;
    let cell_w = (w / COLS).max(1);
    let cell_h = (h / ROWS).max(1);

    for y in (0..h).step_by(2) {
        let cy = (y / cell_h).min(ROWS - 1);
        let row = y * w * 4;
        for x in (0..w).step_by(2) {
            let i = row + x * 4;
            let max_c = img.bgra[i].max(img.bgra[i + 1]).max(img.bgra[i + 2]);
            if max_c >= 180 {
                bright += 1;
                let cx = (x / cell_w).min(COLS - 1);
                let si = cy * COLS + cx;
                sig[si] = sig[si].saturating_add(1);
            }
        }
    }
    (sig, bright)
}

pub fn signature_diff(a: &[u8], b: &[u8]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 1.0;
    }
    let mut diff = 0u64;
    let mut sum = 1u64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff += x.abs_diff(y) as u64;
        sum += x.max(y) as u64;
    }
    diff as f64 / sum as f64
}

/// Checks if a dark semi-transparent HUD card exists (blocks 3D world billboards in TopLeft/Feed).
pub fn has_dark_hud_box(img: &CapturedImage) -> bool {
    let w = img.width as usize;
    let h = img.height as usize;
    let mut dark_samples = 0usize;
    let mut total_samples = 0usize;
    for y in (0..h).step_by(4) {
        let row = y * w * 4;
        for x in (0..w).step_by(4) {
            let i = row + x * 4;
            let lum = (img.bgra[i + 2] as u32 * 30
                + img.bgra[i + 1] as u32 * 59
                + img.bgra[i] as u32 * 11)
                / 100;
            if lum <= 45 {
                dark_samples += 1;
            }
            total_samples += 1;
        }
    }
    if total_samples == 0 {
        return false;
    }
    (dark_samples as f64 / total_samples as f64) >= 0.14
}

/// Smooth anti-aliased color-isolation filter for bright/cluttered game scenes (daylight, explosions, headlights).
/// Preserves bright white text AND vivid GTA/game subtitle colors (yellow/cyan/blue/red/green) with smooth edges
/// while attenuating noisy mid-tone scenery pixels toward black.
pub fn apply_subtitle_color_isolation(img: &CapturedImage) -> CapturedImage {
    let mut out = img.bgra.clone();
    for px in out.as_chunks_mut::<4>().0 {
        let b = px[0] as i32;
        let g = px[1] as i32;
        let r = px[2] as i32;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let sat = max_c - min_c;

        // Bright neutral white text OR bright saturated objective/speaker text
        let is_white_text = max_c >= 175 && sat <= 70;
        let is_vivid_text = max_c >= 185 && sat >= 60 && (r >= 170 || g >= 170 || b >= 180);
        let v = if is_white_text {
            (((max_c - 120) * 255) / 135).clamp(0, 255) as u8
        } else if is_vivid_text {
            (((max_c - 110) * 255) / 145).clamp(0, 255) as u8
        } else if max_c >= 150 && sat <= 55 {
            // Soft anti-aliased halo preservation around white letters
            (((max_c - 135) * 140) / 40).clamp(0, 140) as u8
        } else {
            0u8
        };
        px[0] = v;
        px[1] = v;
        px[2] = v;
        px[3] = 255;
    }
    CapturedImage {
        width: img.width,
        height: img.height,
        bgra: out,
    }
}

/// Smooth anti-aliased contrast stretch (preserves letter edges for WinRT OCR).
pub fn apply_smooth_contrast(img: &CapturedImage) -> CapturedImage {
    let mut out = img.bgra.clone();
    for px in out.as_chunks_mut::<4>().0 {
        let max_c = px[0].max(px[1]).max(px[2]) as i32;
        let v = if max_c <= 60 {
            0u8
        } else if max_c >= 220 {
            255u8
        } else {
            (((max_c - 60) * 255) / 160) as u8
        };
        px[0] = v;
        px[1] = v;
        px[2] = v;
        px[3] = 255;
    }
    CapturedImage {
        width: img.width,
        height: img.height,
        bgra: out,
    }
}

/// Fast bilinear upscale for small-font zones (Phone/Chat/TopLeft/Feed).
pub fn upscale_bilinear(img: &CapturedImage, scale: f64) -> CapturedImage {
    let nw = ((img.width as f64) * scale).round().max(1.0) as usize;
    let nh = ((img.height as f64) * scale).round().max(1.0) as usize;
    let sw = img.width as usize;
    let sh = img.height as usize;
    let mut out = vec![0u8; nw * nh * 4];

    for y in 0..nh {
        let sy = (y as f64) * (sh as f64 - 1.0) / (nh.max(2) as f64 - 1.0);
        let y0 = (sy.floor() as usize).min(sh - 1);
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - y0 as f64;
        for x in 0..nw {
            let sx = (x as f64) * (sw as f64 - 1.0) / (nw.max(2) as f64 - 1.0);
            let x0 = (sx.floor() as usize).min(sw - 1);
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - x0 as f64;

            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;
            let dst = (y * nw + x) * 4;
            for c in 0..3 {
                let top = img.bgra[i00 + c] as f64 * (1.0 - fx) + img.bgra[i10 + c] as f64 * fx;
                let bot = img.bgra[i01 + c] as f64 * (1.0 - fx) + img.bgra[i11 + c] as f64 * fx;
                out[dst + c] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
            }
            out[dst + 3] = 255;
        }
    }
    CapturedImage {
        width: nw as i32,
        height: nh as i32,
        bgra: out,
    }
}

/// Lists all installed Windows WinRT OCR recognizer language tags (e.g. `en-US`, `ja`, `de`, `ru`).
pub fn available_ocr_languages() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(langs) = OcrEngine::AvailableRecognizerLanguages() {
        for i in 0..langs.Size().unwrap_or(0) {
            if let Ok(l) = langs.GetAt(i) {
                if let Ok(tag) = l.LanguageTag() {
                    let s = tag.to_string();
                    if !s.is_empty() {
                        out.push(s);
                    }
                }
            }
        }
    }
    out
}

pub struct WinRtOcr {
    engine: OcrEngine,
    pub lang_tag: String,
    pub is_english: bool,
    pub last_ms: u128,
}

impl WinRtOcr {
    pub fn new() -> Result<Self, String> {
        Self::new_for_language("en-US")
    }

    pub fn new_for_language(preferred_tag: &str) -> Result<Self, String> {
        let pref = preferred_tag.trim();
        let pref_lower = pref.to_lowercase();
        let langs = OcrEngine::AvailableRecognizerLanguages().map_err(|e| e.to_string())?;
        let mut exact: Option<Language> = None;
        let mut prefix_match: Option<Language> = None;
        let mut en_us: Option<Language> = None;
        let mut any_en: Option<Language> = None;

        for i in 0..langs.Size().unwrap_or(0) {
            if let Ok(l) = langs.GetAt(i) {
                let tag = l.LanguageTag().unwrap_or_default().to_string();
                let tl = tag.to_lowercase();
                if !pref_lower.is_empty() && pref_lower != "auto" {
                    if tl == pref_lower {
                        exact = Some(l.clone());
                    } else if prefix_match.is_none()
                        && (tl.starts_with(&pref_lower) || pref_lower.starts_with(&tl))
                    {
                        prefix_match = Some(l.clone());
                    }
                }
                if tl == "en-us" {
                    en_us = Some(l.clone());
                } else if any_en.is_none() && tl.starts_with("en") {
                    any_en = Some(l);
                }
            }
        }

        let chosen = exact.or(prefix_match).or(en_us).or(any_en);
        let engine = if let Some(lang) = chosen {
            OcrEngine::TryCreateFromLanguage(&lang).map_err(|e| e.to_string())?
        } else {
            OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| e.to_string())?
        };
        let lang_tag = engine
            .RecognizerLanguage()
            .and_then(|l| l.LanguageTag())
            .map(|h| h.to_string())
            .unwrap_or_else(|_| "unknown".into());
        let is_english = lang_tag.to_lowercase().starts_with("en");
        Ok(Self {
            engine,
            lang_tag,
            is_english,
            last_ms: 0,
        })
    }

    pub fn switch_language(&mut self, preferred_tag: &str) -> bool {
        if let Ok(fresh) = Self::new_for_language(preferred_tag) {
            *self = fresh;
            true
        } else {
            false
        }
    }

    pub fn source_iso_code(&self) -> String {
        self.lang_tag
            .split('-')
            .next()
            .unwrap_or("en")
            .to_lowercase()
    }

    pub fn recognize(
        &mut self,
        img: &CapturedImage,
        keep_lines: bool,
        upscale: bool,
        high_contrast: bool,
    ) -> Result<String, String> {
        self.recognize_ex(img, keep_lines, upscale, high_contrast, false)
    }

    pub fn recognize_ex(
        &mut self,
        img: &CapturedImage,
        keep_lines: bool,
        upscale: bool,
        high_contrast: bool,
        color_isolate: bool,
    ) -> Result<String, String> {
        let t0 = Instant::now();
        let up_buf;
        let iso_buf;
        let hc_buf;
        let mut work = img;
        if upscale {
            up_buf = upscale_bilinear(work, 1.85);
            work = &up_buf;
        }
        if color_isolate {
            iso_buf = apply_subtitle_color_isolation(work);
            work = &iso_buf;
        } else if high_contrast {
            hc_buf = apply_smooth_contrast(work);
            work = &hc_buf;
        }

        let writer = DataWriter::new().map_err(|e| e.to_string())?;
        writer.WriteBytes(&work.bgra).map_err(|e| e.to_string())?;
        let ibuf = writer.DetachBuffer().map_err(|e| e.to_string())?;
        let sbmp = SoftwareBitmap::CreateCopyFromBuffer(
            &ibuf,
            BitmapPixelFormat::Bgra8,
            work.width,
            work.height,
        )
        .map_err(|e| e.to_string())?;

        let op = self
            .engine
            .RecognizeAsync(&sbmp)
            .map_err(|e| e.to_string())?;
        let res = op.get().map_err(|e| e.to_string())?;
        let _ = sbmp.Close();
        self.last_ms = t0.elapsed().as_millis();

        if keep_lines {
            let lines = res.Lines().map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            for i in 0..lines.Size().unwrap_or(0) {
                if let Ok(line) = lines.GetAt(i) {
                    if let Ok(t) = line.Text() {
                        let s = t.to_string();
                        if !s.trim().is_empty() {
                            out.push(s.trim().to_string());
                        }
                    }
                }
            }
            Ok(out.join("\n"))
        } else {
            Ok(res.Text().map_err(|e| e.to_string())?.to_string())
        }
    }

    /// Decodes a PNG/JPG image file via WinRT `BitmapDecoder` and runs OCR for `--bench-ocr`.
    pub fn recognize_png_file(&mut self, path: &std::path::Path) -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let stream = InMemoryRandomAccessStream::new().map_err(|e| e.to_string())?;
        let out_stream = stream.GetOutputStreamAt(0).map_err(|e| e.to_string())?;
        let writer = DataWriter::CreateDataWriter(&out_stream).map_err(|e| e.to_string())?;
        writer.WriteBytes(&bytes).map_err(|e| e.to_string())?;
        let _ = writer
            .StoreAsync()
            .map_err(|e| e.to_string())?
            .get()
            .map_err(|e| e.to_string())?;
        let _ = writer
            .FlushAsync()
            .map_err(|e| e.to_string())?
            .get()
            .map_err(|e| e.to_string())?;
        let _ = writer.DetachStream();
        stream.Seek(0).map_err(|e| e.to_string())?;

        let decoder = BitmapDecoder::CreateAsync(&stream)
            .map_err(|e| e.to_string())?
            .get()
            .map_err(|e| e.to_string())?;
        let sbmp = decoder
            .GetSoftwareBitmapAsync()
            .map_err(|e| e.to_string())?
            .get()
            .map_err(|e| e.to_string())?;
        let res = self
            .engine
            .RecognizeAsync(&sbmp)
            .map_err(|e| e.to_string())?
            .get()
            .map_err(|e| e.to_string())?;
        let _ = sbmp.Close();
        Ok(res.Text().map_err(|e| e.to_string())?.to_string())
    }
}
