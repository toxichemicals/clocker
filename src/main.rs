mod elegant;
mod rpc;
mod state;
mod ui;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::ExecutableCommand;
use ratatui::Terminal;
use std::io::{self, stdout};
use std::time::{Duration, Instant};

use crate::elegant::format_elegant;
use crate::rpc::{run_daemon_worker, DiscordRpcDaemon};
use crate::state::State;
use crate::ui::{AppUi, InputMode, MenuAction};

fn main() -> io::Result<()> {
    if std::env::args().any(|a| a == "--daemon-worker") {
        run_daemon_worker();
        return Ok(());
    }

    let mut state = State::load();
    let mut rpc = DiscordRpcDaemon::new(state.discord_app_id.clone());

    if state.daemon_enabled && !DiscordRpcDaemon::is_running() {
        let _ = DiscordRpcDaemon::spawn_detached();
    }

    enable_raw_mode()?;
    stdout().execute(EnterAlternateScreen)?;
    let mut terminal = Terminal::new(ratatui::backend::CrosstermBackend::new(stdout()))?;

    let mut menu_idx: usize = 0;
    let mut job_idx: usize = 0;
    let mut show_summary = false;
    let mut input_mode = InputMode::Normal;
    let mut input_buf = String::new();
    let mut status_msg = format!("Saved at {}", State::path().display());
    let mut last_rpc_tick = Instant::now() - Duration::from_secs(20);

    loop {
        let mut job_names: Vec<String> = state.jobs.keys().cloned().collect();
        job_names.sort();
        if !job_names.is_empty() && job_idx >= job_names.len() {
            job_idx = job_names.len() - 1;
        }

        let daemon_running = DiscordRpcDaemon::is_running();

        // Keep TUI RPC status preview fresh even when detached daemon owns the socket.
        if state.daemon_enabled && last_rpc_tick.elapsed() >= Duration::from_secs(5) {
            last_rpc_tick = Instant::now();
            let total_str = format_elegant(state.total_recorded_seconds());
            if let Some(active) = &state.active {
                let session_str = format_elegant(state.current_session_seconds());
                let job_total_str = format_elegant(state.job_total_seconds(&active.job_name));
                rpc.status.details = format!(
                    "Clocked in; spent {} on {} this session",
                    session_str, active.job_name
                );
                rpc.status.state_line = format!(
                    "{} total on {}, {} on record",
                    job_total_str, active.job_name, total_str
                );
            } else {
                rpc.status.details = format!("Not clocking hours; total all-time is {}", total_str);
                rpc.status.state_line = "Idle".to_string();
            }
            rpc.status.connected = daemon_running;
        }

        terminal.draw(|f| {
            let app_ui = AppUi {
                state: &state,
                menu_idx,
                job_idx,
                show_summary,
                input_mode: input_mode.clone(),
                input_buf: input_buf.clone(),
                status_msg: status_msg.clone(),
                rpc_connected: daemon_running,
                rpc_last_err: rpc.status.last_error.as_deref(),
            };
            ui::draw(f, &app_ui);
        })?;

        if event::poll(Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                match input_mode.clone() {
                    InputMode::Normal => match key.code {
                        KeyCode::Char('q') => break,
                        KeyCode::Up => {
                            menu_idx = (menu_idx + MenuAction::ALL.len() - 1) % MenuAction::ALL.len();
                        }
                        KeyCode::Down => {
                            menu_idx = (menu_idx + 1) % MenuAction::ALL.len();
                        }
                        KeyCode::Char('k') => {
                            if !job_names.is_empty() {
                                job_idx = (job_idx + job_names.len() - 1) % job_names.len();
                            }
                        }
                        KeyCode::Char('j') => {
                            if !job_names.is_empty() {
                                job_idx = (job_idx + 1) % job_names.len();
                            }
                        }
                        KeyCode::Char('e') => {
                            if let Some(name) = job_names.get(job_idx).cloned() {
                                input_buf = state
                                    .jobs
                                    .get(&name)
                                    .and_then(|j| j.description.clone())
                                    .unwrap_or_default();
                                input_mode = InputMode::EditDescription { job_name: name };
                            } else {
                                status_msg = "No job selected.".into();
                            }
                        }
                        KeyCode::Enter => {
                            let selected_job = job_names.get(job_idx).cloned();
                            match MenuAction::ALL[menu_idx] {
                                MenuAction::AddJob => {
                                    input_buf.clear();
                                    input_mode = InputMode::AddJob;
                                }
                                MenuAction::DeleteJob => {
                                    if let Some(name) = selected_job {
                                        input_buf.clear();
                                        input_mode = InputMode::DeleteJobConfirm { job_name: name };
                                    } else {
                                        status_msg = "No job selected.".into();
                                    }
                                }
                                MenuAction::LogHours => {
                                    if let Some(name) = selected_job {
                                        input_buf.clear();
                                        input_mode = InputMode::LogHoursValue { job_name: name };
                                    } else {
                                        status_msg = "No job selected.".into();
                                    }
                                }
                                MenuAction::Summary => {
                                    show_summary = !show_summary;
                                    status_msg = format!(
                                        "Total: {}",
                                        format_elegant(state.total_recorded_seconds())
                                    );
                                }
                                MenuAction::StartClock => {
                                    if let Some(name) = selected_job {
                                        match state.start_clock(&name) {
                                            Ok(()) => {
                                                status_msg = format!("Clock started on '{}'.", name);
                                                last_rpc_tick = Instant::now() - Duration::from_secs(20);
                                            }
                                            Err(e) => status_msg = e,
                                        }
                                    }
                                }
                                MenuAction::StopClock => match state.stop_clock() {
                                    Ok(elapsed) => {
                                        status_msg = format!(
                                            "Stopped clock (+{}).",
                                            format_elegant(elapsed)
                                        );
                                    }
                                    Err(e) => status_msg = e,
                                },
                                MenuAction::Daemon => {
                                    state.daemon_enabled = !state.daemon_enabled;
                                    let _ = state.save();
                                    if state.daemon_enabled {
                                        match DiscordRpcDaemon::spawn_detached() {
                                            Ok(pid) => {
                                                status_msg = format!(
                                                    "Discord RPC daemon running in background (PID {}).",
                                                    pid
                                                );
                                            }
                                            Err(e) => status_msg = e,
                                        }
                                        last_rpc_tick = Instant::now() - Duration::from_secs(20);
                                    } else {
                                        rpc.disconnect();
                                        match DiscordRpcDaemon::stop_detached() {
                                            Ok(()) => status_msg = "Discord RPC daemon stopped.".into(),
                                            Err(e) => status_msg = e,
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    },

                    InputMode::AddJob => match key.code {
                        KeyCode::Esc => input_mode = InputMode::Normal,
                        KeyCode::Backspace => {
                            input_buf.pop();
                        }
                        KeyCode::Char(c) => input_buf.push(c),
                        KeyCode::Enter => {
                            let name = input_buf.trim().to_string();
                            if name.is_empty() {
                                status_msg = "Job name cannot be empty.".into();
                                input_mode = InputMode::Normal;
                            } else {
                                input_buf.clear();
                                input_mode = InputMode::AddJobDescription { job_name: name };
                            }
                        }
                        _ => {}
                    },

                    InputMode::AddJobDescription { job_name } => match key.code {
                        KeyCode::Esc => {
                            match state.add_job(&job_name, None) {
                                Ok(()) => status_msg = format!("Added job '{}'.", job_name),
                                Err(e) => status_msg = e,
                            }
                            input_buf.clear();
                            input_mode = InputMode::Normal;
                        }
                        KeyCode::Backspace => {
                            input_buf.pop();
                        }
                        KeyCode::Char(c) => input_buf.push(c),
                        KeyCode::Enter => {
                            let desc = input_buf.clone();
                            match state.add_job(&job_name, Some(&desc)) {
                                Ok(()) => status_msg = format!("Added job '{}'.", job_name),
                                Err(e) => status_msg = e,
                            }
                            input_buf.clear();
                            input_mode = InputMode::Normal;
                        }
                        _ => {}
                    },

                    InputMode::EditDescription { job_name } => match key.code {
                        KeyCode::Esc => {
                            input_buf.clear();
                            input_mode = InputMode::Normal;
                        }
                        KeyCode::Backspace => {
                            input_buf.pop();
                        }
                        KeyCode::Char(c) => input_buf.push(c),
                        KeyCode::Enter => {
                            match state.set_job_description(&job_name, &input_buf) {
                                Ok(()) => {
                                    status_msg = format!("Updated subtext for '{}'.", job_name)
                                }
                                Err(e) => status_msg = e,
                            }
                            input_buf.clear();
                            input_mode = InputMode::Normal;
                        }
                        _ => {}
                    },

                    InputMode::LogHoursValue { job_name } => match key.code {
                        KeyCode::Esc => input_mode = InputMode::Normal,
                        KeyCode::Backspace => {
                            input_buf.pop();
                        }
                        KeyCode::Char(c) => input_buf.push(c),
                        KeyCode::Enter => match input_buf.trim().parse::<f64>() {
                            Ok(hrs) => match state.log_hours(&job_name, hrs) {
                                Ok(()) => {
                                    status_msg = format!("Logged {:+}h on '{}'.", hrs, job_name)
                                }
                                Err(e) => status_msg = e,
                            },
                            Err(_) => status_msg = "Enter a valid number (e.g. 12).".into(),
                        },
                        _ => {}
                    },

                    InputMode::DeleteJobConfirm { job_name } => match key.code {
                        KeyCode::Esc => input_mode = InputMode::Normal,
                        KeyCode::Backspace => {
                            input_buf.pop();
                        }
                        KeyCode::Char(c) => input_buf.push(c),
                        KeyCode::Enter => {
                            if input_buf.trim() == "DELETE" {
                                match state.delete_job(&job_name) {
                                    Ok(()) => status_msg = format!("Deleted '{}'.", job_name),
                                    Err(e) => status_msg = e,
                                }
                            } else {
                                status_msg = "Delete cancelled (type DELETE).".into();
                            }
                            input_mode = InputMode::Normal;
                        }
                        _ => {}
                    },

                    InputMode::LogHoursJobSelect => {
                        input_mode = InputMode::Normal;
                    }
                }
            }
        }
    }

    disable_raw_mode()?;
    stdout().execute(LeaveAlternateScreen)?;
    Ok(())
}
