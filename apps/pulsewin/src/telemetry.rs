use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use sysinfo::{
    CpuRefreshKind, Disks, MemoryRefreshKind, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate,
    RefreshKind, System,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollInterval {
    HalfSec,
    OneSec,
    TwoSec,
    Paused,
}

impl PollInterval {
    pub fn duration(self) -> Option<Duration> {
        match self {
            PollInterval::HalfSec => Some(Duration::from_millis(500)),
            PollInterval::OneSec => Some(Duration::from_secs(1)),
            PollInterval::TwoSec => Some(Duration::from_secs(2)),
            PollInterval::Paused => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PollInterval::HalfSec => "0.5s",
            PollInterval::OneSec => "1s",
            PollInterval::TwoSec => "2s",
            PollInterval::Paused => "Pause",
        }
    }

    fn to_code(self) -> u8 {
        match self {
            PollInterval::HalfSec => 0,
            PollInterval::OneSec => 1,
            PollInterval::TwoSec => 2,
            PollInterval::Paused => 3,
        }
    }

    fn from_code(code: u8) -> PollInterval {
        match code {
            0 => PollInterval::HalfSec,
            2 => PollInterval::TwoSec,
            3 => PollInterval::Paused,
            _ => PollInterval::OneSec,
        }
    }
}

pub struct TelemetryControl {
    code: AtomicU8,
    shutdown: AtomicBool,
}

impl TelemetryControl {
    pub fn new() -> Self {
        Self {
            code: AtomicU8::new(PollInterval::OneSec.to_code()),
            shutdown: AtomicBool::new(false),
        }
    }

    pub fn set(&self, interval: PollInterval) {
        self.code.store(interval.to_code(), Ordering::Relaxed);
    }

    pub fn get(&self) -> PollInterval {
        PollInterval::from_code(self.code.load(Ordering::Relaxed))
    }

    pub fn request_shutdown(&self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }

    pub fn is_shutdown(&self) -> bool {
        self.shutdown.load(Ordering::Relaxed)
    }
}

impl Default for TelemetryControl {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug)]
pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_mb: f64,
    pub disk_read_kb_s: f64,
    pub disk_write_kb_s: f64,
    pub status: String,
    pub parent_pid: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct DiskRow {
    pub name: String,
    pub mount: String,
    pub total_gb: f64,
    pub free_gb: f64,
    pub used_gb: f64,
    pub percent: f64,
}

#[derive(Clone, Debug, Default)]
pub struct SystemSnapshot {
    pub global_cpu_percent: f32,
    pub per_core_cpu_percent: Vec<f32>,
    pub used_ram_gb: f64,
    pub total_ram_gb: f64,
    pub used_swap_gb: f64,
    pub total_swap_gb: f64,
    pub disks: Vec<DiskRow>,
    pub network_rx_bps: f64,
    pub network_tx_bps: f64,
    pub network_rx_total: u64,
    pub network_tx_total: u64,
    pub cpu_history: VecDeque<[f64; 2]>,
    pub mem_history: VecDeque<[f64; 2]>,
    pub processes: Vec<ProcessRow>,
    pub uptime_secs: u64,
}

pub(crate) fn disk_rate_kb_s(prev_bytes: u64, cur_bytes: u64, elapsed_secs: f64) -> f64 {
    if elapsed_secs <= 0.0 {
        return 0.0;
    }
    cur_bytes.saturating_sub(prev_bytes) as f64 / 1024.0 / elapsed_secs
}

pub(crate) fn bytes_to_gb(bytes: u64) -> f64 {
    bytes as f64 / 1024.0 / 1024.0 / 1024.0
}

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3_600;
    let minutes = (secs % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

const HISTORY_CAP: usize = 60;

#[cfg(target_os = "linux")]
fn is_thread_group_leader(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/status")) {
        Ok(contents) => contents
            .lines()
            .find_map(|line| line.strip_prefix("Tgid:\t"))
            .and_then(|value| value.trim().parse::<u32>().ok())
            .is_some_and(|tgid| tgid == pid),
        Err(_) => true,
    }
}

#[cfg(not(target_os = "linux"))]
fn is_thread_group_leader(_pid: u32) -> bool {
    true
}

pub fn spawn_telemetry(
    snapshot: Arc<RwLock<SystemSnapshot>>,
    control: Arc<TelemetryControl>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut system = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
                .with_memory(MemoryRefreshKind::nothing().with_ram().with_swap())
                .with_processes(
                    ProcessRefreshKind::nothing()
                        .with_cpu()
                        .with_memory()
                        .with_disk_usage(),
                ),
        );

        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);

        let process_kind = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage();
        let memory_kind = MemoryRefreshKind::nothing().with_ram().with_swap();

        let mut prev_disk: HashMap<(u32, u64), (u64, u64)> = HashMap::new();
        let mut prev_net: Option<(u64, u64, Instant)> = None;
        let mut prev_sample: Option<Instant> = None;
        let mut sample_index: u64 = 0;
        let mut cpu_history: VecDeque<[f64; 2]> = VecDeque::new();
        let mut mem_history: VecDeque<[f64; 2]> = VecDeque::new();

        while !control.is_shutdown() {
            let mode = control.get();
            let interval = match mode.duration() {
                Some(d) => d,
                None => {
                    while control.get() == PollInterval::Paused && !control.is_shutdown() {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    prev_disk.clear();
                    prev_sample = None;
                    continue;
                }
            };

            let now = Instant::now();
            let elapsed_secs = prev_sample
                .map(|t| now.duration_since(t).as_secs_f64())
                .unwrap_or(0.0);

            system.refresh_cpu_usage();
            system.refresh_memory_specifics(memory_kind);
            system.refresh_processes_specifics(ProcessesToUpdate::All, true, process_kind);

            let total_ram = system.total_memory();
            let used_ram = system.used_memory();
            let mem_pct = if total_ram > 0 {
                used_ram as f64 * 100.0 / total_ram as f64
            } else {
                0.0
            };
            let cpu_pct = system.global_cpu_usage() as f64;

            sample_index += 1;
            cpu_history.push_back([sample_index as f64, cpu_pct]);
            while cpu_history.len() > HISTORY_CAP {
                cpu_history.pop_front();
            }
            mem_history.push_back([sample_index as f64, mem_pct]);
            while mem_history.len() > HISTORY_CAP {
                mem_history.pop_front();
            }

            let mut next_disk: HashMap<(u32, u64), (u64, u64)> = HashMap::new();
            let core_count = (system.cpus().len().max(1)) as f32;
            let mut network_rx = 0u64;
            let mut network_tx = 0u64;
            for network in Networks::new_with_refreshed_list().values() {
                network_rx = network_rx.saturating_add(network.total_received());
                network_tx = network_tx.saturating_add(network.total_transmitted());
            }
            let (network_rx_bps, network_tx_bps) = match prev_net {
                Some((prev_rx, prev_tx, at)) => {
                    let elapsed = at.elapsed().as_secs_f64();
                    if elapsed > 0.0 {
                        (
                            network_rx.saturating_sub(prev_rx) as f64 / elapsed,
                            network_tx.saturating_sub(prev_tx) as f64 / elapsed,
                        )
                    } else {
                        (0.0, 0.0)
                    }
                }
                None => (0.0, 0.0),
            };
            prev_net = Some((network_rx, network_tx, now));
            let disks: Vec<DiskRow> = Disks::new_with_refreshed_list()
                .list()
                .iter()
                .map(|disk| {
                    let total = disk.total_space();
                    let free = disk.available_space();
                    let used = total.saturating_sub(free);
                    DiskRow {
                        name: disk.name().to_string_lossy().into_owned(),
                        mount: disk.mount_point().display().to_string(),
                        total_gb: bytes_to_gb(total),
                        free_gb: bytes_to_gb(free),
                        used_gb: bytes_to_gb(used),
                        percent: if total > 0 {
                            used as f64 * 100.0 / total as f64
                        } else {
                            0.0
                        },
                    }
                })
                .collect();
            let mut rows: Vec<ProcessRow> = Vec::with_capacity(system.processes().len());
            for (pid, p) in system.processes() {
                let pid_u32 = pid.as_u32();
                if !is_thread_group_leader(pid_u32) {
                    continue;
                }
                let start = p.start_time();
                let usage = p.disk_usage();
                let (read_bytes, written_bytes) = (usage.read_bytes, usage.written_bytes);
                next_disk.insert((pid_u32, start), (read_bytes, written_bytes));
                let (disk_read_kb_s, disk_write_kb_s) = match prev_disk.get(&(pid_u32, start)) {
                    Some(&(prev_r, prev_w)) => (
                        disk_rate_kb_s(prev_r, read_bytes, elapsed_secs),
                        disk_rate_kb_s(prev_w, written_bytes, elapsed_secs),
                    ),
                    None => (0.0, 0.0),
                };
                rows.push(ProcessRow {
                    pid: pid_u32,
                    name: p.name().to_string_lossy().into_owned(),
                    cpu_percent: p.cpu_usage() / core_count,
                    memory_mb: p.memory() as f64 / 1024.0 / 1024.0,
                    disk_read_kb_s,
                    disk_write_kb_s,
                    status: format!("{:?}", p.status()),
                    parent_pid: p.parent().map(|pp| pp.as_u32()),
                });
            }
            prev_disk = next_disk;
            prev_sample = Some(now);

            let new_snapshot = SystemSnapshot {
                global_cpu_percent: system.global_cpu_usage(),
                per_core_cpu_percent: system.cpus().iter().map(|c| c.cpu_usage()).collect(),
                used_ram_gb: bytes_to_gb(used_ram),
                total_ram_gb: bytes_to_gb(total_ram),
                used_swap_gb: bytes_to_gb(system.used_swap()),
                total_swap_gb: bytes_to_gb(system.total_swap()),
                disks,
                network_rx_bps,
                network_tx_bps,
                network_rx_total: network_rx,
                network_tx_total: network_tx,
                cpu_history: cpu_history.clone(),
                mem_history: mem_history.clone(),
                processes: rows,
                uptime_secs: System::uptime(),
            };

            if let Ok(mut guard) = snapshot.write() {
                *guard = new_snapshot;
            }

            let wait_start = Instant::now();
            while wait_start.elapsed() < interval {
                if control.is_shutdown() || control.get() != mode {
                    break;
                }
                let remaining = interval - wait_start.elapsed();
                std::thread::sleep(remaining.min(Duration::from_millis(25)));
            }
        }
    })
}

pub fn kill_process(pid: u32) -> Result<String, String> {
    let sys_pid = Pid::from(pid as usize);
    let mut system = System::new_with_specifics(
        RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()),
    );
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[sys_pid]),
        true,
        ProcessRefreshKind::nothing(),
    );

    match system.process(sys_pid) {
        None => Err(format!("That process (PID {pid}) already ended")),
        Some(p) => {
            let name = p.name().to_string_lossy().into_owned();
            if p.kill() {
                Ok(name)
            } else {
                Err(
                    "Access denied — run Pulse as Administrator to end system processes"
                        .to_string(),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_rate_math() {
        assert_eq!(disk_rate_kb_s(0, 2_097_152, 2.0), 1024.0);
        assert_eq!(disk_rate_kb_s(5_000_000, 1_000, 1.0), 0.0);
        assert_eq!(disk_rate_kb_s(0, 1_000_000, 0.0), 0.0);
        assert_eq!(disk_rate_kb_s(1024, 2048, 1.0), 1.0);
    }

    #[test]
    fn uptime_formatting() {
        assert_eq!(format_uptime(0), "0m");
        assert_eq!(format_uptime(45 * 60), "45m");
        assert_eq!(format_uptime(2 * 3600 + 5 * 60), "2h 5m");
        assert_eq!(format_uptime(3 * 86_400 + 4 * 3_600 + 12 * 60), "3d 4h 12m");
    }

    #[test]
    fn poll_interval_codes() {
        assert_eq!(PollInterval::from_code(0), PollInterval::HalfSec);
        assert_eq!(PollInterval::from_code(1), PollInterval::OneSec);
        assert_eq!(PollInterval::from_code(2), PollInterval::TwoSec);
        assert_eq!(PollInterval::from_code(3), PollInterval::Paused);
        assert_eq!(PollInterval::from_code(9), PollInterval::OneSec);
        assert_eq!(PollInterval::from_code(255), PollInterval::OneSec);
        assert_eq!(PollInterval::Paused.duration(), None);
        assert_eq!(
            PollInterval::HalfSec.duration(),
            Some(Duration::from_millis(500))
        );
    }

    #[test]
    fn gb_conversion() {
        assert_eq!(bytes_to_gb(0), 0.0);
        assert!((bytes_to_gb(1024 * 1024 * 1024) - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn control_roundtrip() {
        let c = TelemetryControl::new();
        assert_eq!(c.get(), PollInterval::OneSec);
        c.set(PollInterval::Paused);
        assert_eq!(c.get(), PollInterval::Paused);
        assert!(!c.is_shutdown());
        c.request_shutdown();
        assert!(c.is_shutdown());
    }

    #[test]
    fn kill_nonexistent_pid_is_friendly_error() {
        let err = kill_process(u32::MAX - 1).expect_err("nonexistent pid must fail");
        assert!(err.contains("already ended"), "unexpected message: {err}");
    }

    #[cfg(windows)]
    #[test]
    fn kill_live_child_process() {
        let mut child = std::process::Command::new("ping")
            .args(["-n", "31", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("ping.exe should spawn on Windows");
        let pid = child.id();
        std::thread::sleep(Duration::from_millis(300));
        let result = kill_process(pid);
        let _ = child.wait();
        let name = result.expect("killing a live user process should succeed");
        assert!(!name.is_empty());
    }
}
