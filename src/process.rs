// Copyright 2023 System76 <info@system76.com>
// SPDX-License-Identifier: MPL-2.0

#[cfg(all(feature = "smol", not(feature = "tokio")))]
use smol::io::AsyncReadExt;
use std::io;
use std::os::fd::OwnedFd;
use std::process::{Command, Stdio, exit};
#[cfg(feature = "tokio")]
use tokio::io::AsyncReadExt;

/// Errors that can occur when spawning a detached process.
#[derive(Debug, thiserror::Error)]
pub enum SpawnError {
    #[error("failed to create pipe: {0}")]
    Pipe(io::Error),
    #[error("fork failed: {0}")]
    Fork(io::Error),
    #[error("failed to read child PID from pipe")]
    PipeRead,
}

async fn read_from_pipe(read: OwnedFd) -> Option<u32> {
    #[cfg(feature = "tokio")]
    {
        let mut read = tokio::net::unix::pipe::Receiver::from_owned_fd(read).unwrap();
        return read.read_u32().await.ok();
    }

    #[cfg(all(feature = "smol", not(feature = "tokio")))]
    {
        let mut read = smol::Async::new(std::fs::File::from(read)).unwrap();
        let mut bytes = [0; 4];
        read.read_exact(&mut bytes).await.ok()?;
        return Some(u32::from_be_bytes(bytes));
    }

    #[cfg(not(any(feature = "tokio", feature = "smol")))]
    {
        use rustix::fd::AsFd;
        let mut bytes = [0u8; 4];
        rustix::io::read(&read, &mut bytes).ok()?;
        return Some(u32::from_be_bytes(bytes));
    }
}

/// Performs a double fork with setsid to spawn and detach a command.
///
/// Returns `Ok(pid)` on success, or a structured [`SpawnError`] on failure.
/// Uses `tracing::error!` for logging (matching cosmic-comp's logging patterns)
/// instead of raw `println!`.
#[cold]
pub async fn spawn(mut command: Command) -> Result<u32, SpawnError> {
    // NOTE: Windows platform is not supported
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    // Handle Linux
    #[cfg(all(unix, not(target_os = "macos")))]
    let (read, write) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)
        .map_err(|e| SpawnError::Pipe(e.into()))?;

    // Handle macOS
    #[cfg(target_os = "macos")]
    let (read, write) = rustix::pipe::pipe()
        .map_err(|e| SpawnError::Pipe(e.into()))?;

    match unsafe { libc::fork() } {
        // Parent process
        1.. => {
            // Drop copy of write end, then read PID from pipe
            drop(write);
            let pid = read_from_pipe(read).await.ok_or(SpawnError::PipeRead)?;
            // wait to prevent zombie
            _ = rustix::process::wait(rustix::process::WaitOptions::empty());
            Ok(pid)
        }

        // Child process
        0 => {
            let _res = rustix::process::setsid();
            if let Ok(child) = command.spawn() {
                // Write PID to pipe
                let _ = rustix::io::write(write, &child.id().to_be_bytes());
            }

            exit(0)
        }

        ..=-1 => {
            let err = io::Error::last_os_error();
            tracing::error!("failed to fork and spawn command: {err}");
            Err(SpawnError::Fork(err))
        }
    }
}

/// Legacy compatibility wrapper that returns `Option<u32>`.
/// Prefer [`spawn`] for new code.
#[cold]
pub async fn spawn_compat(command: Command) -> Option<u32> {
    spawn(command).await.ok()
}
