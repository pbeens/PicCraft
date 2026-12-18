//! Only one PicCraft runs at a time: two would write the same settings files.
//!
//! The first copy holds a lock on a file in the settings folder, which the system releases even
//! after a crash, and listens on the loopback interface. A later launch finds the lock taken,
//! hands over the photo it was asked to open, and quits. The port and a random token are kept in
//! a file only this user can read, so nothing else can make the app open files.

use std::collections::hash_map::RandomState;
use std::fs::{File, OpenOptions, TryLockError};
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const LOCK_FILE: &str = "instance.lock";
const PORT_FILE: &str = "instance.port";
/// How long to keep trying: the running copy may only just have started.
const HAND_OVER_FOR: Duration = Duration::from_secs(5);
const WAIT: Duration = Duration::from_secs(2);

/// What a later launch asked for: a photo to open, or just to show the window.
pub type Request = Option<PathBuf>;

pub enum Start {
    /// This is the copy that runs. `None` if the system can't lock files here.
    Run(Option<Instance>),
    /// Another copy is running and has taken the request.
    HandedOver,
    /// Another copy is running but didn't answer.
    NoAnswer,
}

pub struct Instance {
    _lock: File,
    requests: Arc<Mutex<Vec<Request>>>,
    ctx: Arc<OnceLock<egui::Context>>,
}

impl Instance {
    /// Lets later launches wake the window.
    pub fn wake_with(&self, ctx: egui::Context) {
        let _ = self.ctx.set(ctx);
    }

    pub fn take_requests(&self) -> Vec<Request> {
        self.requests.lock().map(|mut r| std::mem::take(&mut *r)).unwrap_or_default()
    }
}

/// The folder for the lock: the same one that holds the settings.
pub fn default_folder() -> Option<PathBuf> {
    crate::model::AppConfig::config_path().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Whether another copy holds the lock right now.
#[cfg(target_os = "macos")]
pub fn is_running(folder: &Path) -> bool {
    let lock = OpenOptions::new().read(true).write(true).open(folder.join(LOCK_FILE));
    matches!(lock.map(|l| l.try_lock()), Ok(Err(TryLockError::WouldBlock)))
}

pub fn start(folder: &Path, photo: Option<&Path>) -> Start {
    // The other copy has its own working folder, so send the full path.
    let photo = photo.map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
    let lock = std::fs::create_dir_all(folder).and_then(|()| {
        OpenOptions::new().create(true).truncate(false).read(true).write(true).open(folder.join(LOCK_FILE))
    });
    let Ok(lock) = lock else {
        return Start::Run(None);
    };
    match lock.try_lock() {
        Ok(()) => Start::Run(listen(folder, lock)),
        Err(TryLockError::WouldBlock) => {
            let until = Instant::now() + HAND_OVER_FOR;
            loop {
                if hand_over(folder, photo.as_deref()).is_some() {
                    return Start::HandedOver;
                }
                if Instant::now() >= until {
                    return Start::NoAnswer;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        Err(TryLockError::Error(_)) => Start::Run(None),
    }
}

fn random_token() -> String {
    let part = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part())
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

fn listen(folder: &Path, lock: File) -> Option<Instance> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let token = random_token();
    let port = listener.local_addr().ok()?.port();
    write_private(&folder.join(PORT_FILE), &format!("{port} {token}")).ok()?;
    let requests: Arc<Mutex<Vec<Request>>> = Arc::default();
    let ctx: Arc<OnceLock<egui::Context>> = Arc::default();
    let (queue, wake) = (Arc::clone(&requests), Arc::clone(&ctx));
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let Some(request) = receive(&mut stream, &token) else {
                continue;
            };
            if let Ok(mut queue) = queue.lock() {
                queue.push(request);
            }
            let _ = stream.write_all(b"ok");
            if let Some(ctx) = wake.get() {
                ctx.request_repaint();
            }
        }
    });
    Some(Instance { _lock: lock, requests, ctx })
}

fn receive(stream: &mut TcpStream, token: &str) -> Option<Request> {
    stream.set_read_timeout(Some(WAIT)).ok()?;
    let mut message = Vec::new();
    stream.take(64 * 1024).read_to_end(&mut message).ok()?;
    let path = message.strip_prefix(token.as_bytes())?.strip_prefix(b"\n")?;
    Some((!path.is_empty()).then(|| path_from_bytes(path)))
}

fn hand_over(folder: &Path, photo: Option<&Path>) -> Option<()> {
    let text = std::fs::read_to_string(folder.join(PORT_FILE)).ok()?;
    let (port, token) = text.split_once(' ')?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port.parse().ok()?)).ok()?;
    stream.set_read_timeout(Some(WAIT)).ok()?;
    stream.write_all(format!("{token}\n").as_bytes()).ok()?;
    if let Some(photo) = photo {
        stream.write_all(&path_to_bytes(photo)).ok()?;
    }
    stream.shutdown(std::net::Shutdown::Write).ok()?;
    let mut answer = [0; 2];
    stream.read_exact(&mut answer).ok()?;
    (&answer == b"ok").then_some(())
}

#[cfg(unix)]
fn path_to_bytes(path: &Path) -> Vec<u8> {
    std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()).to_vec()
}

#[cfg(unix)]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(bytes).into()
}

#[cfg(not(unix))]
fn path_to_bytes(path: &Path) -> Vec<u8> {
    path.to_string_lossy().into_owned().into_bytes()
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    String::from_utf8_lossy(bytes).into_owned().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_launch_hands_its_photo_to_the_first() {
        let folder = std::env::temp_dir().join(format!("piccraft-instance-{}", std::process::id()));
        let Start::Run(Some(first)) = start(&folder, None) else {
            panic!("the first launch should run");
        };
        #[cfg(target_os = "macos")]
        assert!(is_running(&folder));
        let photo = folder.join("a photo.jpg");
        assert!(matches!(start(&folder, Some(&photo)), Start::HandedOver));
        assert!(matches!(start(&folder, None), Start::HandedOver));
        assert_eq!(first.take_requests(), vec![Some(photo), None]);

        // A stranger without the token is ignored.
        let port = std::fs::read_to_string(folder.join(PORT_FILE)).unwrap();
        let port: u16 = port.split_once(' ').unwrap().0.parse().unwrap();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream.write_all(b"guess\n/etc/hosts").unwrap();
        stream.shutdown(std::net::Shutdown::Write).unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        assert!(answer.is_empty());
        assert!(first.take_requests().is_empty());

        // Once the first is gone, the next launch runs.
        drop(first);
        assert!(matches!(start(&folder, None), Start::Run(Some(_))));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
