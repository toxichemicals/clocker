use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Total logged + clocked seconds
    pub seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveSession {
    pub job_name: String,
    pub started_at: DateTime<Local>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct State {
    pub jobs: HashMap<String, Job>,
    pub active: Option<ActiveSession>,
    pub daemon_enabled: bool,
    pub discord_app_id: String,
}

impl State {
    pub fn path() -> PathBuf {
        let base = directories::ProjectDirs::from("", "", "clocker")
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("state.json")
    }

    pub fn load() -> Self {
        let p = Self::path();
        if let Ok(data) = fs::read_to_string(&p) {
            if let Ok(mut state) = serde_json::from_str::<State>(&data) {
                if state.discord_app_id.is_empty() {
                    state.discord_app_id = "1234567890123456789".to_string();
                }
                return state;
            }
        }
        Self {
            discord_app_id: "1234567890123456789".to_string(),
            ..Default::default()
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let p = Self::path();
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(p, json).map_err(|e| e.to_string())
    }

    pub fn total_recorded_seconds(&self) -> i64 {
        let base: i64 = self.jobs.values().map(|j| j.seconds).sum();
        base + self.current_session_seconds()
    }

    pub fn job_total_seconds(&self, name: &str) -> i64 {
        let base = self.jobs.get(name).map(|j| j.seconds).unwrap_or(0);
        let active_add = self
            .active
            .as_ref()
            .filter(|a| a.job_name == name)
            .map(|_| self.current_session_seconds())
            .unwrap_or(0);
        base + active_add
    }

    pub fn current_session_seconds(&self) -> i64 {
        match &self.active {
            Some(a) => (Local::now() - a.started_at).num_seconds().max(0),
            None => 0,
        }
    }

    pub fn add_job(&mut self, name: &str, description: Option<&str>) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Job name cannot be empty.".into());
        }
        if self.jobs.contains_key(trimmed) {
            return Err(format!("Job '{}' already exists.", trimmed));
        }
        let desc = description
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        self.jobs.insert(
            trimmed.to_string(),
            Job {
                name: trimmed.to_string(),
                description: desc,
                seconds: 0,
            },
        );
        self.save()
    }

    pub fn set_job_description(&mut self, name: &str, description: &str) -> Result<(), String> {
        let job = self
            .jobs
            .get_mut(name)
            .ok_or_else(|| format!("Job '{}' not found.", name))?;
        let trimmed = description.trim();
        job.description = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
        self.save()
    }

    pub fn delete_job(&mut self, name: &str) -> Result<(), String> {
        if self.jobs.remove(name).is_none() {
            return Err(format!("Job '{}' not found.", name));
        }
        if self
            .active
            .as_ref()
            .map(|a| a.job_name == name)
            .unwrap_or(false)
        {
            self.active = None;
        }
        self.save()
    }

    pub fn log_hours(&mut self, name: &str, hours: f64) -> Result<(), String> {
        let job = self
            .jobs
            .get_mut(name)
            .ok_or_else(|| format!("Job '{}' not found.", name))?;
        let delta = (hours * 3600.0).round() as i64;
        job.seconds = (job.seconds + delta).max(0);
        self.save()
    }

    pub fn start_clock(&mut self, name: &str) -> Result<(), String> {
        if !self.jobs.contains_key(name) {
            return Err(format!("Job '{}' not found.", name));
        }
        if self.active.is_some() {
            self.stop_clock()?;
        }
        self.active = Some(ActiveSession {
            job_name: name.to_string(),
            started_at: Local::now(),
        });
        self.save()
    }

    pub fn stop_clock(&mut self) -> Result<i64, String> {
        let session = self
            .active
            .take()
            .ok_or_else(|| "No active job clock.".to_string())?;
        let elapsed = (Local::now() - session.started_at).num_seconds().max(0);
        if let Some(job) = self.jobs.get_mut(&session.job_name) {
            job.seconds += elapsed;
        }
        self.save()?;
        Ok(elapsed)
    }
}

