use crate::elegant::format_elegant;
use crate::state::State;
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

pub const DEFAULT_DISCORD_APP_ID: &str = "1584042736053395508";
pub const CLOCKER_REPO_URL: &str = "https://github.com/toxichemicals/clocker.git";

#[derive(Debug, Clone)]
pub struct RpcStatus {
    pub connected: bool,
    pub details: String,
    pub state_line: String,
    pub last_error: Option<String>,
}

pub struct DiscordRpcDaemon {
    app_id: String,
    client: Option<DiscordIpcClient>,
    pub status: RpcStatus,
}

impl DiscordRpcDaemon {
    pub fn new(app_id: String) -> Self {
        let resolved_id = if app_id.trim().is_empty() || app_id == "1234567890123456789" {
            DEFAULT_DISCORD_APP_ID.to_string()
        } else {
            app_id
        };

        Self {
            app_id: resolved_id,
            client: None,
            status: RpcStatus {
                connected: false,
                details: String::new(),
                state_line: String::new(),
                last_error: None,
            },
        }
    }

    pub fn pid_path() -> PathBuf {
        State::path()
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("daemon.pid")
    }

    pub fn log_path() -> PathBuf {
        State::path()
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("daemon.log")
    }

    pub fn read_pid() -> Option<u32> {
        let raw = fs::read_to_string(Self::pid_path()).ok()?;
        raw.trim().parse::<u32>().ok()
    }

    pub fn is_running() -> bool {
        let Some(pid) = Self::read_pid() else {
            return false;
        };
        std::path::Path::new(&format!("/proc/{}", pid)).exists()
    }

    pub fn spawn_detached() -> Result<u32, String> {
        if let Some(pid) = Self::read_pid() {
            if Self::is_running() {
                return Ok(pid);
            }
            let _ = fs::remove_file(Self::pid_path());
        }

        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut cmd = Command::new(exe);
        cmd.arg("--daemon-worker")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        unsafe {
            use std::os::unix::process::CommandExt;
            cmd.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }

        let child = cmd.spawn().map_err(|e| e.to_string())?;
        let pid = child.id();
        if let Some(parent) = Self::pid_path().parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(Self::pid_path(), pid.to_string()).map_err(|e| e.to_string())?;
        Ok(pid)
    }

    pub fn stop_detached() -> Result<(), String> {
        if let Some(pid) = Self::read_pid() {
            let status = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status()
                .map_err(|e| e.to_string())?;
            let _ = fs::remove_file(Self::pid_path());
            if !status.success() && Self::is_running() {
                return Err(format!("Failed to stop daemon PID {}", pid));
            }
        }
        Ok(())
    }

    fn connect(&mut self) -> Result<(), String> {
        if self.client.is_none() {
            let mut client = DiscordIpcClient::new(&self.app_id);
            client.connect().map_err(|e| {
                self.status.connected = false;
                let msg = format!("IPC connect failed: {:?}", e);
                self.status.last_error = Some(msg.clone());
                msg
            })?;
            self.client = Some(client);
        }

        self.status.connected = true;
        self.status.last_error = None;
        Ok(())
    }

    pub fn push_activity(&mut self, details: String, state_line: String) {
        self.status.details = details.clone();
        self.status.state_line = state_line.clone();

        if let Err(e) = self.connect() {
            log_daemon(&e);
            return;
        }

        let buttons = vec![activity::Button::new("Clocker Repo", CLOCKER_REPO_URL)];
        let payload = activity::Activity::new()
            .details(&details)
            .state(&state_line)
            .buttons(buttons);

        let result = if let Some(client) = self.client.as_mut() {
            client.set_activity(payload).map_err(|e| format!("{:?}", e))
        } else {
            Err("IPC client missing".to_string())
        };

        if let Err(err) = result {
            let _ = self.disconnect();
            self.status.last_error = Some(err.clone());
            log_daemon(&format!("set_activity failed: {}", err));
        } else {
            self.status.connected = true;
            self.status.last_error = None;
        }
    }

    pub fn update_active_presence(
        &mut self,
        job_name: &str,
        description: Option<&str>,
        session_str: &str,
        job_total_str: &str,
        record_total_str: &str,
    ) {
        let details = format!(
            "Clocked in; spent {} on {} this session",
            session_str, job_name
        );
        let mut state_line = format!(
            "{} total on {}, {} on record",
            job_total_str, job_name, record_total_str
        );
        if let Some(desc) = description.map(str::trim).filter(|s| !s.is_empty()) {
            state_line.push_str(" • ");
            state_line.push_str(desc);
        }
        self.push_activity(details, state_line);
    }

    pub fn update_idle_presence(&mut self, all_time_str: &str) {
        let details = format!("Not clocking hours; total all-time is {}", all_time_str);
        let state_line = "Idle".to_string();
        self.push_activity(details, state_line);
    }

    pub fn disconnect(&mut self) {
        if let Some(mut client) = self.client.take() {
            let _ = client.clear_activity();
            let _ = client.close();
        }
        self.status.connected = false;
    }
}

fn log_daemon(msg: &str) {
    if let Some(parent) = DiscordRpcDaemon::log_path().parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(DiscordRpcDaemon::log_path())
    {
        let _ = writeln!(f, "[{}] {}", chrono::Local::now().to_rfc3339(), msg);
    }
}

pub fn run_daemon_worker() {
    let mut current_app_id = String::new();
    let mut rpc: Option<DiscordRpcDaemon> = None;

    loop {
        let state = State::load();
        if !state.daemon_enabled {
            if let Some(mut d) = rpc.take() {
                d.disconnect();
            }
            break;
        }

        let effective_id =
            if state.discord_app_id.trim().is_empty() || state.discord_app_id == "1234567890123456789" {
                DEFAULT_DISCORD_APP_ID.to_string()
            } else {
                state.discord_app_id.clone()
            };

        if rpc.is_none() || current_app_id != effective_id {
            if let Some(mut old) = rpc.take() {
                old.disconnect();
            }
            current_app_id = effective_id.clone();
            rpc = Some(DiscordRpcDaemon::new(current_app_id.clone()));
        }

        let total_str = format_elegant(state.total_recorded_seconds());
        if let Some(d) = rpc.as_mut() {
            if let Some(active) = &state.active {
                let session_str = format_elegant(state.current_session_seconds());
                let job_total_str = format_elegant(state.job_total_seconds(&active.job_name));
                let description = state
                    .jobs
                    .get(&active.job_name)
                    .and_then(|j| j.description.as_deref());
                d.update_active_presence(
                    &active.job_name,
                    description,
                    &session_str,
                    &job_total_str,
                    &total_str,
                );
            } else {
                d.update_idle_presence(&total_str);
            }
        }

        thread::sleep(Duration::from_secs(5));
    }

    let _ = fs::remove_file(DiscordRpcDaemon::pid_path());
}
