use serde_json::json;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct RpcStatus {
    pub connected: bool,
    pub details: String,
    pub state_line: String,
    pub last_error: Option<String>,
}

pub struct DiscordRpcDaemon {
    app_id: String,
    stream: Option<UnixStream>,
    handshaked: bool,
    pub status: RpcStatus,
}

impl DiscordRpcDaemon {
    pub fn new(app_id: String) -> Self {
        Self {
            app_id,
            stream: None,
            handshaked: false,
            status: RpcStatus {
                connected: false,
                details: String::new(),
                state_line: String::new(),
                last_error: None,
            },
        }
    }

    fn ipc_paths() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
            for i in 0..10 {
                paths.push(PathBuf::from(format!("{}/discord-ipc-{}", runtime, i)));
            }
        }
        for i in 0..10 {
            paths.push(PathBuf::from(format!("/tmp/discord-ipc-{}", i)));
        }
        paths
    }

    fn write_frame(stream: &mut UnixStream, opcode: u32, payload: &str) -> Result<(), String> {
        let bytes = payload.as_bytes();
        let len = bytes.len() as u32;
        let mut buf = Vec::with_capacity(8 + bytes.len());
        buf.extend_from_slice(&opcode.to_le_bytes());
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(bytes);
        stream.write_all(&buf).map_err(|e| e.to_string())
    }

    pub fn connect(&mut self) -> Result<(), String> {
        if self.stream.is_some() && self.handshaked {
            return Ok(());
        }
        for p in Self::ipc_paths() {
            if let Ok(mut stream) = UnixStream::connect(&p) {
                let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
                let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
                let handshake = json!({ "v": 1, "client_id": self.app_id }).to_string();
                Self::write_frame(&mut stream, 0, &handshake)?;
                let mut tmp = [0u8; 256];
                let _ = stream.read(&mut tmp);
                self.stream = Some(stream);
                self.handshaked = true;
                self.status.connected = true;
                self.status.last_error = None;
                return Ok(());
            }
        }
        self.status.connected = false;
        let err = "Discord IPC socket not found (is Discord running?)".to_string();
        self.status.last_error = Some(err.clone());
        Err(err)
    }

    pub fn update_presence(
        &mut self,
        job_name: &str,
        session_str: &str,
        job_total_str: &str,
        record_total_str: &str,
    ) {
        let details = format!("Clocked in; spent {} on {} this session", session_str, job_name);
        let state_line = format!("{} total on {}, {} on record", job_total_str, job_name, record_total_str);
        self.status.details = details.clone();
        self.status.state_line = state_line.clone();

        if let Err(e) = self.connect() {
            self.status.last_error = Some(e);
            return;
        }

        let payload = json!({
            "cmd": "SET_ACTIVITY",
            "args": {
                "pid": std::process::id(),
                "activity": {
                    "details": details,
                    "state": state_line,
                }
            },
            "nonce": format!("clocker-{}", chrono::Utc::now().timestamp_millis())
        })
        .to_string();

        if let Some(stream) = self.stream.as_mut() {
            if let Err(e) = Self::write_frame(stream, 1, &payload) {
                self.stream = None;
                self.handshaked = false;
                self.status.connected = false;
                self.status.last_error = Some(e);
            }
        }
    }

    pub fn disconnect(&mut self) {
        self.stream = None;
        self.handshaked = false;
        self.status.connected = false;
    }
}

