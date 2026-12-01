use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

use tauri::AppHandle;

#[cfg(unix)]
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(unix)]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(unix)]
use std::sync::Mutex;
#[cfg(unix)]
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;

pub enum SingleInstance {
    Primary(SingleInstanceGuard),
    SecondaryNotified,
}

pub struct SingleInstanceGuard {
    _lock_file: Option<File>,
    #[cfg(unix)]
    socket_path: PathBuf,
    #[cfg(unix)]
    listener: Mutex<Option<UnixListener>>,
    #[cfg(unix)]
    cleaned_up: AtomicBool,
}

impl SingleInstanceGuard {
    pub fn start_listener(&self, app: AppHandle) {
        #[cfg(unix)]
        {
            let listener = self
                .listener
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take();

            let Some(listener) = listener else {
                return;
            };

            let _ = std::thread::Builder::new()
                .name("iport-single-instance".to_string())
                .spawn(move || {
                    for stream in listener.incoming().flatten() {
                        let mut reader = stream;
                        let _ = reader.set_read_timeout(Some(Duration::from_millis(250)));
                        let mut buf = [0u8; 64];
                        let _ = reader.read(&mut buf);
                        crate::tray::show_main_window(&app);
                    }
                });
        }

        #[cfg(not(unix))]
        {
            let _ = app;
        }
    }

    pub fn cleanup(&self) {
        #[cfg(unix)]
        {
            if self.cleaned_up.swap(true, Ordering::AcqRel) {
                return;
            }
            if let Ok(mut guard) = self.listener.lock() {
                guard.take();
            }
            let _ = fs::remove_file(&self.socket_path);
            if let Some(file) = self._lock_file.as_ref() {
                // Explicitly unlock before closing so a concurrent child process briefly
                // inheriting the open file description during fork/posix_spawn (e.g. on macOS)
                // cannot keep the flock alive after this guard is dropped.
                unsafe {
                    libc::flock(file.as_raw_fd(), libc::LOCK_UN);
                }
            }
        }
    }
}

#[cfg(unix)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        self.cleanup();
    }
}

pub fn acquire_single_instance() -> SingleInstance {
    let dir = default_runtime_dir();
    acquire_single_instance_in(&dir)
}

fn default_runtime_dir() -> PathBuf {
    #[cfg(unix)]
    {
        if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
            if !dir.is_empty() {
                return PathBuf::from(dir);
            }
        }
        let uid = unsafe { libc::geteuid() };
        std::env::temp_dir().join(format!("iport-{uid}"))
    }

    #[cfg(windows)]
    {
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            if !dir.is_empty() {
                return PathBuf::from(dir).join("iPort");
            }
        }
        std::env::temp_dir().join("iport")
    }

    #[cfg(not(any(unix, windows)))]
    {
        std::env::temp_dir().join("iport")
    }
}

pub(crate) fn acquire_single_instance_in(dir: &Path) -> SingleInstance {
    let _ = fs::create_dir_all(dir);

    #[cfg(unix)]
    {
        let lock_path = dir.join("iport.lock");
        let socket_path = dir.join("iport.sock");

        let file = match OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
        {
            Ok(f) => f,
            Err(_) => {
                // Fail open if runtime dir is not writable so startup is not blocked.
                return SingleInstance::Primary(SingleInstanceGuard {
                    _lock_file: None,
                    socket_path,
                    listener: Mutex::new(None),
                    cleaned_up: AtomicBool::new(false),
                });
            }
        };

        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::WouldBlock {
                notify_existing_instance(&socket_path);
                return SingleInstance::SecondaryNotified;
            }
        }

        let _ = fs::remove_file(&socket_path);
        let listener = UnixListener::bind(&socket_path).ok();

        SingleInstance::Primary(SingleInstanceGuard {
            _lock_file: Some(file),
            socket_path,
            listener: Mutex::new(listener),
            cleaned_up: AtomicBool::new(false),
        })
    }

    #[cfg(windows)]
    {
        const ERROR_SHARING_VIOLATION: i32 = 32;
        let lock_path = dir.join("iport.lock");
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(&lock_path)
        {
            Ok(file) => SingleInstance::Primary(SingleInstanceGuard {
                _lock_file: Some(file),
            }),
            Err(err) if err.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => {
                SingleInstance::SecondaryNotified
            }
            Err(_) => SingleInstance::Primary(SingleInstanceGuard { _lock_file: None }),
        }
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = dir;
        SingleInstance::Primary(SingleInstanceGuard { _lock_file: None })
    }
}

#[cfg(unix)]
fn notify_existing_instance(socket_path: &Path) {
    for _ in 0..5 {
        if let Ok(mut stream) = UnixStream::connect(socket_path) {
            let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
            let _ = stream.write_all(b"show\n");
            let _ = stream.flush();
            return;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};

    fn unique_test_dir() -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        let seq = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        std::env::temp_dir().join(format!("iport-si-{}-{seq}", std::process::id()))
    }

    #[test]
    fn second_instance_is_rejected_while_primary_holds_lock() {
        let dir = unique_test_dir();

        let first = acquire_single_instance_in(&dir);
        assert!(matches!(first, SingleInstance::Primary(_)));

        let second = acquire_single_instance_in(&dir);
        assert!(matches!(second, SingleInstance::SecondaryNotified));

        drop(first);

        let third = acquire_single_instance_in(&dir);
        assert!(matches!(third, SingleInstance::Primary(_)));

        drop(third);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn explicit_cleanup_releases_lock_and_is_idempotent_across_drop() {
        let dir = unique_test_dir();

        let first = acquire_single_instance_in(&dir);
        let SingleInstance::Primary(first_guard) = first else {
            panic!("expected primary instance");
        };

        // Calling cleanup() early must release the flock immediately even while first_guard
        // still owns the open lock file descriptor.
        first_guard.cleanup();

        let second = acquire_single_instance_in(&dir);
        assert!(matches!(second, SingleInstance::Primary(_)));

        // Dropping the already-cleaned-up guard must be a no-op and leave second's socket intact.
        drop(first_guard);
        assert!(dir.join("iport.sock").exists());

        drop(second);
        let _ = fs::remove_dir_all(&dir);
    }
}
