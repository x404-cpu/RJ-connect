//! Blocking, per-session Windows binding for the native jmuSupplicant engine.

use std::{
    any::Any,
    ffi::{c_char, c_int, c_void, CString},
    panic::{catch_unwind, resume_unwind, AssertUnwindSafe},
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Started,
    Identity,
    Challenge,
    Online,
    Heartbeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Rejected,
    Timeout,
    Disconnected,
    Adapter,
    Driver,
    InvalidInput,
    Other,
}

// Keep these declarations and numeric mappings in sync with windows/jmu.h.
// Only integers cross the ABI so a bad discriminant cannot cause undefined behavior.
unsafe extern "C" {
    fn jmu_check(guid: *const c_char) -> c_int;
    fn jmu_authenticate(
        guid: *const c_char,
        account: *const u8,
        account_len: usize,
        password: *const u8,
        password_len: usize,
        service: u8,
        callback: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
        context: *mut c_void,
    ) -> c_int;
}

fn result(code: c_int) -> Result<(), Error> {
    Err(match code {
        0 => return Ok(()),
        1 => Error::Rejected,
        2 => Error::Timeout,
        3 => Error::Disconnected,
        4 => Error::Adapter,
        5 => Error::Driver,
        6 => Error::InvalidInput,
        _ => Error::Other,
    })
}

fn guid(adapter: &str) -> Result<CString, Error> {
    #[cfg(target_os="linux")]
    let valid = (1..16).contains(&adapter.len()) && !adapter.contains(['/',':']);
    #[cfg(windows)]
    let valid = adapter.len() == 38
        && adapter.bytes().enumerate().all(|(i, byte)| match i {
            0 => byte == b'{',
            9 | 14 | 19 | 24 => byte == b'-',
            37 => byte == b'}',
            _ => byte.is_ascii_hexdigit(),
        });
    if !valid {
        return Err(Error::InvalidInput);
    }
    CString::new(adapter).map_err(|_| Error::InvalidInput)
}

struct Callbacks<'a> {
    cancel: &'a AtomicBool,
    report: &'a mut dyn FnMut(Event),
    panic: Option<Box<dyn Any + Send>>,
}

unsafe extern "C" fn on_event(context: *mut c_void, code: c_int) -> c_int {
    // SAFETY: jmu_authenticate calls us synchronously, never concurrently,
    // and retains neither the context nor this callback after returning.
    let callbacks = unsafe { &mut *context.cast::<Callbacks<'_>>() };
    if callbacks.cancel.load(Ordering::Acquire) || callbacks.panic.is_some() {
        return 1;
    }
    let event = match code {
        0 => return 0, // cancellation poll
        1 => Event::Started,
        2 => Event::Identity,
        3 => Event::Challenge,
        4 => Event::Online,
        5 => Event::Heartbeat,
        _ => return 0,
    };
    // Let C release the adapter and wipe its buffers before resuming the panic.
    if let Err(panic) = catch_unwind(AssertUnwindSafe(|| (callbacks.report)(event))) {
        callbacks.panic = Some(panic);
        return 1;
    }
    callbacks.cancel.load(Ordering::Acquire).into()
}

/// Opens the specified physical Ethernet adapter and installs an EAPOL filter.
/// No authentication frames are sent. The adapter GUID must include braces.
pub fn check(adapter: &str) -> Result<(), Error> {
    let guid = guid(adapter)?;
    // SAFETY: guid stays alive and NUL-terminated throughout this synchronous call.
    result(unsafe { jmu_check(guid.as_ptr()) })
}

/// Blocks until cancelled or disconnected. The caller owns reconnection policy.
/// Service numbers follow the console client (0 校园网, 1 联通, 2 移动, 3 电信).
/// Credentials must each fit in 1–64 bytes when encoded in CP936.
pub fn authenticate(
    adapter: &str,
    account: &str,
    password: &str,
    service: u8,
    cancel: &AtomicBool,
    mut report: impl FnMut(Event),
) -> Result<(), Error> {
    let guid = guid(adapter)?;
    if service > 3
        || [account, password]
            .iter()
            .any(|s| s.is_empty() || s.len() > 256 || s.chars().any(char::is_control))
    {
        return Err(Error::InvalidInput);
    }
    let mut callbacks = Callbacks {
        cancel,
        report: &mut report,
        panic: None,
    };
    // SAFETY: Rust owns all buffers and the callback state for the duration of
    // this call. Credentials are passed with byte lengths, without C-string copies.
    let code = unsafe {
        jmu_authenticate(
            guid.as_ptr(),
            account.as_ptr(),
            account.len(),
            password.as_ptr(),
            password.len(),
            service,
            on_event,
            std::ptr::from_mut(&mut callbacks).cast(),
        )
    };
    if let Some(panic) = callbacks.panic {
        resume_unwind(panic);
    }
    result(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os="linux")] const ABSENT: &str = "rj-absent";
    #[cfg(windows)]
    const ABSENT: &str = "{00000000-0000-0000-0000-000000000000}";

    #[test]
    #[cfg(windows)]
    fn only_braced_adapter_guids_are_accepted() {
        assert_eq!(guid(ABSENT).unwrap().to_str().unwrap(), ABSENT);
        for name in [
            "",
            "以太网",
            "24",
            &ABSENT[1..37],
            &ABSENT.replace('0', "z"),
        ] {
            assert_eq!(check(name), Err(Error::InvalidInput));
        }
        assert_eq!(check(ABSENT), Err(Error::Adapter));
    }

    #[test]
    fn strict_gbk_and_service_validation_happen_before_open() {
        let run = |password: &str, service| {
            authenticate(
                ABSENT,
                "示例",
                password,
                service,
                &AtomicBool::new(false),
                |_| panic!(),
            )
        };
        for invalid in ["", "a\0b", "a\nb", "𠀀", &"x".repeat(65), &"中".repeat(33)] {
            assert_eq!(run(invalid, 1), Err(Error::InvalidInput));
        }
        assert_eq!(run("sample", 4), Err(Error::InvalidInput));
        assert_eq!(run(&"中".repeat(32), 1), Err(Error::Adapter));
    }

    #[test]
    fn already_cancelled_never_opens_the_adapter() {
        let result = authenticate(
            ABSENT,
            "demo",
            "sample",
            1,
            &AtomicBool::new(true),
            |_| panic!(),
        );
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn callback_panics_stop_the_native_loop_before_unwinding() {
        let mut callbacks = Callbacks {
            cancel: &AtomicBool::new(false),
            report: &mut |e| {
                assert_eq!(e, Event::Online);
                panic!("callback");
            },
            panic: None,
        };
        let ptr = std::ptr::from_mut(&mut callbacks).cast();
        // SAFETY: the test retains exclusive access to the context on this thread.
        assert_eq!(unsafe { on_event(ptr, 4) }, 1);
        assert!(callbacks.panic.is_some());
    }
}
