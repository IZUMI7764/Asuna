//! Native Windows Graphics Capture (WGC) frame grabber for hardware-accelerated / DX12 / Vulkan windows.
//! Saves a 32-bit BGRA BMP frame (`%TEMP%\asuna_wgc.bmp` by default) with zero extra image crate deps.

use serde_json::{json, Value};

#[cfg(windows)]
fn write_bgra_bmp(path: &std::path::Path, width: u32, height: u32, row_pitch: usize, data: &[u8]) -> Result<(), String> {
    let pixel_bytes = (width as usize) * (height as usize) * 4;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size);

    // BMP file header (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());

    // DIB BITMAPINFOHEADER (40 bytes), negative height = top-down BGRA
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(-(height as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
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
pub fn capture_window_wgc(hwnd_raw: isize, out_path: Option<&str>) -> Result<Value, String> {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use windows::core::Interface;
    use windows::Graphics::Capture::{
        Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
    };
    use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
    use windows::Graphics::DirectX::DirectXPixelFormat;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
        D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
        D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::IDXGIDevice;
    use windows::Win32::System::WinRT::Direct3D11::{
        CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
    };
    use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;

    if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
        return Err("Windows Graphics Capture is not supported on this system".into());
    }
    if hwnd_raw == 0 {
        return Err("Valid hwnd is required for capture-window".into());
    }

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
            &winrt_device,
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

        let deadline = Instant::now() + Duration::from_millis(600);
        let frame = loop {
            if let Ok(f) = frame_pool.TryGetNextFrame() {
                break Some(f);
            }
            if Instant::now() >= deadline {
                break None;
            }
            std::thread::sleep(Duration::from_millis(16));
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
            let width = desc.Width;
            let height = desc.Height;
            let mut staging_desc = desc;
            staging_desc.Usage = D3D11_USAGE_STAGING;
            staging_desc.BindFlags = 0;
            staging_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            staging_desc.MiscFlags = 0;

            let mut staging: Option<ID3D11Texture2D> = None;
            d3d_device
                .CreateTexture2D(&staging_desc, None, Some(&mut staging))
                .map_err(|e| format!("CreateTexture2D staging failed: {e}"))?;
            let staging = staging.ok_or_else(|| "Staging texture was null".to_string())?;
            d3d_ctx.CopyResource(&staging, &tex);

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            d3d_ctx
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| format!("Map staging texture failed: {e}"))?;

            let row_pitch = mapped.RowPitch as usize;
            let total_bytes = row_pitch * (height as usize);
            let bytes = std::slice::from_raw_parts(mapped.pData as *const u8, total_bytes);
            let dest = out_path
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("asuna_wgc.bmp"));
            let write_res = write_bgra_bmp(&dest, width, height, row_pitch, bytes);
            d3d_ctx.Unmap(&staging, 0);
            write_res?;

            Ok(json!({
                "path": dest.to_string_lossy(),
                "width": width,
                "height": height,
                "hwnd": hwnd_raw,
                "method": "wgc",
                "status": "saved"
            }))
        } else {
            Err("Timed out waiting for WGC frame (600ms)".into())
        };

        let _ = session.Close();
        let _ = frame_pool.Close();
        result
    }
}

#[cfg(not(windows))]
pub fn capture_window_wgc(_hwnd_raw: isize, _out_path: Option<&str>) -> Result<Value, String> {
    Err("WGC capture is only supported on Windows".into())
}
