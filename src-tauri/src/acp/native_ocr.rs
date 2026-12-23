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

#[cfg(windows)]
struct OcrWorkerReq {
    frame: RawFrame,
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

                while let Ok(req) = rx.recv() {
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

#[cfg(windows)]
pub fn run_ocr_on_frame(frame: RawFrame) -> Result<OcrOutput, String> {
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    ocr_worker_tx()
        .send(OcrWorkerReq {
            frame,
            reply: reply_tx,
        })
        .map_err(|_| "OCR worker thread unavailable".to_string())?;
    reply_rx
        .recv()
        .map_err(|_| "OCR worker thread dropped reply".to_string())?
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
    let ocr = run_ocr_on_frame(frame)?;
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
    Ok(json!({
        "engine": "native-rust",
        "captureMethod": ocr.method,
        "width": ocr.width,
        "height": ocr.height,
        "count": elements.len(),
        "elements": elements,
    }))
}

pub fn native_ocr_find(hwnd: isize, query: &str, crop: Option<CropRect>) -> Result<Value, String> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Err("Query is required for ocr-find".into());
    }
    let frame = capture_region_bgra(hwnd, crop)?;
    let ocr = run_ocr_on_frame(frame)?;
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
