//! Native fast screen/window capture:
//! - Primary: GDI `BitBlt` / `PrintWindow` (2–8ms for standard desktop apps, zero disk I/O)
//! - Fallback: Cached Windows Graphics Capture (WGC) for DX12 / Vulkan / GPU-accelerated windows
//! Returns an in-memory BGRA `RawFrame` with optional region cropping.

use serde_json::{json, Value};

#[derive(Debug, Clone, Copy)]
pub struct CropRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone)]
pub struct RawFrame {
    pub width: u32,
    pub height: u32,
    /// Absolute virtual-screen X coordinate of pixel (0, 0) in `data`.
    pub origin_x: i32,
    /// Absolute virtual-screen Y coordinate of pixel (0, 0) in `data`.
    pub origin_y: i32,
    pub method: &'static str,
    /// Tightly packed BGRA8 pixels (`width * height * 4` bytes).
    pub data: Vec<u8>,
}

const SIG_GRID_X: usize = 64;
const SIG_GRID_Y: usize = 36;
const SIG_GRID_LEN: usize = SIG_GRID_X * SIG_GRID_Y;

/// Compact 64x36 sampled region signature for ~1–3ms change verification (zero OCR overhead, zero heap alloc).
#[derive(Debug, Clone)]
pub struct RegionSignature {
    pub hash: u64,
    pub mean_luma: f32,
    pub capture_ms: u64,
    pub hash_ms: u64,
    sample_len: usize,
    samples: [u8; SIG_GRID_LEN],
}

impl RegionSignature {
    /// Returns `(changed, diff_pct)` comparing two signatures of the same region.
    pub fn diff(&self, other: &RegionSignature) -> (bool, f32) {
        if self.sample_len != other.sample_len || self.sample_len == 0 {
            let changed = self.hash != other.hash;
            return (changed, if changed { 100.0 } else { 0.0 });
        }
        if self.hash == other.hash {
            return (false, 0.0);
        }
        let mut changed_pts = 0usize;
        for (a, b) in self.samples[..self.sample_len]
            .iter()
            .zip(other.samples[..other.sample_len].iter())
        {
            if (*a as i32 - *b as i32).abs() > 6 {
                changed_pts += 1;
            }
        }
        let diff_pct = (changed_pts as f32 * 100.0) / (self.sample_len as f32);
        let mean_delta = (self.mean_luma - other.mean_luma).abs();
        let changed = changed_pts > 0 || mean_delta > 0.5;
        (changed, (diff_pct * 100.0).round() / 100.0)
    }
}

#[cfg(windows)]
fn capture_gdi_thumbnail_64x36(
    hwnd_raw: isize,
    crop: Option<CropRect>,
) -> Option<[u8; SIG_GRID_LEN * 4]> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
        ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, COLORONCOLOR, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, GetWindowRect, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };

    unsafe {
        let (base_x, base_y, full_w, full_h) = if hwnd_raw != 0 {
            let mut r = RECT::default();
            if GetWindowRect(HWND(hwnd_raw as *mut core::ffi::c_void), &mut r).is_err() {
                return None;
            }
            (r.left, r.top, r.right - r.left, r.bottom - r.top)
        } else {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        let (cx, cy, w, h) = clamp_crop(full_w, full_h, crop).ok()?;
        let src_dc = GetDC(HWND(std::ptr::null_mut()));
        if src_dc.0.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(src_dc);
        if mem_dc.0.is_null() {
            let _ = ReleaseDC(HWND(std::ptr::null_mut()), src_dc);
            return None;
        }
        let bmp = CreateCompatibleBitmap(src_dc, SIG_GRID_X as i32, SIG_GRID_Y as i32);
        if bmp.0.is_null() {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(HWND(std::ptr::null_mut()), src_dc);
            return None;
        }
        let old_obj = SelectObject(mem_dc, bmp);
        let _ = SetStretchBltMode(mem_dc, COLORONCOLOR);
        let ok = StretchBlt(
            mem_dc,
            0,
            0,
            SIG_GRID_X as i32,
            SIG_GRID_Y as i32,
            src_dc,
            base_x + cx,
            base_y + cy,
            w,
            h,
            SRCCOPY,
        )
        .as_bool();

        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIG_GRID_X as i32,
                biHeight: -(SIG_GRID_Y as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [Default::default()],
        };
        let mut buf = [0u8; SIG_GRID_LEN * 4];
        let lines = if ok {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                SIG_GRID_Y as u32,
                Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        let _ = SelectObject(mem_dc, old_obj);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(HWND(std::ptr::null_mut()), src_dc);

        if ok && lines > 0 {
            Some(buf)
        } else {
            None
        }
    }
}

#[cfg(windows)]
pub fn hash_window_region(hwnd_raw: isize, crop: Option<CropRect>) -> Option<RegionSignature> {
    let cap_t0 = std::time::Instant::now();
    if let Some(thumb) = capture_gdi_thumbnail_64x36(hwnd_raw, crop) {
        let capture_ms = cap_t0.elapsed().as_millis() as u64;
        let hash_t0 = std::time::Instant::now();
        let mut hash: u64 = 0xcbf29ce484222325;
        let mut sum_luma: u64 = 0;
        let mut samples = [0u8; SIG_GRID_LEN];
        for i in 0..SIG_GRID_LEN {
            let off = i * 4;
            let b = thumb[off] as u32;
            let g = thumb[off + 1] as u32;
            let r = thumb[off + 2] as u32;
            let luma = ((r * 299 + g * 587 + b * 114) / 1000) as u8;
            sum_luma += luma as u64;
            samples[i] = luma;
            hash ^= (luma >> 2) as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        let hash_ms = hash_t0.elapsed().as_millis() as u64;
        return Some(RegionSignature {
            hash,
            mean_luma: sum_luma as f32 / SIG_GRID_LEN as f32,
            capture_ms,
            hash_ms,
            sample_len: SIG_GRID_LEN,
            samples,
        });
    }

    let frame = capture_gdi_bgra(hwnd_raw, crop, false).ok()?;
    let capture_ms = cap_t0.elapsed().as_millis() as u64;
    if frame.width == 0 || frame.height == 0 {
        return None;
    }
    let hash_t0 = std::time::Instant::now();
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut sum_luma: u64 = 0;
    let mut samples = [0u8; SIG_GRID_LEN];
    let mut sample_len = 0usize;

    for gy in 0..SIG_GRID_Y {
        let py = (gy * h) / SIG_GRID_Y;
        for gx in 0..SIG_GRID_X {
            let px = (gx * w) / SIG_GRID_X;
            let off = (py * w + px) * 4;
            if off + 2 < frame.data.len() {
                let b = frame.data[off] as u32;
                let g = frame.data[off + 1] as u32;
                let r = frame.data[off + 2] as u32;
                let luma = ((r * 299 + g * 587 + b * 114) / 1000) as u8;
                sum_luma += luma as u64;
                samples[sample_len] = luma;
                sample_len += 1;
                hash ^= (luma >> 2) as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
        }
    }
    if sample_len == 0 {
        return None;
    }
    let hash_ms = hash_t0.elapsed().as_millis() as u64;
    Some(RegionSignature {
        hash,
        mean_luma: sum_luma as f32 / sample_len as f32,
        capture_ms,
        hash_ms,
        sample_len,
        samples,
    })
}

#[cfg(not(windows))]
pub fn hash_window_region(_hwnd_raw: isize, _crop: Option<CropRect>) -> Option<RegionSignature> {
    None
}

#[cfg(windows)]
fn is_frame_nearly_black(data: &[u8], width: u32, height: u32) -> bool {
    let total_pixels = (width as usize) * (height as usize);
    if total_pixels == 0 || data.len() < 4 {
        return true;
    }
    let step = (total_pixels / 256).max(1);
    let mut sum_luma = 0u64;
    let mut sampled = 0u64;
    let mut i = 0usize;
    while i < total_pixels {
        let off = i * 4;
        if off + 2 < data.len() {
            let b = data[off] as u64;
            let g = data[off + 1] as u64;
            let r = data[off + 2] as u64;
            sum_luma += (r + g + b) / 3;
            sampled += 1;
        }
        i += step;
    }
    sampled == 0 || (sum_luma / sampled) <= 2
}

#[cfg(windows)]
fn write_bgra_bmp(path: &std::path::Path, width: u32, height: u32, row_pitch: usize, data: &[u8]) -> Result<(), String> {
    let pixel_bytes = (width as usize) * (height as usize) * 4;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size);

    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());

    // Negative height = top-down BGRA
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(-(height as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    let stride = (width as usize) * 4;
    for y in 0..(height as usize) {
        let start = y * row_pitch;
        let end = start + stride;
        if end <= data.len() {
            out.extend_from_slice(&data[start..end]);
        } else {
            out.resize(out.len() + stride, 0);
        }
    }
    std::fs::write(path, out).map_err(|e| e.to_string())
}

#[cfg(windows)]
fn clamp_crop(full_w: i32, full_h: i32, crop: Option<CropRect>) -> Result<(i32, i32, i32, i32), String> {
    if full_w <= 0 || full_h <= 0 {
        return Err("Capture target has zero dimensions".into());
    }
    match crop {
        None => Ok((0, 0, full_w, full_h)),
        Some(c) => {
            let x = c.x.clamp(0, full_w - 1);
            let y = c.y.clamp(0, full_h - 1);
            let w = c.width.max(1).min(full_w - x);
            let h = c.height.max(1).min(full_h - y);
            Ok((x, y, w, h))
        }
    }
}

#[cfg(windows)]
fn capture_gdi_bgra(hwnd_raw: isize, crop: Option<CropRect>, use_print_window: bool) -> Result<RawFrame, String> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, GetWindowRect, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };

    #[link(name = "user32")]
    extern "system" {
        fn PrintWindow(hwnd: isize, hdc_blt: isize, flags: u32) -> i32;
    }

    unsafe {
        let (base_x, base_y, full_w, full_h) = if hwnd_raw != 0 {
            let mut r = RECT::default();
            if GetWindowRect(HWND(hwnd_raw as *mut core::ffi::c_void), &mut r).is_err() {
                return Err("GetWindowRect failed".into());
            }
            (r.left, r.top, r.right - r.left, r.bottom - r.top)
        } else {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            (vx, vy, vw, vh)
        };

        let (cx, cy, w, h) = clamp_crop(full_w, full_h, crop)?;
        let origin_x = base_x + cx;
        let origin_y = base_y + cy;

        let src_dc = GetDC(HWND(std::ptr::null_mut()));
        if src_dc.0.is_null() {
            return Err("GetDC(screen) failed".into());
        }
        let mem_dc = CreateCompatibleDC(src_dc);
        if mem_dc.0.is_null() {
            let _ = ReleaseDC(HWND(std::ptr::null_mut()), src_dc);
            return Err("CreateCompatibleDC failed".into());
        }

        let (blit_w, blit_h) = if use_print_window && hwnd_raw != 0 {
            (full_w, full_h)
        } else {
            (w, h)
        };
        let bmp = CreateCompatibleBitmap(src_dc, blit_w, blit_h);
        if bmp.0.is_null() {
            let _ = DeleteDC(mem_dc);
            let _ = ReleaseDC(HWND(std::ptr::null_mut()), src_dc);
            return Err("CreateCompatibleBitmap failed".into());
        }
        let old_obj = SelectObject(mem_dc, bmp);

        let ok = if use_print_window && hwnd_raw != 0 {
            PrintWindow(hwnd_raw, mem_dc.0 as isize, 2) != 0
        } else {
            BitBlt(mem_dc, 0, 0, w, h, src_dc, origin_x, origin_y, SRCCOPY).is_ok()
        };

        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: blit_w,
                biHeight: -blit_h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [Default::default()],
        };

        let mut raw_buf = vec![0u8; (blit_w as usize) * (blit_h as usize) * 4];
        let lines = if ok {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                blit_h as u32,
                Some(raw_buf.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        let _ = SelectObject(mem_dc, old_obj);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(HWND(std::ptr::null_mut()), src_dc);

        if !ok || lines == 0 {
            return Err(if use_print_window {
                "PrintWindow failed".into()
            } else {
                "GDI BitBlt failed".into()
            });
        }

        let data = if use_print_window && hwnd_raw != 0 && (cx != 0 || cy != 0 || w != full_w || h != full_h) {
            let mut cropped = Vec::with_capacity((w as usize) * (h as usize) * 4);
            let full_stride = (full_w as usize) * 4;
            let row_bytes = (w as usize) * 4;
            for row in 0..(h as usize) {
                let start = ((cy as usize) + row) * full_stride + (cx as usize) * 4;
                cropped.extend_from_slice(&raw_buf[start..start + row_bytes]);
            }
            cropped
        } else {
            raw_buf
        };

        Ok(RawFrame {
            width: w as u32,
            height: h as u32,
            origin_x,
            origin_y,
            method: if use_print_window { "printwindow" } else { "gdi" },
            data,
        })
    }
}

#[cfg(windows)]
struct CachedD3d {
    d3d_device: windows::Win32::Graphics::Direct3D11::ID3D11Device,
    d3d_ctx: windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext,
    winrt_device: windows::Graphics::DirectX::Direct3D11::IDirect3DDevice,
}

#[cfg(windows)]
unsafe impl Send for CachedD3d {}

#[cfg(windows)]
fn d3d_cache() -> &'static std::sync::Mutex<Option<CachedD3d>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Option<CachedD3d>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(None))
}

#[cfg(windows)]
fn create_cached_d3d() -> Result<CachedD3d, String> {
    use windows::core::Interface;
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        D3D11_SDK_VERSION,
    };
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;

    unsafe {
        let mut d3d_device: Option<ID3D11Device> = None;
        let mut d3d_ctx: Option<ID3D11DeviceContext> = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d_device),
            None,
            Some(&mut d3d_ctx),
        )
        .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;
        let d3d_device = d3d_device.ok_or_else(|| "D3D11 device was null".to_string())?;
        let d3d_ctx = d3d_ctx.ok_or_else(|| "D3D11 context was null".to_string())?;

        let dxgi_device: IDXGIDevice = d3d_device
            .cast()
            .map_err(|e| format!("cast IDXGIDevice failed: {e}"))?;
        let inspectable = CreateDirect3D11DeviceFromDXGIDevice(&dxgi_device)
            .map_err(|e| format!("CreateDirect3D11DeviceFromDXGIDevice failed: {e}"))?;
        let winrt_device: IDirect3DDevice = inspectable
            .cast()
            .map_err(|e| format!("cast IDirect3DDevice failed: {e}"))?;

        Ok(CachedD3d {
            d3d_device,
            d3d_ctx,
            winrt_device,
        })
    }
}

#[cfg(windows)]
fn capture_wgc_bgra_with_device(
    cached: &CachedD3d,
    hwnd_raw: isize,
    crop: Option<CropRect>,
) -> Result<RawFrame, String> {
    use std::time::{Duration, Instant};
    use windows::core::Interface;
    use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem};
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Direct3D11::{
        ID3D11Texture2D, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
        D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    };
    use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

    unsafe {
        let mut wr = RECT::default();
        let _ = GetWindowRect(HWND(hwnd_raw as *mut core::ffi::c_void), &mut wr);

        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|e| format!("IGraphicsCaptureItemInterop factory failed: {e}"))?;
        let item: GraphicsCaptureItem = interop
            .CreateForWindow(HWND(hwnd_raw as *mut core::ffi::c_void))
            .map_err(|e| format!("CreateForWindow failed: {e}"))?;
        let size = item.Size().map_err(|e| format!("item.Size failed: {e}"))?;
        if size.Width <= 0 || size.Height <= 0 {
            return Err("Capture item has zero dimensions".into());
        }

        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &cached.winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            1,
            size,
        )
        .map_err(|e| format!("CreateFreeThreaded failed: {e}"))?;
        let session = frame_pool
            .CreateCaptureSession(&item)
            .map_err(|e| format!("CreateCaptureSession failed: {e}"))?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        session
            .StartCapture()
            .map_err(|e| format!("StartCapture failed: {e}"))?;

        let deadline = Instant::now() + Duration::from_millis(500);
        let frame = loop {
            if let Ok(f) = frame_pool.TryGetNextFrame() {
                break Some(f);
            }
            if Instant::now() >= deadline {
                break None;
            }
            std::thread::sleep(Duration::from_millis(4));
        };

        let result = if let Some(frame) = frame {
            let surface = frame
                .Surface()
                .map_err(|e| format!("frame.Surface failed: {e}"))?;
            let access: IDirect3DDxgiInterfaceAccess = surface
                .cast()
                .map_err(|e| format!("cast IDirect3DDxgiInterfaceAccess failed: {e}"))?;
            let tex: ID3D11Texture2D = access
                .GetInterface()
                .map_err(|e| format!("GetInterface ID3D11Texture2D failed: {e}"))?;

            let mut desc = D3D11_TEXTURE2D_DESC::default();
            tex.GetDesc(&mut desc);
            let width = desc.Width as i32;
            let height = desc.Height as i32;
            let mut staging_desc = desc;
            staging_desc.Usage = D3D11_USAGE_STAGING;
            staging_desc.BindFlags = 0;
            staging_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            staging_desc.MiscFlags = 0;

            let mut staging: Option<ID3D11Texture2D> = None;
            cached
                .d3d_device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging))
                .map_err(|e| format!("CreateTexture2D staging failed: {e}"))?;
            let staging = staging.ok_or_else(|| "Staging texture was null".to_string())?;
            cached.d3d_ctx.CopyResource(&staging, &tex);

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            cached
                .d3d_ctx
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| format!("Map staging texture failed: {e}"))?;

            let row_pitch = mapped.RowPitch as usize;
            let total_bytes = row_pitch * (height as usize);
            let bytes = std::slice::from_raw_parts(mapped.pData as *const u8, total_bytes);
            let (cx, cy, cw, ch) = clamp_crop(width, height, crop)?;
            let mut data = Vec::with_capacity((cw as usize) * (ch as usize) * 4);
            let row_bytes = (cw as usize) * 4;
            for row in 0..(ch as usize) {
                let start = ((cy as usize) + row) * row_pitch + (cx as usize) * 4;
                let end = start + row_bytes;
                if end <= bytes.len() {
                    data.extend_from_slice(&bytes[start..end]);
                } else {
                    data.resize(data.len() + row_bytes, 0);
                }
            }
            cached.d3d_ctx.Unmap(&staging, 0);

            Ok(RawFrame {
                width: cw as u32,
                height: ch as u32,
                origin_x: wr.left + cx,
                origin_y: wr.top + cy,
                method: "wgc",
                data,
            })
        } else {
            Err("Timed out waiting for WGC frame (500ms)".into())
        };

        let _ = session.Close();
        let _ = frame_pool.Close();
        result
    }
}

#[cfg(windows)]
pub fn capture_wgc_bgra(hwnd_raw: isize, crop: Option<CropRect>) -> Result<RawFrame, String> {
    use windows::Graphics::Capture::GraphicsCaptureSession;
    if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
        return Err("Windows Graphics Capture is not supported on this system".into());
    }
    if hwnd_raw == 0 {
        return Err("Valid hwnd is required for WGC capture".into());
    }
    let mut guard = d3d_cache().lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(create_cached_d3d()?);
    }
    match capture_wgc_bgra_with_device(guard.as_ref().unwrap(), hwnd_raw, crop) {
        Ok(frame) => Ok(frame),
        Err(_first_err) => {
            // Device-lost recovery: recreate D3D11 + WinRT device once and retry
            *guard = Some(create_cached_d3d()?);
            capture_wgc_bgra_with_device(guard.as_ref().unwrap(), hwnd_raw, crop)
        }
    }
}

/// Primary in-memory capture entry point:
/// GDI `BitBlt` (2–8ms) -> `PrintWindow(PW_RENDERFULLCONTENT)` -> cached WGC fallback.
#[cfg(windows)]
pub fn capture_region_bgra(hwnd_raw: isize, crop: Option<CropRect>) -> Result<RawFrame, String> {
    if let Ok(frame) = capture_gdi_bgra(hwnd_raw, crop, false) {
        if !is_frame_nearly_black(&frame.data, frame.width, frame.height) {
            return Ok(frame);
        }
    }
    if hwnd_raw != 0 {
        if let Ok(frame) = capture_gdi_bgra(hwnd_raw, crop, true) {
            if !is_frame_nearly_black(&frame.data, frame.width, frame.height) {
                return Ok(frame);
            }
        }
        return capture_wgc_bgra(hwnd_raw, crop);
    }
    Err("Failed to capture screen region".into())
}

#[cfg(not(windows))]
pub fn capture_region_bgra(_hwnd_raw: isize, _crop: Option<CropRect>) -> Result<RawFrame, String> {
    Err("Screen capture is only supported on Windows".into())
}

#[cfg(windows)]
pub fn capture_window_wgc(hwnd_raw: isize, out_path: Option<&str>) -> Result<Value, String> {
    use std::path::PathBuf;
    let frame = capture_wgc_bgra(hwnd_raw, None)?;
    let dest = out_path
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("asuna_wgc.bmp"));
    write_bgra_bmp(&dest, frame.width, frame.height, (frame.width as usize) * 4, &frame.data)?;
    Ok(json!({
        "path": dest.to_string_lossy(),
        "width": frame.width,
        "height": frame.height,
        "hwnd": hwnd_raw,
        "method": frame.method,
        "status": "saved"
    }))
}

#[cfg(not(windows))]
pub fn capture_window_wgc(_hwnd_raw: isize, _out_path: Option<&str>) -> Result<Value, String> {
    Err("WGC capture is only supported on Windows".into())
}
