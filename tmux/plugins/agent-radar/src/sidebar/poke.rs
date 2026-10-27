use crate::state::{is_symlink, secure_dir};
use crate::Config;
use std::fs;
use std::io;
use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

/// macOS limits Unix socket paths to 104 bytes.
const MAX_SOCKET_PATH: usize = 100;

fn directory(config: &Config) -> PathBuf {
    config.state_dir.join(".sidebars")
}

/// Wakes running sidebars so they rescan at once instead of on their next poll.
pub struct Listener {
    path: PathBuf,
    wakes: Receiver<()>,
}

impl Listener {
    pub fn bind(config: &Config) -> Option<Self> {
        let directory = directory(config);
        secure_dir(&directory).ok()?;
        let path = directory.join(format!("{}.sock", std::process::id()));
        if path.as_os_str().len() > MAX_SOCKET_PATH {
            return None;
        }
        let _ = fs::remove_file(&path);
        let socket = UnixDatagram::bind(&path).ok()?;
        let (sender, wakes) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buffer = [0; 8];
            while socket.recv(&mut buffer).is_ok() {
                if sender.send(()).is_err() {
                    break;
                }
            }
        });
        Some(Self { path, wakes })
    }

    /// True when at least one wake arrived since the last call.
    pub fn take(&self) -> bool {
        let mut woken = false;
        while self.wakes.try_recv().is_ok() {
            woken = true;
        }
        woken
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub fn poke(config: &Config) {
    let Ok(entries) = fs::read_dir(directory(config)) else {
        return;
    };
    let Ok(sender) = UnixDatagram::unbound() else {
        return;
    };
    let _ = sender.set_nonblocking(true);
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.extension().is_none_or(|extension| extension != "sock") || is_symlink(&path) {
            continue;
        }
        match sender.send_to(b"r", &path) {
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                ) =>
            {
                let _ = fs::remove_file(&path);
            }
            _ => {}
        }
    }
}
