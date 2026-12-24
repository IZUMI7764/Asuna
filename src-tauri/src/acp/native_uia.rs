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

#[derive(Debug, Clone, Default)]
pub struct UiaStats {
    pub visited: usize,
    pub skipped_offscreen: usize,
    pub skipped_zero_rect: usize,
    pub skipped_empty: usize,
}

#[derive(Debug, Clone)]
pub struct UiaSearchOutput {
    pub matches: Vec<UiaMatch>,
    pub stats: UiaStats,
}

#[cfg(windows)]
struct UiaWorkerReq {
    hwnd: isize,
    query: String,
    limit: usize,
    deadline: std::time::Instant,
    reply: std::sync::mpsc::Sender<Result<UiaSearchOutput, String>>,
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
                use std::collections::VecDeque;
                use std::time::Instant;
                use windows::core::Interface;
                use windows::Win32::Foundation::HWND;
                use windows::Win32::System::Com::{
                    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
                };
                use windows::Win32::UI::Accessibility::{
                    CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest,
                    TreeScope_Element, UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId,
                    UIA_IsOffscreenPropertyId, UIA_NamePropertyId, UIA_ValueValuePropertyId,
                };
                use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

                unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                }

                let init_uia = || -> Result<
                    (IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCacheRequest),
                    String,
                > {
                    unsafe {
                        let uia: IUIAutomation =
                            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                                .map_err(|e| format!("CoCreateInstance(CUIAutomation): {e}"))?;
                        // Tell Windows UIA itself to abort stuck cross-proc COM calls (e.g. background Win11 Explorer) at the OS level.
                        if let Ok(uia2) = uia.cast::<IUIAutomation2>() {
                            let _ = uia2.SetConnectionTimeout(250);
                            let _ = uia2.SetTransactionTimeout(250);
                        }
                        let make_cache = |with_value: bool| -> Result<IUIAutomationCacheRequest, String> {
                            let cache = uia
                                .CreateCacheRequest()
                                .map_err(|e| format!("CreateCacheRequest: {e}"))?;
                            let _ = cache.AddProperty(UIA_NamePropertyId);
                            let _ = cache.AddProperty(UIA_ControlTypePropertyId);
                            let _ = cache.AddProperty(UIA_BoundingRectanglePropertyId);
                            let _ = cache.AddProperty(UIA_IsOffscreenPropertyId);
                            if with_value {
                                let _ = cache.AddProperty(UIA_ValueValuePropertyId);
                            }
                            // Cache ONLY the matched element itself (kills O(N^2) recursive subtree caching!)
                            // Keep default AutomationElementMode_Full so ControlViewWalker can still walk children/siblings.
                            let _ = cache.SetTreeScope(TreeScope_Element);
                            Ok(cache)
                        };
                        let cache_fast = make_cache(false)?;
                        let cache_full = make_cache(true)?;
                        Ok((uia, cache_fast, cache_full))
                    }
                };

                let mut state: Option<(IUIAutomation, IUIAutomationCacheRequest, IUIAutomationCacheRequest)> =
                    init_uia().ok();

                while let Ok(req) = rx.recv() {
                    if Instant::now() >= req.deadline {
                        let _ = req
                            .reply
                            .send(Err("ui-find skipped: request deadline passed".into()));
                        continue;
                    }
                    if state.is_none() {
                        state = init_uia().ok();
                    }
                    let res = match &state {
                        None => Err("IUIAutomation unavailable".into()),
                        Some((uia, cache_fast, cache_full)) => (|| -> Result<UiaSearchOutput, String> {
                            let needle = req.query.trim().to_lowercase();
                            let fetch_value = !needle.is_empty();
                            let cache = if fetch_value { cache_full } else { cache_fast };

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
                            let walker = unsafe { uia.ControlViewWalker() }
                                .map_err(|e| format!("ControlViewWalker: {e}"))?;
                            let root_cached = unsafe { root.BuildUpdatedCache(cache) }
                                .map_err(|e| format!("BuildUpdatedCache(root): {e}"))?;

                            let mut queue = VecDeque::new();
                            if let Ok(first) =
                                unsafe { walker.GetFirstChildElementBuildCache(&root_cached, cache) }
                            {
                                queue.push_back((first, 1usize));
                            }

                            let max_depth = 10usize;
                            let max_visited = 250usize;
                            let max_visible = 250usize;
                            let limit = if req.limit == 0 {
                                100
                            } else {
                                req.limit.min(max_visible)
                            };
                            let deadline = req.deadline;
                            let mut seen_visible = 0usize;
                            let mut stats = UiaStats::default();
                            let mut results = Vec::new();

                            while let Some((el, depth)) = queue.pop_front() {
                                if stats.visited >= max_visited
                                    || seen_visible >= max_visible
                                    || results.len() >= limit
                                    || Instant::now() >= deadline
                                {
                                    break;
                                }
                                stats.visited += 1;

                                let can_walk_more =
                                    stats.visited < max_visited && Instant::now() < deadline;
                                if can_walk_more {
                                    if let Ok(sib) =
                                        unsafe { walker.GetNextSiblingElementBuildCache(&el, cache) }
                                    {
                                        queue.push_back((sib, depth));
                                    }
                                }

                                let offscreen = unsafe { el.CachedIsOffscreen() }
                                    .map(|b| b.as_bool())
                                    .unwrap_or(false);
                                if offscreen {
                                    stats.skipped_offscreen += 1;
                                    continue;
                                }

                                if can_walk_more && depth < max_depth && Instant::now() < deadline {
                                    if let Ok(child) =
                                        unsafe { walker.GetFirstChildElementBuildCache(&el, cache) }
                                    {
                                        queue.push_back((child, depth + 1));
                                    }
                                }

                                let Ok(br) = (unsafe { el.CachedBoundingRectangle() }) else {
                                    stats.skipped_zero_rect += 1;
                                    continue;
                                };
                                let width = br.right - br.left;
                                let height = br.bottom - br.top;
                                if width <= 0 || height <= 0 {
                                    stats.skipped_zero_rect += 1;
                                    continue;
                                }
                                seen_visible += 1;

                                let name = unsafe { el.CachedName() }
                                    .map(|s| s.to_string())
                                    .unwrap_or_default();
                                let value = if fetch_value {
                                    unsafe { el.GetCachedPropertyValue(UIA_ValueValuePropertyId) }
                                        .ok()
                                        .map(|v| v.to_string())
                                        .unwrap_or_default()
                                } else {
                                    String::new()
                                };

                                if !needle.is_empty() {
                                    let name_l = name.to_lowercase();
                                    let val_l = value.to_lowercase();
                                    if !name_l.contains(&needle) && !val_l.contains(&needle) {
                                        continue;
                                    }
                                } else if name.trim().is_empty() && value.trim().is_empty() {
                                    stats.skipped_empty += 1;
                                    continue;
                                }

                                let ctype_id =
                                    unsafe { el.CachedControlType() }.map(|t| t.0).unwrap_or(0);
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
                            Ok(UiaSearchOutput {
                                matches: results,
                                stats,
                            })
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
pub fn query_uia_controls(hwnd: isize, query: &str, limit: usize) -> Result<UiaSearchOutput, String> {
    let timeout = std::time::Duration::from_millis(450);
    let deadline = std::time::Instant::now() + timeout;
    let (reply_tx, reply_rx) = std::sync::mpsc::channel();
    uia_worker_tx()
        .send(UiaWorkerReq {
            hwnd,
            query: query.to_string(),
            limit,
            deadline,
            reply: reply_tx,
        })
        .map_err(|_| "UIA worker thread unavailable".to_string())?;
    match reply_rx.recv_timeout(timeout) {
        Ok(res) => res,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Err("UIA lookup timed out after 450ms".into())
        }
        Err(_) => Err("UIA worker thread dropped reply".into()),
    }
}

#[cfg(not(windows))]
pub fn query_uia_controls(_hwnd: isize, _query: &str, _limit: usize) -> Result<UiaSearchOutput, String> {
    Err("Native UIA is only supported on Windows".into())
}

pub fn native_ui_find(hwnd: isize, query: &str, limit: usize) -> Result<Value, String> {
    let needle = query.trim().to_lowercase();
    let out = query_uia_controls(hwnd, query, limit)?;
    let stats = out.stats;
    let mut matches: Vec<Value> = out
        .matches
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
    let mut resp = json!({
        "engine": "native-rust",
        "method": "uia",
        "query": query,
        "count": matches.len(),
        "matches": matches,
    });
    if resp["count"].as_u64().unwrap_or(0) == 0 || stats.visited >= 200 {
        resp["diagnostics"] = json!({
            "visited": stats.visited,
            "skippedOffscreen": stats.skipped_offscreen,
            "skippedZeroRect": stats.skipped_zero_rect,
            "skippedEmpty": stats.skipped_empty,
        });
    }
    Ok(resp)
}
