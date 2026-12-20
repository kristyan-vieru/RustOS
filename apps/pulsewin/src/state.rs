use std::cmp::Ordering;

use crate::telemetry::{kill_process, ProcessRow, SystemSnapshot};
use egui::{Id, Key};

const TOAST_TTL: std::time::Duration = std::time::Duration::from_secs(4);

#[derive(Clone, Debug)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub shown_at: std::time::Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
}

impl Toast {
    pub fn success(message: String) -> Self {
        Self {
            message,
            kind: ToastKind::Success,
            shown_at: std::time::Instant::now(),
        }
    }
    pub fn error(message: String) -> Self {
        Self {
            message,
            kind: ToastKind::Error,
            shown_at: std::time::Instant::now(),
        }
    }
    pub fn info(message: String) -> Self {
        Self {
            message,
            kind: ToastKind::Info,
            shown_at: std::time::Instant::now(),
        }
    }
    pub fn is_expired(&self) -> bool {
        self.shown_at.elapsed() >= TOAST_TTL
    }
    pub fn remaining(&self) -> std::time::Duration {
        TOAST_TTL.saturating_sub(self.shown_at.elapsed())
    }
    pub fn color(&self) -> egui::Color32 {
        match self.kind {
            ToastKind::Success => rustos_theme::SYNTAX_STRING,
            ToastKind::Error => rustos_theme::SYNTAX_KEYWORD,
            ToastKind::Info => rustos_theme::ACCENT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Pid,
    Cpu,
    Memory,
    Disk,
    Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

pub struct ProcessesState {
    pub search: String,
    pub search_id: Option<Id>,
    pub hide_idle: bool,
    pub sort_key: SortKey,
    pub sort_dir: SortDir,
    pub selected: Option<u32>,
    pub confirm_end: bool,
    pub toast: Option<Toast>,
}

impl Default for ProcessesState {
    fn default() -> Self {
        Self {
            search: String::new(),
            search_id: None,
            hide_idle: false,
            sort_key: SortKey::Cpu,
            sort_dir: SortDir::Desc,
            selected: None,
            confirm_end: false,
            toast: None,
        }
    }
}

impl ProcessesState {
    pub fn handle_globals(&mut self, ctx: &egui::Context) {
        let inp = ctx.input(|i| i.clone());
        let m = inp.modifiers;

        if m.ctrl && inp.key_pressed(Key::F) {
            if let Some(id) = self.search_id {
                ctx.memory_mut(|mem| mem.request_focus(id));
            }
        }
        if inp.key_pressed(Key::Escape) && !self.search.is_empty() {
            self.search.clear();
            self.confirm_end = false;
        }
        if inp.key_pressed(Key::Delete) && self.selected.is_some() {
            self.confirm_end = true;
        }
    }

    pub fn tick(&mut self, snapshot: &SystemSnapshot) {
        if let Some(pid) = self.selected {
            if !snapshot.processes.iter().any(|p| p.pid == pid) {
                self.selected = None;
                self.confirm_end = false;
            }
        }
    }

    pub fn clear_toast_if_expired(&mut self) {
        if let Some(t) = &self.toast {
            if t.is_expired() {
                self.toast = None;
            }
        }
    }

    pub fn copy_selected_pid(&mut self, ctx: &egui::Context) {
        let Some(pid) = self.selected else { return };
        ctx.copy_text(pid.to_string());
        self.toast = Some(Toast::info(format!("PID {pid} copied to clipboard")));
    }

    pub fn end_selected(&mut self, snapshot: &SystemSnapshot) {
        let Some(pid) = self.selected else { return };
        let Some(_proc) = snapshot.processes.iter().find(|p| p.pid == pid) else {
            return;
        };
        match kill_process(pid) {
            Ok(name) => self.toast = Some(Toast::success(format!("Ended {name} (PID {pid})"))),
            Err(e) => self.toast = Some(Toast::error(e)),
        }
        self.selected = None;
        self.confirm_end = false;
    }
}

pub(crate) fn process_matches(p: &ProcessRow, query: &str, hide_idle: bool) -> bool {
    if hide_idle && is_idle(p) {
        return false;
    }
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    p.name.to_lowercase().contains(&q) || p.pid.to_string().contains(&q)
}

fn is_idle(p: &ProcessRow) -> bool {
    p.pid == 0 || p.name.eq_ignore_ascii_case("System Idle Process") || p.cpu_percent < 0.1
}

fn cmp_f32(a: f32, b: f32) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

fn cmp_f64(a: f64, b: f64) -> Ordering {
    a.partial_cmp(&b).unwrap_or(Ordering::Equal)
}

pub fn filter_and_sort<'a>(
    rows: &'a [ProcessRow],
    query: &str,
    hide_idle: bool,
    key: SortKey,
    dir: SortDir,
) -> Vec<&'a ProcessRow> {
    let mut view: Vec<&ProcessRow> = rows
        .iter()
        .filter(|p| process_matches(p, query, hide_idle))
        .collect();
    view.sort_by(|a, b| {
        let ord = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Pid => a.pid.cmp(&b.pid),
            SortKey::Cpu => cmp_f32(a.cpu_percent, b.cpu_percent),
            SortKey::Memory => cmp_f64(a.memory_mb, b.memory_mb),
            SortKey::Disk => cmp_f64(
                a.disk_read_kb_s + a.disk_write_kb_s,
                b.disk_read_kb_s + b.disk_write_kb_s,
            ),
            SortKey::Status => a.status.to_lowercase().cmp(&b.status.to_lowercase()),
        };
        let ord = match dir {
            SortDir::Asc => ord,
            SortDir::Desc => ord.reverse(),
        };
        ord.then_with(|| a.pid.cmp(&b.pid))
    });
    view
}

pub(crate) fn default_dir(key: SortKey) -> SortDir {
    match key {
        SortKey::Name => SortDir::Asc,
        SortKey::Status => SortDir::Asc,
        _ => SortDir::Desc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: u32, name: &str, cpu: f32, mem: f64) -> ProcessRow {
        ProcessRow {
            pid,
            name: name.to_string(),
            cpu_percent: cpu,
            memory_mb: mem,
            disk_read_kb_s: 0.0,
            disk_write_kb_s: 0.0,
            status: "Run".to_string(),
            parent_pid: None,
        }
    }

    fn sample() -> Vec<ProcessRow> {
        vec![
            row(100, "notepad.exe", 5.0, 50.0),
            row(200, "Chrome.exe", 42.0, 800.0),
            row(300, "svchost.exe", 42.0, 100.0),
            row(0, "System Idle Process", 0.0, 0.0),
        ]
    }

    #[test]
    fn matches_by_name_pid_and_empty() {
        let rows = sample();
        assert!(process_matches(&rows[0], "NOT", false));
        assert!(process_matches(&rows[1], "200", false));
        assert!(process_matches(&rows[2], "", false));
        assert!(process_matches(&rows[2], "  ", false));
        assert!(!process_matches(&rows[0], "chrome", false));
    }

    #[test]
    fn hide_idle_predicate() {
        let rows = sample();
        assert!(!process_matches(&rows[3], "", true));
        assert!(process_matches(&rows[0], "", false));
        let idle_cpu = row(400, "worker.exe", 0.0, 10.0);
        assert!(!process_matches(&idle_cpu, "", true));
        let busy_cpu = row(401, "worker.exe", 0.5, 10.0);
        assert!(process_matches(&busy_cpu, "", true));
        assert!(process_matches(&rows[1], "", true));
    }

    #[test]
    fn default_sort_cpu_desc_pid_tiebreak() {
        let rows = sample();
        let view = filter_and_sort(&rows, "", false, SortKey::Cpu, SortDir::Desc);
        let pids: Vec<u32> = view.iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![200, 300, 100, 0]);
    }

    #[test]
    fn name_sort_asc_case_insensitive() {
        let rows = sample();
        let view = filter_and_sort(&rows, "", false, SortKey::Name, SortDir::Asc);
        let names: Vec<&str> = view.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Chrome.exe",
                "notepad.exe",
                "svchost.exe",
                "System Idle Process"
            ]
        );
    }

    #[test]
    fn search_then_sort_combined() {
        let rows = sample();
        let view = filter_and_sort(&rows, "exe", false, SortKey::Memory, SortDir::Desc);
        let pids: Vec<u32> = view.iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![200, 300, 100]);
    }
}
