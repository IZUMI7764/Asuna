//! Native UI Automation (`IUIAutomation`) running on a dedicated STA worker thread.
//! Uses `IUIAutomationCacheRequest` to batch-fetch Name, ControlType, BoundingRectangle,
//! IsOffscreen, and ValuePattern.Value in a single cross-process COM call.

use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct UiaMatch {
    pub name: String,
    pub control_type: String,
    pub value: String,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub center_x: i32,
    pub center_y: i32,
}

#[cfg(windows)]
struct UiaWorkerReq {
    hwnd: isize,
    query: String,
    limit: usize,
    reply: std::sync::mpsc::Sender<Result<Vec<UiaMatch>, String>>,
}

#[cfg(windows)]
fn control_type_name(id: i32) -> &'static str {
    match id {
        50000 => "Button",
        50001 => "Calendar",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50010 => "MenuBar",
        50011 => "MenuItem",
        50012 => "ProgressBar",
        50013 => "RadioButton",
        50014 => "ScrollBar",
        50015 => "Slider",
        50016 => "Spinner",
        50017 => "StatusBar",
        50018 => "Tab",
        50019 => "TabItem",
        50020 => "Text",
        50021 => "ToolBar",
        50022 => "ToolTip",
        50023 => "Tree",
        50024 => "TreeItem",
        50025 => "Custom",
        50026 => "Group",
        50027 => "Thumb",
        50028 => "DataGrid",
        50029 => "DataItem",
        50030 => "Document",
        50031 => "SplitButton",
        50032 => "Window",
        50033 => "Pane",
        50034 => "Header",
        50035 => "HeaderItem",
        50036 => "Table",
        50037 => "TitleBar",
        50038 => "Separator",
        _ => "Control",
    }
}

#[cfg(windows)]
fn uia_worker_tx() -> &'static std::sync::mpsc::Sender<UiaWorkerReq> {
    static TX: std::sync::OnceLock<std::sync::mpsc::Sender<UiaWorkerReq>> =
        std::sync::OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<UiaWorkerReq>();
        std::thread::Builder::new()
            .name("asuna-native-uia".into())
            .spawn(move || {
                use std::time::{Duration, Instant};
                use windows::Win32::Foundation::HWND;
                use windows::Win32::System::Com::{
                    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
                };
                use windows::Win32::UI::Accessibility::{
                    CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, TreeScope_Descendants,
                    UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId,
                    UIA_IsOffscreenPropertyId, UIA_NamePropertyId, UIA_ValueValuePropertyId,
                };
                use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                }

                let init_uia = || -> Result<(IUIAutomation, IUIAutomationCacheRequest), String> {
                    unsafe {
                        let uia: IUIAutomation =
                            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                                .map_err(|e| format!("CoCreateInstance(CUIAutomation): {e}"))?;
                        let cache = uia
                            .CreateCacheRequest()
                            .map_err(|e| format!("CreateCacheRequest: {e}"))?;
                        let _ = cache.AddProperty(UIA_NamePropertyId);
                        let _ = cache.AddProperty(UIA_ControlTypePropertyId);
                        let _ = cache.AddProperty(UIA_BoundingRectanglePropertyId);
                        let _ = cache.AddProperty(UIA_IsOffscreenPropertyId);
                        let _ = cache.AddProperty(UIA_ValueValuePropertyId);
                        let _ = cache.SetTreeScope(TreeScope_Descendants);
                        Ok((uia, cache))
                    }
                };

                let mut state: Option<(IUIAutomation, IUIAutomationCacheRequest)> = init_uia().ok();

                while let Ok(req) = rx.recv() {
                    if state.is_none() {
                        state = init_uia().ok();
                    }
                    let res = match &state {
                        None => Err("IUIAutomation unavailable".into()),
                        Some((uia, cache)) => (|| -> Result<Vec<UiaMatch>, String> {
                            let target_hwnd = if req.hwnd != 0 {
                                HWND(req.hwnd as *mut core::ffi::c_void)
                            } else {
                                unsafe { GetForegroundWindow() }
                            };
                            if target_hwnd.0.is_null() {
                                return Err("No foreground window for UIA lookup".into());
                            }
                            let root = unsafe { uia.ElementFromHandle(target_hwnd) }
                                .map_err(|e| format!("ElementFromHandle: {e}"))?;
                            let cond = unsafe { uia.CreateTrueCondition() }
                                .map_err(|e| format!("CreateTrueCondition: {e}"))?;
                            let elems = unsafe {
                                root.FindAllBuildCache(TreeScope_Descendants, &cond, cache)
                            }
                            .map_err(|e| format!("FindAllBuildCache: {e}"))?;

                            let total = unsafe { elems.Length() }.unwrap_or(0).min(1500);
                            let needle = req.query.trim().to_lowercase();
                            let max_visible = 250usize;
                            let limit = if req.limit == 0 { 100 } else { req.limit.min(max_visible) };
                            let deadline = Instant::now() + Duration::from_millis(150);
                            let mut seen_visible = 0usize;
                            let mut results = Vec::new();

                            for i in 0..total {
                                if seen_visible >= max_visible
                                    || results.len() >= limit
                                    || Instant::now() >= deadline
                                {
                                    break;
                                }
                                let Ok(el) = (unsafe { elems.GetElement(i) }) else {
                                    continue;
                                };
                                let offscreen =
                                    unsafe { el.CachedIsOffscreen() }.map(|b| b.as_bool()).unwrap_or(false);
                                if offscreen {
                                    continue;
                                }
                                let Ok(br) = (unsafe { el.CachedBoundingRectangle() }) else {
                                    continue;
                                };
                                let width = br.right - br.left;
                                let height = br.bottom - br.top;
                                if width <= 0 || height <= 0 {
                                    continue;
                                }
                                seen_visible += 1;

                                let name = unsafe { el.CachedName() }
                                    .map(|s| s.to_string())
                                    .unwrap_or_default();
                                let value = unsafe {
                                    el.GetCachedPropertyValue(UIA_ValueValuePropertyId)
                                }
                                .map(|v| v.to_string())
                                .unwrap_or_default();

                                if !needle.is_empty() {
                                    let name_l = name.to_lowercase();
                                    let val_l = value.to_lowercase();
                                    if !name_l.contains(&needle) && !val_l.contains(&needle) {
                                        continue;
                                    }
                                } else if name.trim().is_empty() && value.trim().is_empty() {
                                    continue;
                                }

                                let ctype_id = unsafe { el.CachedControlType() }.map(|t| t.0).unwrap_or(0);
                                results.push(UiaMatch {
                                    name,
                                    control_type: control_type_name(ctype_id).to_string(),
                                    value,
                                    left: br.left,
                                    top: br.top,
                                    width,
                                    height,
                                    center_x: br.left + width / 2,
                                    center_y: br.top + height / 2,
                                });
                            }
                            Ok(results)
                        })(),
                    };
                    let _ = req.reply.send(res);
                }
            })
            .expect("spawn asuna-native-uia worker");
        tx
    })
}

#[cfg(windows)]
pub fn query_uia_controls(hwnd: isize, query: &str, limit: usize) -> Result<Vec<UiaMatch>, String> {
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    uia_worker_tx()
        .send(UiaWorkerReq {
            hwnd,
            query: query.to_string(),
            limit,
            reply: reply_tx,
        })
        .map_err(|_| "UIA worker thread unavailable".to_string())?;
    reply_rx
        .recv()
        .map_err(|_| "UIA worker thread dropped reply".to_string())?
}

#[cfg(not(windows))]
pub fn query_uia_controls(_hwnd: isize, _query: &str, _limit: usize) -> Result<Vec<UiaMatch>, String> {
    Err("Native UIA is only supported on Windows".into())
}

pub fn native_ui_find(hwnd: isize, query: &str, limit: usize) -> Result<Value, String> {
    let needle = query.trim().to_lowercase();
    let items = query_uia_controls(hwnd, query, limit)?;
    let mut matches: Vec<Value> = items
        .into_iter()
        .map(|m| {
            let nl = m.name.to_lowercase();
            let score = if !needle.is_empty() && nl == needle {
                100
            } else if matches!(m.control_type.as_str(), "Button" | "Hyperlink" | "MenuItem" | "TabItem" | "Edit") {
                90
            } else {
                75
            };
            json!({
                "name": m.name,
                "controlType": m.control_type,
                "value": m.value,
                "score": score,
                "x": m.center_x,
                "y": m.center_y,
                "left": m.left,
                "top": m.top,
                "width": m.width,
                "height": m.height,
            })
        })
        .collect();
    matches.sort_by(|a, b| {
        b["score"]
            .as_i64()
            .unwrap_or(0)
            .cmp(&a["score"].as_i64().unwrap_or(0))
    });
    Ok(json!({
        "engine": "native-rust",
        "method": "uia",
        "query": query,
        "count": matches.len(),
        "matches": matches,
    }))
}
