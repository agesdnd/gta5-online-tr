use std::time::Instant;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindowTextW, IsWindowVisible,
    SM_CXSCREEN, SM_CYSCREEN,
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

/// Checks foreground window title ONLY (exact GTA 5 match, never calls OpenProcess - 100% BattlEye safe).
pub fn is_gta_foreground() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return false;
        }
        is_gta_title(&window_title(hwnd))
    }
}

/// Checks if any visible top-level window is GTA 5 (exact title match - ignores browser tabs/folders).
pub fn is_gta_window_open() -> bool {
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd).as_bool() && is_gta_title(&window_title(hwnd)) {
            *(lparam.0 as *mut bool) = true;
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found = false;
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut found as *mut bool as isize));
    }
    found
}

fn is_gta_title(title: &str) -> bool {
    let t = title.trim();
    t.eq_ignore_ascii_case("Grand Theft Auto V")
        || t.eq_ignore_ascii_case("Grand Theft Auto V Enhanced")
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
        // Force alpha = 255 for WinRT SoftwareBitmap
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
    // At least 14% dark pixels indicates a GTA HUD card/box is likely visible
    (dark_samples as f64 / total_samples as f64) >= 0.14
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

pub struct WinRtOcr {
    engine: OcrEngine,
    pub lang_tag: String,
    pub is_english: bool,
    pub last_ms: u128,
}

impl WinRtOcr {
    pub fn new() -> Result<Self, String> {
        let langs = OcrEngine::AvailableRecognizerLanguages().map_err(|e| e.to_string())?;
        let mut chosen: Option<Language> = None;
        for i in 0..langs.Size().unwrap_or(0) {
            if let Ok(l) = langs.GetAt(i) {
                let tag = l.LanguageTag().unwrap_or_default().to_string();
                if tag.eq_ignore_ascii_case("en-US") {
                    chosen = Some(l);
                    break;
                }
                if chosen.is_none() && tag.to_lowercase().starts_with("en") {
                    chosen = Some(l);
                }
            }
        }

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

    pub fn recognize(
        &mut self,
        img: &CapturedImage,
        keep_lines: bool,
        upscale: bool,
        high_contrast: bool,
    ) -> Result<String, String> {
        let t0 = Instant::now();
        let up_buf;
        let hc_buf;
        let mut work = img;
        if upscale {
            up_buf = upscale_bilinear(work, 1.85);
            work = &up_buf;
        }
        if high_contrast {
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
}
