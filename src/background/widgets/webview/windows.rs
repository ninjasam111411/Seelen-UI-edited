use seelen_core::{Rect, system_state::AppBarEdge};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, POINTL, RECT},
    Graphics::Gdi::{
        RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow,
        ScreenToClient,
    },
    System::{
        Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL},
        Ole::{
            CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
            RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
        },
        SystemServices::MODIFIERKEYS_FLAGS,
    },
    UI::{
        Shell::{DragQueryFileW, HDROP},
        WindowsAndMessaging::{EnumChildWindows, SWP_ASYNCWINDOWPOS},
    },
};

use crate::{
    error::{Result, ResultLogExt},
    platform::window::Window,
    windows_api::{AppBarData, WindowsApi},
};

pub fn native_window(webview: &tauri::WebviewWindow) -> Result<Window> {
    Ok(Window::from(hwnd(webview)?))
}

pub fn set_owner<'a, R: tauri::Runtime, M: tauri::Manager<R>>(
    builder: tauri::WebviewWindowBuilder<'a, R, M>,
    owner: &Window,
) -> tauri::WebviewWindowBuilder<'a, R, M> {
    // SAFETY: HWND in windows 0.61 (tauri) and 0.62 (ours) share the same memory layout
    #[allow(clippy::missing_transmute_annotations)]
    builder.owner_raw(unsafe { std::mem::transmute(owner.address()) })
}

pub fn disable_system_transitions(webview: &tauri::WebviewWindow) -> Result<()> {
    WindowsApi::set_system_transitions_disabled(hwnd(webview)?, true)
}

pub fn set_position(webview: &tauri::WebviewWindow, rect: &Rect) -> Result<()> {
    let hwnd = hwnd(webview)?;
    let rect = to_win32_rect(rect);

    // pre set position for resize in case of multiples dpi
    WindowsApi::move_window(hwnd, &rect)?;
    WindowsApi::set_position(hwnd, None, &rect, SWP_ASYNCWINDOWPOS)?;
    // ensure child windows are redrawn
    unsafe {
        let _ = RedrawWindow(
            Some(hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_ALLCHILDREN | RDW_FRAME | RDW_ERASE,
        );
    }
    Ok(())
}

pub fn register_app_bar(
    webview: &tauri::WebviewWindow,
    rect: &Rect,
    edge: AppBarEdge,
) -> Result<()> {
    let mut app_bar = AppBarData::from_handle(hwnd(webview)?);
    app_bar.set_rect(to_win32_rect(rect));
    app_bar.set_edge(edge);
    app_bar.register_as_new_bar()
}

pub fn unregister_app_bar(webview: &tauri::WebviewWindow) -> Result<()> {
    let mut app_bar = AppBarData::from_handle(hwnd(webview)?);
    app_bar.unregister_bar()
}

/// Makes the webview render 1 CSS px = 1 physical px (`devicePixelRatio` = 1) on every monitor.
///
/// By default WebView2 tracks the monitor DPI itself (`ShouldDetectMonitorScaleChanges`) and
/// updates its `RasterizationScale` asynchronously after the window crosses monitors, so any
/// zoom-based compensation done from the webview races against it (and against `WM_DPICHANGED`
/// not being delivered to hidden windows). Taking ownership of the scale and pinning it to 1.0
/// removes the race entirely: the scale never changes again, whatever monitor the window is on.
pub fn lock_rasterization_scale_to_one(webview: &tauri::WebviewWindow) -> Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller3;
    use windows_core::Interface;

    webview.with_webview(|platform_webview| {
        let controller = platform_webview.controller();
        let result = (|| unsafe {
            // reset any zoom compensation applied before (zoom persists across reloads)
            controller.SetZoomFactor(1.0)?;
            let controller = controller.cast::<ICoreWebView2Controller3>()?;
            controller.SetShouldDetectMonitorScaleChanges(false)?;
            controller.SetRasterizationScale(1.0)
        })();

        if let Err(err) = result {
            log::error!("Failed to lock webview rasterization scale: {err:?}");
        }
    })?;
    Ok(())
}

/// Reloads the widget when a part of its web view crashes. When the graphics part (shared by
/// all widgets) dies, for example while a game or the graphics driver crashes, see-through
/// widgets kept drawing their empty areas black (a black band at the top of the screen where
/// the dock is) until New UI was restarted.
pub fn reload_on_crash(webview: &tauri::WebviewWindow) -> Result<()> {
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
        },
        ProcessFailedEventHandler,
    };

    let label = webview.label().to_string();
    webview.with_webview(move |platform_webview| {
        let controller = platform_webview.controller();
        let core = match unsafe { controller.CoreWebView2() } {
            Ok(core) => core,
            Err(err) => {
                log::warn!("Can't watch the webview of {label} for crashes: {err}");
                return;
            }
        };
        let name = label.clone();
        let handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            unsafe { args.ProcessFailedKind(&mut kind)? };
            let reload = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
                || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED;
            log::warn!("A part of the webview of {name} crashed ({kind:?}), reload: {reload}");
            if reload {
                if let Some(sender) = sender {
                    unsafe { sender.Reload()? };
                }
            }
            Ok(())
        }));
        let mut token = 0i64;
        if let Err(err) = unsafe { core.add_ProcessFailed(&handler, &mut token) } {
            log::warn!("Can't watch the webview of {label} for crashes: {err}");
        }
    })?;
    Ok(())
}

/// Forces the WebView2 renderer to react as if the OS was under memory pressure,
/// via the same CDP call DevTools issues internally. Unlike `window.gc()`, this
/// actually makes V8/Blink release freed pages back to the OS, because real pressure
/// almost never reaches an individual background widget when the system overall has
/// plenty of RAM free.
pub fn simulate_memory_pressure(webview: &tauri::WebviewWindow) {
    if webview.is_focused().unwrap_or(false) {
        return;
    }

    webview
        .with_webview(|platform_webview| {
            let controller = platform_webview.controller();
            let core_webview = match unsafe { controller.CoreWebView2() } {
                Ok(core_webview) => core_webview,
                Err(err) => {
                    log::warn!("Failed to get ICoreWebView2 for memory pressure simulation: {err}");
                    return;
                }
            };

            // Can't use our own `WindowsString` here: webview2-com pins its own `windows`
            // crate version (0.61) which is semver-incompatible with the one this project
            // depends on directly (0.62.2), so their `PCWSTR` types don't unify. Must go
            // through webview2-com's own string helper, built against its own `windows`.
            let result =
                webview2_com::CallDevToolsProtocolMethodCompletedHandler::wait_for_async_operation(
                    Box::new(move |handler| unsafe {
                        let method = webview2_com::CoTaskMemPWSTR::from(
                            "Memory.simulatePressureNotification",
                        );
                        let params = webview2_com::CoTaskMemPWSTR::from(r#"{"level":"critical"}"#);
                        core_webview
                            .CallDevToolsProtocolMethod(
                                *method.as_ref().as_pcwstr(),
                                *params.as_ref().as_pcwstr(),
                                &handler,
                            )
                            .map_err(webview2_com::Error::WindowsError)
                    }),
                    Box::new(|error_code, _result| error_code),
                );

            if let Err(err) = result {
                log::warn!("Memory.simulatePressureNotification failed: {err:?}");
            }
        })
        .log_error();
}

// SAFETY: HWND in windows 0.61 (tauri) and 0.62 (ours) share the same memory layout
fn hwnd(webview: &tauri::WebviewWindow) -> Result<HWND> {
    Ok(HWND(webview.hwnd()?.0))
}

fn to_win32_rect(rect: &Rect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

// ─── File drops ─────────────────────────────────────────────────────────────────
// wry only takes file drops on the WebView2 windows that exist when the webview is created, and
// widgets are created hidden, before WebView2 makes them: files dragged from Explorer got the
// "not allowed" cursor. This registers a drop target on the widget's windows as they are now,
// and sends what happens to the widget as `edited://file-drop` events.

/// event sent to the widget: `{ kind: "over" | "drop" | "leave", paths, x, y }` (x, y in
/// physical pixels from the window's top left)
pub const FILE_DROP_EVENT: &str = "edited://file-drop";

pub fn accept_file_drops(webview: &tauri::WebviewWindow) -> Result<()> {
    // HWND is not Send: its address goes to the UI thread
    let address = hwnd(webview)?.0 as isize;
    let webview = webview.clone();
    let run_on = webview.clone();
    run_on.run_on_main_thread(move || {
        let main = HWND(address as _);
        let mut windows = vec![main];
        windows.extend(child_windows(main));
        for window in windows {
            let target: IDropTarget = FileDropTarget {
                webview: webview.clone(),
                main,
                valid: std::cell::Cell::new(false),
            }
            .into();
            // SAFETY: the windows belong to this (the UI) thread, where OLE is already initialized
            unsafe {
                let _ = RevokeDragDrop(window);
                if let Err(err) = RegisterDragDrop(window, &target) {
                    log::debug!("File drop target not registered on {window:?}: {err}");
                }
            }
        }
    })?;
    Ok(())
}

fn child_windows(parent: HWND) -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> windows_core::BOOL {
        // SAFETY: lparam is the Vec passed below, alive for the whole enumeration
        let list = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        list.push(hwnd);
        true.into()
    }
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: the callback only pushes into `list`, which outlives the call
    unsafe {
        let _ = EnumChildWindows(
            Some(parent),
            Some(collect),
            LPARAM(&mut list as *mut Vec<HWND> as isize),
        );
    }
    list
}

#[windows_core::implement(IDropTarget)]
struct FileDropTarget {
    webview: tauri::WebviewWindow,
    /// positions are sent relative to the widget's top level window
    main: HWND,
    /// the dragged thing has files
    valid: std::cell::Cell<bool>,
}

impl FileDropTarget {
    fn emit(&self, kind: &str, paths: Vec<std::path::PathBuf>, pt: &POINTL) {
        let mut point = POINT { x: pt.x, y: pt.y };
        // SAFETY: plain conversion of a point to the window's client area
        let _ = unsafe { ScreenToClient(self.main, &mut point) };
        let payload = serde_json::json!({
            "kind": kind,
            "paths": paths,
            "x": point.x,
            "y": point.y,
        });
        use tauri::Emitter;
        self.webview
            .emit_to(
                tauri::EventTarget::webview_window(self.webview.label()),
                FILE_DROP_EVENT,
                payload,
            )
            .log_error();
    }
}

/// the files in a drag, if it has any
fn dropped_files(data: windows_core::Ref<'_, IDataObject>) -> Option<Vec<std::path::PathBuf>> {
    use std::os::windows::ffi::OsStringExt;
    let data = data.as_ref()?;
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: standard CF_HDROP read; the medium is released after the names are copied
    unsafe {
        let mut medium = data.GetData(&format).ok()?;
        let hdrop = HDROP(medium.u.hGlobal.0 as _);
        let count = DragQueryFileW(hdrop, u32::MAX, None);
        let mut paths = Vec::with_capacity(count as usize);
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(hdrop, i, Some(&mut buf));
            paths.push(std::ffi::OsString::from_wide(&buf[..len]).into());
        }
        ReleaseStgMedium(&mut medium);
        Some(paths)
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for FileDropTarget_Impl {
    fn DragEnter(
        &self,
        data: windows_core::Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let files = dropped_files(data);
        self.valid.set(files.is_some());
        // SAFETY: OLE passes a valid pointer for the effect
        unsafe { *effect = if files.is_some() { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        if let Some(files) = files {
            self.emit("over", files, pt);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        let valid = self.valid.get();
        // SAFETY: OLE passes a valid pointer for the effect
        unsafe { *effect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE } };
        if valid {
            self.emit("over", Vec::new(), pt);
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows_core::Result<()> {
        if self.valid.replace(false) {
            self.emit("leave", Vec::new(), &POINTL::default());
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: windows_core::Ref<'_, IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows_core::Result<()> {
        self.valid.set(false);
        let files = dropped_files(data).unwrap_or_default();
        // SAFETY: OLE passes a valid pointer for the effect
        unsafe { *effect = if files.is_empty() { DROPEFFECT_NONE } else { DROPEFFECT_COPY } };
        if !files.is_empty() {
            self.emit("drop", files, pt);
        }
        Ok(())
    }
}
