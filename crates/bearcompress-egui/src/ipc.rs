//! Single-instance IPC: secondary instances send paths to the primary over localhost TCP.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const IPC_PORT: u16 = 38421;

fn ipc_addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], IPC_PORT))
}

pub enum InstanceRole {
    Primary(mpsc::Receiver<PathBuf>),
}

/// Bind the IPC port or forward to an existing instance and exit the process.
pub fn init() -> InstanceRole {
    match TcpListener::bind(ipc_addr()) {
        Ok(listener) => {
            let _ = listener.set_nonblocking(true);
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || accept_loop(listener, tx));
            InstanceRole::Primary(rx)
        }
        Err(_) => {
            forward_to_primary(std::env::args().nth(1).as_deref());
            std::process::exit(0);
        }
    }
}

fn accept_loop(listener: TcpListener, tx: mpsc::Sender<PathBuf>) {
    loop {
        for stream in listener.incoming().flatten() {
            if let Some(path) = read_path(stream) {
                let _ = tx.send(path);
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn read_path(mut stream: TcpStream) -> Option<PathBuf> {
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).ok()?;
    if n == 0 {
        return Some(PathBuf::new());
    }
    let text = String::from_utf8_lossy(&buf[..n]);
    let path = text.trim();
    if path.is_empty() {
        Some(PathBuf::new())
    } else {
        Some(PathBuf::from(path))
    }
}

fn forward_to_primary(path: Option<&str>) {
    let Ok(mut stream) = TcpStream::connect(ipc_addr()) else {
        return;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let payload = match path {
        Some(p) if std::path::Path::new(p).exists() => p,
        _ => "",
    };
    let _ = stream.write_all(payload.as_bytes());
}
