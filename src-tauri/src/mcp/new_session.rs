//! A process that must not depend on the terminal Oxbow or its bridge was started from.

use std::os::unix::process::CommandExt as _;
use std::process::Command;

/// Makes `command` start in a session of its own, with no controlling terminal. A new process group alone is not
/// enough: it would be a background group of that terminal, stopped as soon as it touches it.
pub fn new_session(command: &mut Command) {
    // SAFETY: the closure runs between fork and exec, where only async-signal-safe calls are allowed. `setsid` is
    // one, and reading errno allocates nothing.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_process_leads_its_own_session() {
        let mut command = Command::new("sleep");
        command.arg("5");
        new_session(&mut command);

        let mut child = command.spawn().unwrap();
        let pid = libc::pid_t::try_from(child.id()).unwrap();
        // SAFETY: `getsid` only reads the session of a process id.
        let session = unsafe { libc::getsid(pid) };
        child.kill().unwrap();
        child.wait().unwrap();

        assert_eq!(session, pid);
    }
}
