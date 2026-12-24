//! Native WinRT OCR (`Windows.Media.Ocr.OcrEngine`) operating directly on in-memory BGRA frames
//! from `wgc_capture::capture_region_bgra` — zero PowerShell spawn, zero disk BMP writes.

use crate::acp::wgc_capture::{capture_region_bgra, CropRect, RawFrame};
use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct OcrWordEntry {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub center_x: i32,
    pub center_y: i32,
}

#[derive(Debug, Clone)]
pub struct OcrLineEntry {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub center_x: i32,
    pub center_y: i32,
    pub words: Vec<OcrWordEntry>,
}

#[derive(Debug, Clone)]
pub struct OcrOutput {
    pub method: &'static str,
    pub width: u32,
    pub height: u32,
    pub lines: Vec<OcrLineEntry>,
}

#[derive(Debug, Clone, Copy)]
struct OcrDiagnostics {
    mean_luma: f32,
    upscale_factor: f32,
    pad_px: i32,
    raw_lines: usize,
    inverted: bool,
}

fn avg_luma_bgra(data: &[u8]) -> f32 {
    if data.len() < 4 {
        return 0.0;
    }
    let pixel_count = data.len() / 4;
    // Stride large frames so full-screen luma stays sub-millisecond.
    let stride = (pixel_count / 16_384).max(1);
    let mut sum = 0.0f64;
    let mut n = 0u64;
    let mut idx = 0usize;
    while idx < pixel_count {
        let base = idx * 4;
        let b = data[base] as f64;
        let g = data[base + 1] as f64;
        let r = data[base + 2] as f64;
        sum += 0.114 * b + 0.587 * g + 0.299 * r;
        n += 1;
        idx += stride;
    }
    if n == 0 {
        0.0
    } else {
        (sum / n as f64) as f32
    }
}

/// Upscale short crops and pad borders so WinRT `OcrEngine` recognizes thin or dark-mode strips reliably.
fn prep_crop_for_ocr(frame: &RawFrame, mean_luma: f32, invert: bool) -> (RawFrame, i32, f32) {
    let scale: usize = if frame.height < 220 { 2 } else { 1 };
    let pad: usize = 24;
    let bg_byte: u8 = if mean_luma < 90.0 {
        if invert { 239 } else { 16 }
    } else if invert {
        10
    } else {
        245
    };

    let src_w = frame.width as usize;
    let src_h = frame.height as usize;
    let out_w = src_w * scale + pad * 2;
    let out_h = src_h * scale + pad * 2;
    let mut out = vec![bg_byte; out_w * out_h * 4];
    for i in (3..out.len()).step_by(4) {
        out[i] = 255;
    }

    for y in 0..src_h {
        for x in 0..src_w {
            let src = (y * src_w + x) * 4;
            let mut b = frame.data[src];
            let mut g = frame.data[src + 1];
            let mut r = frame.data[src + 2];
            if invert {
                b = 255 - b;
                g = 255 - g;
                r = 255 - r;
            }
            for sy in 0..scale {
                for sx in 0..scale {
                    let dx = pad + x * scale + sx;
                    let dy = pad + y * scale + sy;
                    let dst = (dy * out_w + dx) * 4;
                    out[dst] = b;
                    out[dst + 1] = g;
                    out[dst + 2] = r;
                    out[dst + 3] = 255;
                }
            }
        }
    }

    let prepared = RawFrame {
        width: out_w as u32,
        height: out_h as u32,
        origin_x: 0,
        origin_y: 0,
        method: frame.method,
        data: out,
    };
    (prepared, pad as i32, scale as f32)
}

fn remap_ocr_coords(ocr: &mut OcrOutput, origin_x: i32, origin_y: i32, pad: i32, scale: f32) {
    let pad_f = pad as f32;
    let inv_scale = if scale > 0.0 { 1.0 / scale } else { 1.0 };
    for line in &mut ocr.lines {
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for w in &mut line.words {
            let rx = origin_x + ((w.x as f32 - pad_f) * inv_scale).round() as i32;
            let ry = origin_y + ((w.y as f32 - pad_f) * inv_scale).round() as i32;
            let rw = (w.width as f32 * inv_scale).round().max(1.0) as i32;
            let rh = (w.height as f32 * inv_scale).round().max(1.0) as i32;
            w.x = rx;
            w.y = ry;
            w.width = rw;
            w.height = rh;
            w.center_x = rx + rw / 2;
            w.center_y = ry + rh / 2;
            min_x = min_x.min(rx);
            min_y = min_y.min(ry);
            max_x = max_x.max(rx + rw);
            max_y = max_y.max(ry + rh);
        }
        if min_x <= max_x && min_y <= max_y {
            let lw = (max_x - min_x).max(1);
            let lh = (max_y - min_y).max(1);
            line.x = min_x;
            line.y = min_y;
            line.width = lw;
            line.height = lh;
            line.center_x = min_x + lw / 2;
            line.center_y = min_y + lh / 2;
        }
    }
}

fn run_ocr_smart(frame: RawFrame, is_crop: bool) -> Result<(OcrOutput, OcrDiagnostics), String> {
    let mean_luma = avg_luma_bgra(&frame.data);
    if !is_crop {
        let ocr = run_ocr_on_frame(frame)?;
        let diag = OcrDiagnostics {
            mean_luma,
            upscale_factor: 1.0,
            pad_px: 0,
            raw_lines: ocr.lines.len(),
            inverted: false,
        };
        return Ok((ocr, diag));
    }

    let orig_x = frame.origin_x;
    let orig_y = frame.origin_y;
    let orig_w = frame.width;
    let orig_h = frame.height;
    let orig_method = frame.method;

    let (prep, pad, scale) = prep_crop_for_ocr(&frame, mean_luma, false);
    let mut ocr = run_ocr_on_frame(prep)?;
    let mut inverted = false;

    if ocr.lines.is_empty() && mean_luma < 90.0 {
        let (prep_inv, pad_inv, scale_inv) = prep_crop_for_ocr(&frame, mean_luma, true);
        if let Ok(ocr_inv) = run_ocr_on_frame(prep_inv) {
            if !ocr_inv.lines.is_empty() {
                ocr = ocr_inv;
                inverted = true;
                remap_ocr_coords(&mut ocr, orig_x, orig_y, pad_inv, scale_inv);
                ocr.width = orig_w;
                ocr.height = orig_h;
                ocr.method = orig_method;
                let diag = OcrDiagnostics {
                    mean_luma,
                    upscale_factor: scale_inv,
                    pad_px: pad_inv,
                    raw_lines: ocr.lines.len(),
                    inverted,
                };
                return Ok((ocr, diag));
            }
        }
    }

    remap_ocr_coords(&mut ocr, orig_x, orig_y, pad, scale);
    ocr.width = orig_w;
    ocr.height = orig_h;
    ocr.method = orig_method;
    let diag = OcrDiagnostics {
        mean_luma,
        upscale_factor: scale,
        pad_px: pad,
        raw_lines: ocr.lines.len(),
        inverted,
    };
    Ok((ocr, diag))
}

#[cfg(windows)]
struct OcrWorkerReq {
    frame: RawFrame,
    deadline: std::time::Instant,
    reply: std::sync::mpsc::Sender<Result<OcrOutput, String>>,
}

#[cfg(windows)]
fn ocr_worker_tx() -> &'static std::sync::mpsc::Sender<OcrWorkerReq> {
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<OcrWorkerReq>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<OcrWorkerReq>();
        std::thread::Builder::new()
            .name("asuna-native-ocr".into())
            .spawn(move || {
                use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap};
                use windows::Media::Ocr::OcrEngine;
                use windows::Storage::Streams::DataWriter;
                use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                let mut cached_engine: Option<OcrEngine> =
                    OcrEngine::TryCreateFromUserProfileLanguages().ok();

                // Warm up WinRT language model once at worker startup off the critical path.
                if let Some(engine) = &cached_engine {
                    let warm_bytes = vec![255u8; 64 * 32 * 4];
                    if let Ok(writer) = DataWriter::new() {
                        if writer.WriteBytes(&warm_bytes).is_ok() {
                            if let Ok(buf) = writer.DetachBuffer() {
                                if let Ok(bmp) = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
                                    &buf,
                                    BitmapPixelFormat::Bgra8,
                                    64,
                                    32,
                                    BitmapAlphaMode::Ignore,
                                ) {
                                    if let Ok(op) = engine.RecognizeAsync(&bmp) {
                                        let _ = op.get();
                                    }
                                }
                            }
                        }
                    }
                }

                while let Ok(req) = rx.recv() {
                    if std::time::Instant::now() >= req.deadline {
                        let _ = req
                            .reply
                            .send(Err("screen-read OCR skipped: request deadline passed".into()));
                        continue;
                    }
                    if cached_engine.is_none() {
                        cached_engine = OcrEngine::TryCreateFromUserProfileLanguages().ok();
                    }
                    let res = match &cached_engine {
                        None => Err("WinRT OcrEngine unavailable for user profile languages".into()),
                        Some(engine) => (|| -> Result<OcrOutput, String> {
                            let f = &req.frame;
                            let writer =
                                DataWriter::new().map_err(|e| format!("DataWriter::new: {e}"))?;
                            writer
                                .WriteBytes(&f.data)
                                .map_err(|e| format!("WriteBytes: {e}"))?;
                            let buf = writer
                                .DetachBuffer()
                                .map_err(|e| format!("DetachBuffer: {e}"))?;
                            let bmp = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
                                &buf,
                                BitmapPixelFormat::Bgra8,
                                f.width as i32,
                                f.height as i32,
                                BitmapAlphaMode::Ignore,
                            )
                            .map_err(|e| format!("CreateCopyWithAlphaFromBuffer: {e}"))?;
                            let ocr = engine
                                .RecognizeAsync(&bmp)
                                .map_err(|e| format!("RecognizeAsync: {e}"))?
                                .get()
                                .map_err(|e| format!("RecognizeAsync.get: {e}"))?;

                            let raw_lines = ocr.Lines().map_err(|e| format!("ocr.Lines: {e}"))?;
                            let mut lines = Vec::new();
                            for line in raw_lines {
                                let line_text = line
                                    .Text()
                                    .map(|s| s.to_string())
                                    .unwrap_or_default();
                                let Ok(raw_words) = line.Words() else {
                                    continue;
                                };
                                let mut words = Vec::new();
                                let mut min_x = i32::MAX;
                                let mut min_y = i32::MAX;
                                let mut max_x = i32::MIN;
                                let mut max_y = i32::MIN;
                                for w in raw_words {
                                    let wt = w.Text().map(|s| s.to_string()).unwrap_or_default();
                                    let Ok(br) = w.BoundingRect() else {
                                        continue;
                                    };
                                    let wx = f.origin_x + br.X.round() as i32;
                                    let wy = f.origin_y + br.Y.round() as i32;
                                    let ww = br.Width.round().max(1.0) as i32;
                                    let wh = br.Height.round().max(1.0) as i32;
                                    min_x = min_x.min(wx);
                                    min_y = min_y.min(wy);
                                    max_x = max_x.max(wx + ww);
                                    max_y = max_y.max(wy + wh);
                                    words.push(OcrWordEntry {
                                        text: wt,
                                        x: wx,
                                        y: wy,
                                        width: ww,
                                        height: wh,
                                        center_x: wx + ww / 2,
                                        center_y: wy + wh / 2,
                                    });
                                }
                                if words.is_empty() {
                                    continue;
                                }
                                let lw = (max_x - min_x).max(1);
                                let lh = (max_y - min_y).max(1);
                                lines.push(OcrLineEntry {
                                    text: line_text,
                                    x: min_x,
                                    y: min_y,
                                    width: lw,
                                    height: lh,
                                    center_x: min_x + lw / 2,
                                    center_y: min_y + lh / 2,
                                    words,
                                });
                            }
                            Ok(OcrOutput {
                                method: f.method,
                                width: f.width,
                                height: f.height,
                                lines,
                            })
                        })(),
                    };
                    let _ = req.reply.send(res);
                }
            })
            .expect("spawn asuna-native-ocr worker");
        tx
    })
}

/// Trigger lazy initialization and warm-up of the WinRT OCR worker thread at daemon boot.
pub fn warm_up_ocr_worker() {
    #[cfg(windows)]
    {
        let _ = ocr_worker_tx();
    }
}

#[cfg(windows)]
pub fn run_ocr_on_frame(frame: RawFrame) -> Result<OcrOutput, String> {
    use std::time::{Duration, Instant};
    const OCR_TIMEOUT_MS: u64 = 5000;
    let deadline = Instant::now() + Duration::from_millis(OCR_TIMEOUT_MS);
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    ocr_worker_tx()
        .send(OcrWorkerReq {
            frame,
            deadline,
            reply: reply_tx,
        })
        .map_err(|_| "OCR worker thread unavailable".to_string())?;
    match reply_rx.recv_timeout(Duration::from_millis(OCR_TIMEOUT_MS)) {
        Ok(res) => res,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err("screen-read OCR timed out after 5000ms".into())
        }
        Err(_) => Err("OCR worker thread dropped reply".into()),
    }
}

#[cfg(not(windows))]
pub fn run_ocr_on_frame(_frame: RawFrame) -> Result<OcrOutput, String> {
    Err("WinRT OCR is only supported on Windows".into())
}

pub fn parse_region_json(v: &Value) -> Option<CropRect> {
    let obj = v.as_object()?;
    let x = obj.get("x").and_then(|n| n.as_i64()).unwrap_or(0) as i32;
    let y = obj.get("y").and_then(|n| n.as_i64()).unwrap_or(0) as i32;
    let width = obj.get("width").and_then(|n| n.as_i64())? as i32;
    let height = obj.get("height").and_then(|n| n.as_i64())? as i32;
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(CropRect {
        x,
        y,
        width,
        height,
    })
}

pub fn native_screen_read(
    hwnd: isize,
    crop: Option<CropRect>,
    limit: usize,
    contains: Option<&str>,
) -> Result<Value, String> {
    let frame = capture_region_bgra(hwnd, crop)?;
    let used_x = frame.origin_x;
    let used_y = frame.origin_y;
    let used_w = frame.width;
    let used_h = frame.height;
    let (ocr, diag) = run_ocr_smart(frame, crop.is_some())?;
    let filter = contains.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
    let cap = if limit == 0 { 100 } else { limit.min(500) };
    let mut elements = Vec::new();
    for line in &ocr.lines {
        if let Some(ref f) = filter {
            if !line.text.to_lowercase().contains(f) {
                continue;
            }
        }
        elements.push(json!({
            "text": line.text,
            "x": line.center_x,
            "y": line.center_y,
            "left": line.x,
            "top": line.y,
            "width": line.width,
            "height": line.height,
        }));
        if elements.len() >= cap {
            break;
        }
    }
    let mut out = json!({
        "engine": "native-rust",
        "captureMethod": ocr.method,
        "width": ocr.width,
        "height": ocr.height,
        "count": elements.len(),
        "elements": elements,
    });
    if crop.is_some() || elements.is_empty() {
        out["regionUsed"] = json!({ "x": used_x, "y": used_y, "width": used_w, "height": used_h });
        out["capturedWidth"] = json!(used_w);
        out["capturedHeight"] = json!(used_h);
        out["meanLuma"] = json!((diag.mean_luma * 10.0).round() / 10.0);
        out["upscaleFactor"] = json!(diag.upscale_factor);
        out["padPx"] = json!(diag.pad_px);
        out["rawLines"] = json!(diag.raw_lines);
        out["inverted"] = json!(diag.inverted);
        if let Some(req) = crop {
            out["regionRequested"] = json!({ "x": req.x, "y": req.y, "width": req.width, "height": req.height });
        }
    }
    Ok(out)
}

pub fn native_ocr_find(hwnd: isize, query: &str, crop: Option<CropRect>) -> Result<Value, String> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err("Query is required for ocr-find".into());
    }
    let frame = capture_region_bgra(hwnd, crop)?;
    let (ocr, _diag) = run_ocr_smart(frame, crop.is_some())?;
    let mut matches: Vec<Value> = Vec::new();

    // Word-level exact/substring matches first (most accurate click target)
    for line in &ocr.lines {
        for w in &line.words {
            let wt = w.text.to_lowercase();
            if wt == needle || wt.contains(&needle) {
                let score = if wt == needle { 100 } else { 80 };
                matches.push(json!({
                    "text": w.text,
                    "lineText": line.text,
                    "level": "word",
                    "score": score,
                    "x": w.center_x,
                    "y": w.center_y,
                    "left": w.x,
                    "top": w.y,
                    "width": w.width,
                    "height": w.height,
                }));
            }
        }
    }
    // Line-level matches for multi-word queries
    if matches.is_empty() || needle.contains(' ') {
        for line in &ocr.lines {
            let lt = line.text.to_lowercase();
            if lt.contains(&needle) {
                let score = if lt == needle { 95 } else { 70 };
                matches.push(json!({
                    "text": line.text,
                    "level": "line",
                    "score": score,
                    "x": line.center_x,
                    "y": line.center_y,
                    "left": line.x,
                    "top": line.y,
                    "width": line.width,
                    "height": line.height,
                }));
            }
        }
    }
    matches.sort_by(|a, b| {
        b["score"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["score"].as_i64().unwrap_or(0))
    });
    Ok(json!({
        "engine": "native-rust",
        "captureMethod": ocr.method,
        "query": query,
        "count": matches.len(),
        "matches": matches,
    }))
}

pub fn native_wait_text(
    hwnd: isize,
    query: &str,
    crop: Option<CropRect>,
    timeout_ms: u64,
) -> Result<Value, String> {
    use std::time::{Duration, Instant};
    let timeout = Duration::from_millis(timeout_ms.clamp(120, 30_000));
    let start = Instant::now();
    let mut attempts = 0u32;
    loop {
        attempts += 1;
        let found = native_ocr_find(hwnd, query, crop)?;
        if found["count"].as_u64().unwrap_or(0) > 0 {
            let mut out = found;
            out["found"] = json!(true);
            out["attempts"] = json!(attempts);
            out["waitedMs"] = json!(start.elapsed().as_millis() as u64);
            return Ok(out);
        }
        if start.elapsed() >= timeout {
            return Ok(json!({
                "engine": "native-rust",
                "query": query,
                "found": false,
                "count": 0,
                "matches": [],
                "attempts": attempts,
                "waitedMs": start.elapsed().as_millis() as u64,
            }));
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prep_crop_upscales_short_dark_frame_and_maps_coords_back() {
        let frame = RawFrame {
            width: 100,
            height: 80,
            origin_x: 500,
            origin_y: 100,
            method: "gdi",
            data: vec![20u8; 100 * 80 * 4],
        };
        let luma = avg_luma_bgra(&frame.data);
        assert!((luma - 20.0).abs() < 0.5);

        let (prep, pad, scale) = prep_crop_for_ocr(&frame, luma, true);
        assert_eq!(pad, 24);
        assert_eq!(scale, 2.0);
        assert_eq!(prep.width, 100 * 2 + 48);
        assert_eq!(prep.height, 80 * 2 + 48);

        let mut ocr = OcrOutput {
            method: "gdi",
            width: prep.width,
            height: prep.height,
            lines: vec![OcrLineEntry {
                text: "Hello".into(),
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                center_x: 0,
                center_y: 0,
                words: vec![OcrWordEntry {
                    text: "Hello".into(),
                    x: 24 + 10 * 2,
                    y: 24 + 15 * 2,
                    width: 40 * 2,
                    height: 12 * 2,
                    center_x: 0,
                    center_y: 0,
                }],
            }],
        };
        remap_ocr_coords(&mut ocr, 500, 100, pad, scale);
        assert_eq!(ocr.lines[0].x, 510);
        assert_eq!(ocr.lines[0].y, 115);
        assert_eq!(ocr.lines[0].width, 40);
        assert_eq!(ocr.lines[0].height, 12);
    }
}
