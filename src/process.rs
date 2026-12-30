use std::{io, process::Command};

pub(crate) fn random_hex<const N: usize>() -> io::Result<String> {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; N];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|error| io::Error::other(error.to_string()))?;
    Ok(bytes
        .into_iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Asks the operating system to terminate the child when the parent dies.
/// `PR_SET_PDEATHSIG` is Linux-only; everywhere else aria2c is shut down explicitly.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn stop_with_parent(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    let parent = std::process::id() as libc::pid_t;
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM, 0, 0, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            if libc::getppid() != parent {
                return Err(io::Error::from_raw_os_error(libc::EPIPE));
            }
            Ok(())
        });
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub(crate) fn stop_with_parent(_command: &mut Command) {}
