use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const IPC_MAGIC: &str = "OCTK1";
const IPC_FILENAME: &str = "octoking.ipc";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpcRequest {
    pub module_id: Option<String>,
    pub open_file: Option<PathBuf>,
}

pub struct IpcServerHandle {
    ipc_file: PathBuf,
    port: u16,
    shutdown: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl IpcServerHandle {
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for IpcServerHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let addr: SocketAddr = ([127, 0, 0, 1], self.port).into();
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(100));
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        let _ = fs::remove_file(&self.ipc_file);
    }
}

pub fn try_forward(data_dir: &Path, req: &IpcRequest) -> bool {
    let ipc_file = data_dir.join(IPC_FILENAME);
    let Ok(port_str) = fs::read_to_string(&ipc_file) else {
        return false;
    };
    let Ok(port) = port_str.trim().parse::<u16>() else {
        return false;
    };
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    let Ok(payload) = serde_json::to_string(req) else {
        return false;
    };
    let msg = format!("{IPC_MAGIC}\n{payload}\n");
    if stream.write_all(msg.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }
    let _ = stream.shutdown(Shutdown::Write);

    let mut reader = BufReader::new(stream);
    let mut ack = String::new();
    match reader.read_line(&mut ack) {
        Ok(n) if n > 0 && ack.trim() == "OK" => true,
        _ => false,
    }
}

pub fn start_listener(
    data_dir: &Path,
    egui_ctx: egui::Context,
) -> Option<(IpcServerHandle, mpsc::Receiver<IpcRequest>)> {
    fs::create_dir_all(data_dir).ok()?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let ipc_file = data_dir.join(IPC_FILENAME);
    fs::write(&ipc_file, port.to_string()).ok()?;

    let (tx, rx) = mpsc::channel();
    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_flag = Arc::clone(&shutdown);

    let thread = thread::Builder::new()
        .name("octoking-ipc".to_string())
        .spawn(move || {
            for incoming in listener.incoming() {
                if shutdown_flag.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = incoming else {
                    break;
                };
                if shutdown_flag.load(Ordering::SeqCst) {
                    break;
                }
                if handle_connection(stream, &tx) {
                    egui_ctx.request_repaint();
                }
            }
        })
        .ok()?;

    Some((
        IpcServerHandle {
            ipc_file,
            port,
            shutdown,
            thread: Some(thread),
        },
        rx,
    ))
}

fn handle_connection(mut stream: TcpStream, tx: &mpsc::Sender<IpcRequest>) -> bool {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));

    let Ok(cloned) = stream.try_clone() else {
        return false;
    };
    let mut reader = BufReader::new(cloned);
    let mut magic = String::new();
    if reader.read_line(&mut magic).is_err() || magic.trim() != IPC_MAGIC {
        return false;
    }

    let mut json_line = String::new();
    if reader.read_line(&mut json_line).is_err() {
        return false;
    }

    let Ok(req) = serde_json::from_str::<IpcRequest>(json_line.trim()) else {
        return false;
    };

    if tx.send(req).is_err() {
        return false;
    }
    let _ = stream.write_all(b"OK\n");
    let _ = stream.flush();
    true
}
