use std::ffi::c_void;

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceGetMatchingService(master_port: u32, matching: *mut c_void) -> u32;
    fn IOServiceMatching(name: *const std::ffi::c_char) -> *mut c_void;
    fn IOServiceOpen(service: u32, owning_task: u32, type_: u32, connect: *mut u32) -> i32;
    fn IOConnectCallScalarMethod(
        connect: u32,
        selector: u32,
        input: *const u64,
        input_count: u32,
        output: *mut u64,
        output_count: *mut u32,
    ) -> i32;
    fn IOServiceClose(connect: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
    static mach_task_self_: u32;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGGetOnlineDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayIsBuiltin(id: u32) -> u32;
}

pub fn set(on: bool) -> Result<(), String> {
    unsafe {
        let service = IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr()));
        if service == 0 {
            return Err("IOServiceGetMatchingService returned 0".into());
        }

        let mut conn = 0;
        let open = IOServiceOpen(service, mach_task_self_, 0, &mut conn);
        let result = if open != 0 {
            Err(format!("IOServiceOpen failed: {open}"))
        } else {
            let input = u64::from(on);
            let mut output_count = 0;
            let call = IOConnectCallScalarMethod(
                conn,
                12,
                &input,
                1,
                std::ptr::null_mut(),
                &mut output_count,
            );
            let close = IOServiceClose(conn);
            if call != 0 {
                Err(format!("IOConnectCallScalarMethod failed: {call}"))
            } else if close != 0 {
                Err(format!("IOServiceClose failed: {close}"))
            } else {
                Ok(())
            }
        };
        let release = IOObjectRelease(service);
        result?;
        if release != 0 {
            return Err(format!("IOObjectRelease failed: {release}"));
        }
        Ok(())
    }
}

/// True when a display other than the built-in one is online.
pub fn external_display() -> bool {
    let mut ids = [0u32; 32];
    let mut count = 0;
    // A failed query counts as no external display, so the flag still gets cleared.
    unsafe {
        CGGetOnlineDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) == 0
            && ids[..(count as usize).min(ids.len())]
                .iter()
                .any(|&id| CGDisplayIsBuiltin(id) == 0)
    }
}

pub fn release() -> Result<(), String> {
    // macOS owns this flag while an external display is online; clearing it can sleep a docked Mac.
    if external_display() {
        return Ok(());
    }
    set(false)
}

pub fn hold() {
    use std::io::Read;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    unsafe extern "C" {
        fn signal(sig: i32, handler: usize) -> usize;
    }
    unsafe {
        for sig in [1, 2, 15] {
            signal(sig, 1);
        }
    }

    let lock = Arc::new(Mutex::new(()));
    let loop_lock = Arc::clone(&lock);
    let reported = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let loop_reported = Arc::clone(&reported);
    thread::spawn(move || loop {
        {
            let _guard = loop_lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(error) = set(true) {
                if !loop_reported.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    eprintln!("heartbii: {error}");
                }
            }
        }
        thread::sleep(Duration::from_secs(1));
    });

    let mut buf = [0u8; 64];
    while matches!(std::io::stdin().read(&mut buf), Ok(n) if n > 0) {}
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    if let Err(error) = release() {
        eprintln!("heartbii: {error}");
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "sets and clears the real lid flag; run with `cargo test -- --ignored`, lid open, heartbii quit"]
    fn set_then_release() {
        super::set(true).unwrap();
        super::release().unwrap();
    }
}
