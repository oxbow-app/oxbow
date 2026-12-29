//! Which Windows user a process runs as, as the text form of its SID (`S-1-5-21-…`): the user the MCP pipe is
//! restricted to, and the one the bridge expects behind it.

use std::ffi::c_void;
use std::io;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::core::PWSTR;

/// The user this process runs as.
pub fn current() -> io::Result<String> {
    // SAFETY: the pseudo handle of the current process needs no closing and is always valid.
    of_process_handle(unsafe { GetCurrentProcess() })
}

/// The user the process `pid` runs as.
pub fn of_process(pid: u32) -> io::Result<String> {
    // SAFETY: a plain call; a failure returns a null handle, checked below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let user = of_process_handle(process);
    // SAFETY: `process` is a handle this function opened and nothing else closes.
    unsafe { CloseHandle(process) };
    user
}

fn of_process_handle(process: HANDLE) -> io::Result<String> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `token` is a valid place for the handle; it is only used when the call succeeds.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let user = of_token(token);
    // SAFETY: `token` was opened above and nothing else closes it.
    unsafe { CloseHandle(token) };
    user
}

fn of_token(token: HANDLE) -> io::Result<String> {
    let mut size = 0u32;
    // SAFETY: a null buffer of length 0 only asks for the size, which the call writes to `size`.
    unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut size) };
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    // A buffer of u64s, so the TOKEN_USER the call writes at its start is aligned.
    let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
    // SAFETY: `buffer` holds at least `size` bytes, as the call asked for.
    let filled = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast::<c_void>(),
            size,
            &mut size,
        )
    };
    if filled == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call filled the start of `buffer` with a TOKEN_USER, and `buffer` outlives this borrow.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text: PWSTR = std::ptr::null_mut();
    // SAFETY: `sid` points into `buffer`, still alive; the call allocates `text`, freed below.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `text` is the NUL-terminated string the call allocated.
    let length = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
    // SAFETY: the first `length` characters of `text` were just counted.
    let converted = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
    // SAFETY: `text` came from ConvertSidToStringSidW, which asks for LocalFree.
    unsafe { LocalFree(text.cast::<c_void>()) };
    Ok(converted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_and_its_pid_are_the_same_user() {
        let user = current().unwrap();
        assert!(user.starts_with("S-1-"), "{user}");
        assert_eq!(of_process(std::process::id()).unwrap(), user);
    }
}
