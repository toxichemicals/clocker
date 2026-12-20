use crate::elegant::{format_elegant, format_hms};
use crate::state::State;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};
use ratatui::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    AddJob,
    DeleteJob,
    LogHours,
    Summary,
    StartClock,
    StopClock,
    Daemon,
}

impl MenuAction {
    pub const ALL: [MenuAction; 7] = [
        MenuAction::AddJob,
        MenuAction::DeleteJob,
        MenuAction::LogHours,
        MenuAction::Summary,
        MenuAction::StartClock,
        MenuAction::StopClock,
        MenuAction::Daemon,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MenuAction::AddJob => "Add job",
            MenuAction::DeleteJob => "Delete Job",
            MenuAction::LogHours => "Log hours in Job",
            MenuAction::Summary => "Summary",
            MenuAction::StartClock => "Start Job Clock",
            MenuAction::StopClock => "Stop Job Clock",
            MenuAction::Daemon => "Daemon",
        }
    }
}

#[derive(Debug, Clone)]
pub enum InputMode {
    Normal,
    AddJob,
    AddJobDescription { job_name: String },
    EditDescription { job_name: String },
    LogHoursJobSelect,
    LogHoursValue { job_name: String },
    DeleteJobConfirm { job_name: String },
}

pub struct AppUi<'a> {
    pub state: &'a State,
    pub menu_idx: usize,
    pub job_idx: usize,
    pub show_summary: bool,
    pub input_mode: InputMode,
    pub input_buf: String,
    pub status_msg: String,
    pub rpc_connected: bool,
    pub rpc_last_err: Option<&'a str>,
}

pub fn draw(f: &mut Frame, ui: &AppUi<'_>) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(12),
            Constraint::Length(3),
        ])
        .split(f.area());

    // Header
    let active_str = match &ui.state.active {
        Some(a) => format!(
            "ACTIVE: {} ({})",
            a.job_name,
            format_hms(ui.state.current_session_seconds())
        ),
        None => "IDLE".to_string(),
    };
    let daemon_str = if ui.state.daemon_enabled {
        if ui.rpc_connected {
            "RPC: ON (bg)"
        } else {
            "RPC: ON (waiting)"
        }
    } else {
        "RPC: OFF"
    };
    let header = Paragraph::new(Line::from(vec![
        Span::styled(
            " clocker ",
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::raw(" | "),
        Span::styled(active_str, Style::default().fg(Color::Green)),
        Span::raw(" | "),
        Span::styled(daemon_str, Style::default().fg(Color::Yellow)),
    ]))
    .block(Block::default().borders(Borders::ALL).title("Status"));
    f.render_widget(header, chunks[0]);

    // Body: Menu | Jobs | Summary/Details
    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(24),
            Constraint::Length(28),
            Constraint::Min(30),
        ])
        .split(chunks[1]);

    // Menu
    let menu_items: Vec<ListItem> = MenuAction::ALL
        .iter()
        .enumerate()
        .map(|(i, action)| {
            let style = if i == ui.menu_idx {
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Cyan)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(format!(" {}", action.label())).style(style)
        })
        .collect();
    let menu = List::new(menu_items)
        .block(Block::default().borders(Borders::ALL).title("Actions (Enter)"));
    f.render_widget(menu, body[0]);

    // Jobs
    let mut job_names: Vec<&String> = ui.state.jobs.keys().collect();
    job_names.sort();
    let job_items: Vec<ListItem> = if job_names.is_empty() {
        vec![ListItem::new(" (no jobs yet)")]
    } else {
        job_names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let job = &ui.state.jobs[*name];
                let secs = ui.state.job_total_seconds(name);
                let marker = if ui.state.active.as_ref().map(|a| &a.job_name) == Some(name) {
                    "▶ "
                } else {
                    "  "
                };
                let is_selected = i == ui.job_idx;
                let row_style = if is_selected {
                    Style::default()
                        .fg(Color::Black)
                        .bg(Color::Green)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                let sub_style = if is_selected {
                    Style::default().fg(Color::Black).bg(Color::Green)
                } else {
                    Style::default().fg(Color::DarkGray)
                };

                let mut lines = vec![Line::from(Span::styled(
                    format!("{}{} ({})", marker, name, format_hms(secs)),
                    row_style,
                ))];

                if let Some(desc) = &job.description {
                    lines.push(Line::from(Span::styled(
                        format!("    {}", desc),
                        sub_style,
                    )));
                }

                ListItem::new(lines)
            })
            .collect()
    };
    let jobs_list = List::new(job_items)
        .block(Block::default().borders(Borders::ALL).title("Jobs (j/k)"));
    f.render_widget(jobs_list, body[1]);

    // Right pane: Summary or live info
    let total_secs = ui.state.total_recorded_seconds();
    let total_elegant = format_elegant(total_secs);
    let mut lines = vec![
        Line::from(Span::styled(
            "Summary",
            Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    for name in &job_names {
        let secs = ui.state.job_total_seconds(name);
        lines.push(Line::from(format!(
            "  {:<18} {:>10}  ({})",
            name,
            format_hms(secs),
            format_elegant(secs)
        )));
    }
    lines.push(Line::from("────────────────────────────────────────"));
    lines.push(Line::from(format!(
        "  Total hours:       {:.2}h ({})",
        total_secs as f64 / 3600.0,
        format_hms(total_secs)
    )));
    lines.push(Line::from(format!("  Elegant:           {}", total_elegant)));
    lines.push(Line::from(""));
    if ui.state.active.is_none() && ui.state.daemon_enabled {
        lines.push(Line::from(Span::styled(
            format!("RPC preview: Not clocking hours; total all-time is {}", total_elegant),
            Style::default().fg(Color::DarkGray),
        )));
    } else if let Some(err) = ui.rpc_last_err {
        lines.push(Line::from(Span::styled(
            format!("RPC note: {}", err),
            Style::default().fg(Color::DarkGray),
        )));
    }

    let summary_panel = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(Block::default().borders(Borders::ALL).title(if ui.show_summary {
            "Summary (Focused)"
        } else {
            "Overview"
        }));
    f.render_widget(summary_panel, body[2]);

    // Footer
    let footer = Paragraph::new(format!(
        " {}   |   ↑/↓: menu  j/k: job  e: subtext  Enter: run  q: quit",
        ui.status_msg
    ))
    .block(Block::default().borders(Borders::ALL));
    f.render_widget(footer, chunks[2]);

    // Modal input
    match &ui.input_mode {
        InputMode::Normal => {}
        InputMode::AddJob => draw_modal(
            f,
            "Add Job",
            "Enter job name (e.g. Raye Linux):",
            &ui.input_buf,
        ),
        InputMode::AddJobDescription { job_name } => draw_modal(
            f,
            "Description Subtext",
            &format!("Optional subtext for '{}' (or Enter to skip):", job_name),
            &ui.input_buf,
        ),
        InputMode::EditDescription { job_name } => draw_modal(
            f,
            "Edit Description Subtext",
            &format!("New subtext for '{}' (blank clears it):", job_name),
            &ui.input_buf,
        ),
        InputMode::LogHoursJobSelect => draw_modal(
            f,
            "Log Hours",
            "Press Enter to log into selected job, or Esc.",
            "",
        ),
        InputMode::LogHoursValue { job_name } => draw_modal(
            f,
            "Log Hours",
            &format!("Hours to add to '{}' (e.g. 12 or -1.5):", job_name),
            &ui.input_buf,
        ),
        InputMode::DeleteJobConfirm { job_name } => draw_modal(
            f,
            "Delete Job",
            &format!("Type DELETE to confirm removing '{}':", job_name),
            &ui.input_buf,
        ),
    }
}

fn draw_modal(f: &mut Frame, title: &str, prompt: &str, value: &str) {
    let area = centered_rect(60, 25, f.area());
    f.render_widget(Clear, area);
    let p = Paragraph::new(vec![
        Line::from(prompt),
        Line::from(""),
        Line::from(Span::styled(
            format!("> {}", value),
            Style::default().fg(Color::Yellow),
        )),
    ])
    .block(Block::default().borders(Borders::ALL).title(title));
    f.render_widget(p, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
