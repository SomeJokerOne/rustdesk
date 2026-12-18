//! Windows 11 Snap Layouts for the legacy Sciter custom caption.
use sciter::dom::{Element, ELEMENT_AREAS};
use std::{cell::{Cell, RefCell}, collections::HashMap, sync::OnceLock};
use winapi::{
    shared::{minwindef::{BOOL, LPARAM, LRESULT, UINT, WPARAM}, windef::{HWND, POINT, RECT}},
    um::winuser::{
        DefWindowProcW, GetWindowLongW, SetWindowLongW, SetWindowPos, ScreenToClient,
        GetWindowRect, GetDpiForWindow, GetMonitorInfoW, MonitorFromWindow, IsZoomed, IsIconic,
        SendMessageW, PostMessageW, RegisterWindowMessageW, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        GWL_STYLE, GWL_EXSTYLE, HTCAPTION, HTCLIENT,
        HTMAXBUTTON, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSEMOVE,
        WM_NCMOUSELEAVE, WM_NCDESTROY, WM_NCLBUTTONDBLCLK, WM_MOVING, WM_SIZING, WM_SYSCOMMAND,
        SC_MAXIMIZE, SC_RESTORE, WS_MAXIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_POPUP,
        WS_EX_WINDOWEDGE, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SWP_NOACTIVATE, SWP_NOOWNERZORDER,
    },
};

// A registered message avoids colliding with Sciter or another WM_APP user.
fn restore_message() -> UINT {
    static MESSAGE: OnceLock<UINT> = OnceLock::new();
    *MESSAGE.get_or_init(|| {
        let name: Vec<u16> = "TopoBlazer.RustDesk.RestoreSnapRect.v1\0".encode_utf16().collect();
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}
// State belongs to each UI thread and each viewer HWND.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Bounds { rect: [i32; 4], monitor: usize, work: [i32; 4], dpi: u32 }
#[derive(Clone, Copy)]
struct Saved { snapped: Bounds, maximized: Option<Bounds>, restored: Option<Bounds>, token: usize }
thread_local! { static RESTORES: RefCell<HashMap<usize, Saved>> = RefCell::new(HashMap::new()); }
thread_local! { static NEXT_TOKEN: Cell<usize> = Cell::new(0); }

fn rect_array(r: RECT) -> [i32; 4] { [r.left, r.top, r.right, r.bottom] }

fn should_correct(target: Bounds, maximized: Option<Bounds>, restored: Bounds, current: Bounds, work_matches: bool, zoomed: bool) -> bool {
    let valid_maximized = maximized.map_or(false, |maximized| maximized.monitor == target.monitor
        && maximized.work == target.work && maximized.dpi == target.dpi);
    !zoomed && current == restored && valid_maximized && current.dpi == target.dpi
        && work_matches && current.rect != target.rect
}

#[cfg(test)]
mod tests {
    use super::{should_correct, Bounds};
    fn b(rect: [i32; 4], monitor: usize, dpi: u32) -> Bounds {
        Bounds { rect, monitor, work: [0, 0, 3440, 1392], dpi }
    }
    #[test]
    fn corrects_missing_quadrant() {
        let target = b([0, 0, 1720, 696], 1, 96);
        let max = b([0, 0, 3440, 1392], 1, 96);
        let restored = b([10, 10, 800, 600], 1, 96);
        assert!(should_correct(target, Some(max), restored, restored, true, false));
    }
    #[test]
    fn corrects_cross_monitor_restore_at_same_dpi() {
        let target = b([1720, 0, 3440, 696], 1, 96);
        let max = b([0, 0, 3440, 1392], 1, 96);
        let restored = b([-1800, 0, -900, 600], 2, 96);
        assert!(should_correct(target, Some(max), restored, restored, true, false));
    }
    #[test]
    fn preserves_user_moves_and_changed_context() {
        let target = b([0, 0, 1720, 696], 1, 96);
        let max = b([0, 0, 3440, 1392], 1, 96);
        let restored = b([10, 10, 800, 600], 1, 96);
        let moved = b([20, 10, 810, 600], 1, 96);
        assert!(!should_correct(target, Some(max), restored, moved, true, false));
        assert!(!should_correct(target, Some(max), restored, restored, false, false));
        assert!(!should_correct(target, Some(max), restored, restored, true, true));
        assert!(!should_correct(target, None, restored, restored, true, false));
    }
    #[test]
    fn avoids_mixed_dpi_and_unnecessary_move() {
        let target = b([0, 0, 1720, 696], 1, 96);
        let max = b([0, 0, 3440, 1392], 1, 96);
        let restored = b([-1800, 0, -900, 600], 2, 144);
        assert!(!should_correct(target, Some(max), restored, restored, true, false));
        assert!(!should_correct(target, Some(max), target, target, true, false));
    }
}

unsafe fn bounds(hwnd: HWND) -> Option<Bounds> {
    let mut rect: RECT = std::mem::zeroed();
    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let dpi = GetDpiForWindow(hwnd);
    if monitor.is_null() || dpi == 0 || GetWindowRect(hwnd, &mut rect) == 0 || GetMonitorInfoW(monitor, &mut info) == 0 { return None; }
    Some(Bounds { rect: rect_array(rect), monitor: monitor as usize, work: rect_array(info.rcWork), dpi })
}

unsafe fn work_area_matches(target: Bounds) -> bool {
    let mut info: MONITORINFO = std::mem::zeroed();
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(target.monitor as _, &mut info) != 0 && rect_array(info.rcWork) == target.work
}

pub(super) fn toggle_caption_window(hwnd: HWND) {
    if hwnd.is_null() { return; }
    unsafe {
        let key = hwnd as usize;
        if IsZoomed(hwnd) != 0 {
            let saved = RESTORES.with(|all| all.borrow_mut().remove(&key));
            let maximized = bounds(hwnd);
            SendMessageW(hwnd, WM_SYSCOMMAND, SC_RESTORE, 0);
            if let (Some(mut saved), Some(restored)) = (saved, bounds(hwnd)) {
                if restored.rect == saved.snapped.rect { return; }
                saved.maximized = maximized;
                saved.restored = Some(restored);
                saved.token = NEXT_TOKEN.with(|next| { let token = next.get().wrapping_add(1).max(1); next.set(token); token });
                RESTORES.with(|all| { all.borrow_mut().insert(key, saved); });
                let message = restore_message();
                if message == 0 || PostMessageW(hwnd, message, saved.token, 0) == 0 {
                    RESTORES.with(|all| { all.borrow_mut().remove(&key); });
                }
            }
        } else {
            let snapped = bounds(hwnd);
            SendMessageW(hwnd, WM_SYSCOMMAND, SC_MAXIMIZE, 0);
            if IsZoomed(hwnd) != 0 {
                if let Some(snapped) = snapped {
                    RESTORES.with(|all| { all.borrow_mut().insert(key, Saved { snapped, maximized: None, restored: None, token: 0 }); });
                }
            }
        }
    }
}

type SubclassProc = unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM, usize, usize) -> LRESULT;

#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: HWND, proc: SubclassProc, id: usize, data: usize) -> BOOL;
    fn DefSubclassProc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
    fn RemoveWindowSubclass(hwnd: HWND, proc: SubclassProc, id: usize) -> BOOL;
}

// The window procedure runs on Sciter's UI thread. The button rectangle is read
// from the live DOM instead of assuming a fixed caption size or monitor DPI.
pub(super) fn install(hwnd: HWND) {
    if unsafe { SetWindowSubclass(hwnd, snap_proc, 1, 0) } == 0 {
        hbb_common::log::warn!("Unable to install Windows Snap Layouts caption hook");
    }
}

// Sciter can leave a borderless popup style behind after fullscreen/restore.
// Only call this from the UI when it reports a normal or maximized window.
pub(super) fn restore_windowed_style(hwnd: HWND) {
    if hwnd.is_null() { return; }
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let desired = (style & !WS_POPUP) | WS_OVERLAPPEDWINDOW;
        let desired_ex = ex_style | WS_EX_WINDOWEDGE;
        if style == desired && ex_style == desired_ex { return; }
        if style != desired { SetWindowLongW(hwnd, GWL_STYLE, desired as i32); }
        if ex_style != desired_ex { SetWindowLongW(hwnd, GWL_EXSTYLE, desired_ex as i32); }
        // Do not move, resize, activate, or change the Z-order of the window.
        if SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER) == 0 {
            hbb_common::log::warn!("Could not refresh the restored Snap window frame");
        } else {
            hbb_common::log::debug!("Restored native windowed style for Snap Layouts");
        }
    }
}

fn is_over_maximize(hwnd: HWND, lparam: LPARAM) -> bool {
    if unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_MAXIMIZEBOX == 0 {
        return false;
    }
    // WM_NCHITTEST coordinates are signed, including monitors to the left/top of primary.
    let mut point = POINT { x: (lparam as u32 & 0xffff) as i16 as i32, y: ((lparam as u32 >> 16) & 0xffff) as i16 as i32 };
    if unsafe { ScreenToClient(hwnd, &mut point) } == 0 { return false; }
    let Ok(root) = Element::from_window(hwnd as _) else { return false; };
    let Ok(Some(button)) = root.find_first("button[role='window-maximize']:not(:disabled)") else { return false; };
    let Ok(rect) = button.get_location(ELEMENT_AREAS::ROOT_RELATIVE as u32 | ELEMENT_AREAS::BORDER_BOX as u32) else { return false; };
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

unsafe extern "system" fn snap_proc(hwnd: HWND, msg: UINT, wparam: WPARAM, lparam: LPARAM, id: usize, _: usize) -> LRESULT {
    match msg {
        WM_NCLBUTTONDBLCLK if wparam == HTCAPTION as WPARAM => {
            // Only remote viewer documents have this video element. Leave the
            // launcher and all other caption handling untouched.
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            let remote = Element::from_window(hwnd as _).ok()
                .and_then(|root| root.find_first("video#handler").ok().flatten()).is_some();
            if remote && style & WS_POPUP == 0 && style & WS_MAXIMIZEBOX != 0 {
                toggle_caption_window(hwnd);
                return 0;
            }
        }
        _ if restore_message() != 0 && msg == restore_message() => {
            let saved = RESTORES.with(|all| {
                let mut all = all.borrow_mut();
                let key = hwnd as usize;
                if all.get(&key).map_or(false, |saved| saved.restored.is_some() && saved.token == wparam) {
                    all.remove(&key)
                } else { None }
            });
            if let (Some(saved), Some(current)) = (saved, bounds(hwnd)) {
                if let Some(restored) = saved.restored {
                    let target = saved.snapped;
                    if should_correct(target, saved.maximized, restored, current, work_area_matches(target), IsZoomed(hwnd) != 0 || IsIconic(hwnd) != 0) {
                        let [left, top, right, bottom] = target.rect;
                        if right > left && bottom > top {
                            if SetWindowPos(hwnd, std::ptr::null_mut(), left, top, right-left, bottom-top,
                                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER) == 0 {
                                hbb_common::log::warn!("Could not restore the prior viewer position");
                            }
                        }
                    }
                }
            }
            return 0;
        }
        WM_MOVING | WM_SIZING => {
            RESTORES.with(|all| { all.borrow_mut().remove(&(hwnd as usize)); });
        }
        WM_SYSCOMMAND if (wparam & 0xfff0) == SC_MAXIMIZE || ((wparam & 0xfff0) == SC_RESTORE && IsIconic(hwnd) == 0) => {
            // Other Windows controls supersede an earlier caption snapshot.
            RESTORES.with(|all| { all.borrow_mut().remove(&(hwnd as usize)); });
        }
        WM_NCHITTEST => {
            let result = DefSubclassProc(hwnd, msg, wparam, lparam);
            // Keep the existing drag and resize regions, including window borders.
            if (result == HTCLIENT as LRESULT || result == HTCAPTION as LRESULT || result == HTMAXBUTTON as LRESULT)
                && is_over_maximize(hwnd, lparam)
            {
                return HTMAXBUTTON as LRESULT;
            }
            return result;
        }
        WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP if wparam == HTMAXBUTTON as WPARAM => {
            // Let the Windows caption-button handling activate the native Snap Layout flyout
            // and issue the normal maximize/restore system command on click.
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        WM_NCMOUSELEAVE => {
            DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        WM_NCDESTROY => {
            RESTORES.with(|all| { all.borrow_mut().remove(&(hwnd as usize)); });
            RemoveWindowSubclass(hwnd, snap_proc, id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}
