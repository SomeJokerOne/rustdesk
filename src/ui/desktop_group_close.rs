// Gracefully close only the Sciter desktop session tracked by this launcher.
// Never terminate a process: WM_CLOSE runs its ordinary placement-save path.
#[cfg(all(windows, not(feature = "flutter")))]
pub fn close_group_peer(id: String) -> bool {
    use winapi::{
        shared::{minwindef::{BOOL, LPARAM}, windef::HWND},
        um::winuser::{
            EnumWindows, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
            PostMessageW, GW_OWNER, WM_CLOSE,
        },
    };

    struct CloseRequest {
        pid: u32,
        posted: bool,
    }

    unsafe extern "system" fn close_window(hwnd: HWND, data: LPARAM) -> BOOL {
        let request = &mut *(data as *mut CloseRequest);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == request.pid && IsWindowVisible(hwnd) != 0 &&
            GetWindow(hwnd, GW_OWNER).is_null()
        {
            if PostMessageW(hwnd, WM_CLOSE, 0, 0) != 0 {
                request.posted = true;
            }
        }
        1
    }

    let mut children = match CHILDREN.lock() {
        Ok(children) => children,
        Err(err) => {
            log::warn!("Unable to access desktop session list: {}", err);
            return false;
        }
    };
    let key = (id, "connect".to_owned());
    let Some(child) = children.1.get_mut(&key) else { return true; };
    match child.try_wait() {
        Ok(Some(_)) => return true,
        Ok(None) => {}
        Err(err) => {
            log::warn!("Unable to check desktop session: {}", err);
            return false;
        }
    }
    let mut request = CloseRequest { pid: child.id(), posted: false };
    unsafe {
        EnumWindows(Some(close_window), &mut request as *mut CloseRequest as LPARAM);
    }
    request.posted
}

#[cfg(all(not(windows), not(any(target_os = "android", target_os = "ios", feature = "flutter"))))]
pub fn close_group_peer(_id: String) -> bool {
    false
}
