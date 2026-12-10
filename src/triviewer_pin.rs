//! TriViewer: show every window of the app on all virtual desktops
//! (Task View › "Show windows from this app on all desktops").
//!
//! Windows has no public API for this. We use the shell's undocumented
//! IVirtualDesktopPinnedApps / IApplicationViewCollection COM interfaces, with the GUIDs and
//! vtable layout of Windows 10 2004–22H2 (build 19041–19045); the same IIDs are used on
//! Windows 11 so far. Interfaces are obtained by IID, so a Windows build that changed them makes
//! QueryService fail and we only log it: the app runs normally, just not pinned.
//!
//! Pinning is per AppUserModelID, so it covers the main window and every remote window,
//! including ones opened later. Set local option `triviewer-pin-all-desktops` = "N" to disable.

use hbb_common::{config::LocalConfig, log};
use std::{ffi::c_void, time::Duration};
use windows::{
    core::{Interface, BOOL, GUID, HRESULT, PWSTR},
    Win32::{
        Foundation::{HWND, LPARAM},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, IServiceProvider,
            CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindow, GetWindowThreadProcessId, IsWindowVisible, GW_OWNER,
        },
    },
};

const CLSID_IMMERSIVE_SHELL: GUID = GUID::from_u128(0xC2F03A33_21F5_47FA_B4BB_156362A2F239);
const CLSID_PINNED_APPS: GUID = GUID::from_u128(0xB5A399E7_1C87_46B8_88E9_FC5747B171BD);
const IID_PINNED_APPS: GUID = GUID::from_u128(0x4CE81583_1E4C_4632_A621_07A53543148F);
const IID_VIEW_COLLECTION: GUID = GUID::from_u128(0x1841C6D7_4F9D_42C0_AF41_8747538F10E5);

// vtable slots
const RELEASE: usize = 2;
const COLLECTION_GET_VIEW_FOR_HWND: usize = 6; // IUnknown(3) + GetViews, ByZOrder, ByAppUserModelId
const VIEW_GET_APP_USER_MODEL_ID: usize = 17; // IInspectable(6) + 11 methods
const PINNED_IS_APP_ID_PINNED: usize = 3;
const PINNED_PIN_APP_ID: usize = 4;

const OPTION: &str = "triviewer-pin-all-desktops";
const TRIES: u32 = 60;

/// Starts a background thread that waits for the first window and pins the app.
pub fn start() {
    if LocalConfig::get_option(OPTION) == "N" {
        return;
    }
    std::thread::spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        for _ in 0..TRIES {
            std::thread::sleep(Duration::from_secs(1));
            let Some(hwnd) = own_window() else {
                continue;
            };
            match unsafe { pin_app_of(hwnd) } {
                Ok(aumid) => {
                    log::info!("triviewer: pinned to all desktops ({aumid})");
                    return;
                }
                Err(e) => log::warn!("triviewer: pin to all desktops failed: {e}"),
            }
        }
        log::warn!("triviewer: gave up pinning to all desktops");
    });
}

/// A visible, unowned top-level window of this process.
fn own_window() -> Option<HWND> {
    unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let out = &mut *(lp.0 as *mut Option<HWND>);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == std::process::id()
            && IsWindowVisible(hwnd).as_bool()
            && GetWindow(hwnd, GW_OWNER).map(|o| o.is_invalid()).unwrap_or(true)
        {
            *out = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut found: Option<HWND> = None;
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

unsafe fn slot<F: Copy>(obj: *mut c_void, idx: usize) -> F {
    let vtbl = *(obj as *const *const *const c_void);
    std::mem::transmute_copy(&*vtbl.add(idx))
}

unsafe fn release(obj: *mut c_void) {
    if !obj.is_null() {
        slot::<unsafe extern "system" fn(*mut c_void) -> u32>(obj, RELEASE)(obj);
    }
}

fn check(hr: HRESULT, what: &str) -> Result<(), String> {
    if hr.is_ok() {
        Ok(())
    } else {
        Err(format!("{what}: 0x{:08X}", hr.0 as u32))
    }
}

unsafe fn query(sp: &IServiceProvider, service: &GUID, iid: &GUID) -> Result<*mut c_void, String> {
    let mut p: *mut c_void = std::ptr::null_mut();
    let hr = (Interface::vtable(sp).QueryService)(sp.as_raw(), service, iid, &mut p);
    check(hr, "QueryService")?;
    if p.is_null() {
        return Err("QueryService returned null".to_owned());
    }
    Ok(p)
}

unsafe fn pin_app_of(hwnd: HWND) -> Result<String, String> {
    let shell: IServiceProvider = CoCreateInstance(&CLSID_IMMERSIVE_SHELL, None, CLSCTX_LOCAL_SERVER)
        .map_err(|e| format!("ImmersiveShell: {e}"))?;
    let collection = query(&shell, &IID_VIEW_COLLECTION, &IID_VIEW_COLLECTION)?;
    let pinned = match query(&shell, &CLSID_PINNED_APPS, &IID_PINNED_APPS) {
        Ok(p) => p,
        Err(e) => {
            release(collection);
            return Err(e);
        }
    };
    let res = (|| {
        let mut view: *mut c_void = std::ptr::null_mut();
        let get_view: unsafe extern "system" fn(*mut c_void, HWND, *mut *mut c_void) -> HRESULT =
            slot(collection, COLLECTION_GET_VIEW_FOR_HWND);
        check(get_view(collection, hwnd, &mut view), "GetViewForHwnd")?;
        if view.is_null() {
            return Err("no view for window".to_owned());
        }
        let mut id = PWSTR::null();
        let get_id: unsafe extern "system" fn(*mut c_void, *mut PWSTR) -> HRESULT =
            slot(view, VIEW_GET_APP_USER_MODEL_ID);
        let hr = get_id(view, &mut id);
        release(view);
        check(hr, "GetAppUserModelId")?;
        if id.is_null() {
            return Err("empty AppUserModelId".to_owned());
        }
        let aumid = id.to_string().unwrap_or_default();
        let mut is_pinned = BOOL(0);
        let is_pinned_fn: unsafe extern "system" fn(*mut c_void, PWSTR, *mut BOOL) -> HRESULT =
            slot(pinned, PINNED_IS_APP_ID_PINNED);
        let pin_fn: unsafe extern "system" fn(*mut c_void, PWSTR) -> HRESULT =
            slot(pinned, PINNED_PIN_APP_ID);
        let r = if is_pinned_fn(pinned, id, &mut is_pinned).is_ok() && is_pinned.as_bool() {
            Ok(aumid)
        } else {
            check(pin_fn(pinned, id), "PinAppID").map(|_| aumid)
        };
        CoTaskMemFree(Some(id.0 as *const c_void));
        r
    })();
    release(pinned);
    release(collection);
    res
}
