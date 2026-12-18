//! Private, fail-closed signal from a launcher-owned Windows viewer.
//! The caller owns connection-round ordering; this signal is informational only.

const PREFIX: &str = "Local\\TopoBlazer.RustDesk.";

fn valid_event_name(name: &str) -> bool {
    let Some(id) = name.strip_prefix(PREFIX) else { return false; };
    let b = id.as_bytes();
    if b.len() != 36 { return false; }
    for (i, byte) in b.iter().enumerate() {
        if [8, 13, 18, 23].contains(&i) {
            if *byte != b'-' { return false; }
        } else if !byte.is_ascii_hexdigit() { return false; }
    }
    b[14] == b'4' && matches!(b[19], b'8' | b'9' | b'a' | b'b' | b'A' | b'B')
}

#[cfg(windows)]
mod windows {
    use super::valid_event_name;
    use std::ffi::c_void;
    type Handle = *mut c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> Handle;
        fn SetEvent(event: Handle) -> i32;
        fn ResetEvent(event: Handle) -> i32;
        fn CloseHandle(event: Handle) -> i32;
    }
    const EVENT_MODIFY_STATE: u32 = 0x0002;
    pub struct DirectSessionEvent(Handle);
    unsafe impl Send for DirectSessionEvent {}
    impl DirectSessionEvent {
        pub fn from_launcher() -> Option<Self> {
            let value = std::env::var("RUSTDESK_DIRECT_SESSION_EVENT").ok();
            // Do not pass the launcher's signal to viewer-created descendants.
            std::env::remove_var("RUSTDESK_DIRECT_SESSION_EVENT");
            let name = value?;
            if !valid_event_name(&name) { return None; }
            let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            let handle = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide.as_ptr()) };
            if handle.is_null() { None } else { Some(Self(handle)) }
        }
        pub fn confirmed(&self) { unsafe { SetEvent(self.0); } }
        pub fn disconnected(&self) { unsafe { ResetEvent(self.0); } }
    }
    impl Drop for DirectSessionEvent {
        fn drop(&mut self) { unsafe { ResetEvent(self.0); CloseHandle(self.0); } }
    }
}
#[cfg(windows)] pub use windows::DirectSessionEvent;

#[cfg(test)]
mod tests {
    use super::valid_event_name;
    #[cfg(windows)]
    fn fixture_name() -> String {
        use std::sync::atomic::{AtomicUsize,Ordering};
        static NEXT: AtomicUsize=AtomicUsize::new(0);
        let n=NEXT.fetch_add(1,Ordering::Relaxed);
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        format!("Local\\TopoBlazer.RustDesk.{:08x}-{:04x}-4abc-8def-{:012x}", std::process::id(), n & 0xffff, now & 0xffffffffffff)
    }
    #[cfg(windows)]
    fn child_test_name() -> String {
        let module=module_path!().split_once("::").map(|(_,rest)|rest).unwrap_or(module_path!());
        format!("{}::child_process_fixture",module)
    }
    #[test] fn accepts_only_scoped_v4_event_names() {
        assert!(valid_event_name("Local\\TopoBlazer.RustDesk.12345678-1234-4abc-8def-123456789abc"));
        assert!(!valid_event_name("Global\\TopoBlazer.RustDesk.12345678-1234-4abc-8def-123456789abc"));
        assert!(!valid_event_name("Local\\TopoBlazer.RustDesk.12345678-1234-1abc-8def-123456789abc"));
        assert!(!valid_event_name("Local\\TopoBlazer.RustDesk.12345678-1234-4abc-7def-123456789abc"));
        assert!(!valid_event_name("Local\\TopoBlazer.RustDesk.invalid"));
    }
    #[cfg(windows)]
    #[test] fn signals_and_clears_a_real_manual_reset_event() {
        use std::{ffi::c_void,process::{Command,Stdio},os::windows::process::CommandExt,time::{Duration,Instant}};
        #[link(name="kernel32")]
        extern "system" {
            fn CreateEventW(attrs: *mut c_void, manual: i32, initial: i32, name: *const u16) -> *mut c_void;
            fn WaitForSingleObject(event: *mut c_void, millis: u32) -> u32;
            fn CloseHandle(event: *mut c_void) -> i32;
            fn GetLastError() -> u32;
        }
        let name=fixture_name();
        let wide:Vec<u16>=name.encode_utf16().chain(std::iter::once(0)).collect();
        let parent=unsafe { CreateEventW(std::ptr::null_mut(),1,0,wide.as_ptr()) };
        let already_exists=unsafe { GetLastError() } == 183;
        assert!(!parent.is_null() && !already_exists);
        assert_eq!(unsafe { WaitForSingleObject(parent,0) },258);
        let mut child=Command::new(std::env::current_exe().unwrap())
            .args(["--exact",child_test_name().as_str()]).creation_flags(0x08000000)
            .env("RUSTDESK_TEST_EVENT_CHILD","yes").env("RUSTDESK_TEST_AUTHENTICATED","sequence")
            .env("RUSTDESK_DIRECT_SESSION_EVENT",&name)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let deadline=Instant::now()+Duration::from_secs(5);
        while child.try_wait().unwrap().is_none() && Instant::now()<deadline { std::thread::sleep(Duration::from_millis(10)); }
        if child.try_wait().unwrap().is_none() { let _=child.kill(); let _=child.wait(); panic!("fixture timed out"); }
        assert!(child.wait().unwrap().success(),"child event sequence failed");
        assert_eq!(unsafe { WaitForSingleObject(parent,0) },258);
        unsafe { CloseHandle(parent); }
    }

    #[cfg(windows)]
    #[test] fn child_process_fixture() {
        if std::env::var("RUSTDESK_TEST_EVENT_CHILD").ok().as_deref() != Some("yes") { return; }
        use std::ffi::c_void;
        #[link(name="kernel32")]
        extern "system" {
            fn OpenEventW(access:u32,inherit:i32,name:*const u16)->*mut c_void;
            fn WaitForSingleObject(event:*mut c_void,millis:u32)->u32;
            fn CloseHandle(event:*mut c_void)->i32;
        }
        let name=std::env::var("RUSTDESK_DIRECT_SESSION_EVENT").unwrap();
        let wide:Vec<u16>=name.encode_utf16().chain(std::iter::once(0)).collect();
        let observer=unsafe { OpenEventW(0x00100000,0,wide.as_ptr()) };
        assert!(!observer.is_null());
        let event=super::DirectSessionEvent::from_launcher().expect("open isolated event");
        assert!(std::env::var_os("RUSTDESK_DIRECT_SESSION_EVENT").is_none());
        if std::env::var("RUSTDESK_TEST_AUTHENTICATED").ok().as_deref() == Some("sequence") {
            assert_eq!(unsafe { WaitForSingleObject(observer,0) },258);
            event.confirmed(); assert_eq!(unsafe { WaitForSingleObject(observer,0) },0);
            event.disconnected(); assert_eq!(unsafe { WaitForSingleObject(observer,0) },258);
            event.confirmed(); drop(event);
            assert_eq!(unsafe { WaitForSingleObject(observer,0) },258);
            unsafe { CloseHandle(observer); }
            return;
        }
        if std::env::var("RUSTDESK_TEST_AUTHENTICATED").ok().as_deref() == Some("yes") {
            event.confirmed();
            // Model abrupt viewer death: destructors do not run.
            std::process::exit(0);
        }
        // Model rejected authentication: no confirmation is sent.
        unsafe { CloseHandle(observer); }
    }

    #[cfg(windows)]
    #[test] fn separate_child_events_fail_closed_and_abrupt_exit_requires_liveness_check() {
        use std::{ffi::c_void,process::{Command,Stdio},time::{Duration,Instant}};
        use std::os::windows::process::CommandExt;
        #[link(name="kernel32")]
        extern "system" {
            fn CreateEventW(attrs:*mut c_void,manual:i32,initial:i32,name:*const u16)->*mut c_void;
            fn WaitForSingleObject(event:*mut c_void,millis:u32)->u32;
            fn CloseHandle(event:*mut c_void)->i32;
            fn GetLastError()->u32;
        }
        let names=[fixture_name(),fixture_name()];
        let mut handles=Vec::new();
        for name in &names {
            let wide:Vec<u16>=name.encode_utf16().chain(std::iter::once(0)).collect();
            let h=unsafe { CreateEventW(std::ptr::null_mut(),1,0,wide.as_ptr()) };
            let already_exists=unsafe { GetLastError() } == 183;
            assert!(!h.is_null() && !already_exists); handles.push(h);
        }
        let mut children=Vec::new();
        for (i,name) in names.iter().enumerate() {
            let mut cmd=Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact",child_test_name().as_str()])
                .creation_flags(0x08000000)
                .env("RUSTDESK_TEST_EVENT_CHILD","yes")
                .env("RUSTDESK_TEST_AUTHENTICATED",if i==0 {"yes"} else {"no"})
                .env("RUSTDESK_DIRECT_SESSION_EVENT",name)
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            children.push(cmd.spawn().unwrap());
        }
        let deadline=Instant::now()+Duration::from_secs(5);
        for child in &mut children {
            while child.try_wait().unwrap().is_none() && Instant::now()<deadline { std::thread::sleep(Duration::from_millis(10)); }
            if child.try_wait().unwrap().is_none() { let _=child.kill(); let _=child.wait(); panic!("fixture timed out"); }
            assert!(child.wait().unwrap().success(), "child fixture failed");
        }
        let confirmed=unsafe { WaitForSingleObject(handles[0],0) };
        let rejected=unsafe { WaitForSingleObject(handles[1],0) };
        for h in handles { unsafe { CloseHandle(h); } }
        assert_eq!(confirmed,0,"abrupt exit leaves a signaled event: launcher must check child liveness");
        assert_eq!(rejected,258,"rejected login must not signal");
    }
}
