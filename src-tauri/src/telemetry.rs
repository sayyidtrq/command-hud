use serde::{Deserialize, Serialize};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, Networks, RefreshKind, System};

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct SystemMetrics {
    pub cpu_usage: f32,
    pub total_memory: u64,
    pub used_memory: u64,
    pub total_rx: u64,
    pub total_tx: u64,
    pub rx_speed: u64,
    pub tx_speed: u64,
    pub battery_available: bool,
    pub battery_level: u8,
    pub is_charging: bool,
}

pub struct TelemetryState {
    pub system: Mutex<System>,
    pub networks: Mutex<Networks>,
    pub latest_metrics: Mutex<SystemMetrics>,
    pub last_sampled_at: Mutex<Instant>,
    pub wakeup: Arc<(Mutex<bool>, Condvar)>,
}

impl TelemetryState {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
                .with_memory(MemoryRefreshKind::everything()),
        );
        let mut networks = Networks::new_with_refreshed_list();
        let initial = sample_snapshot(&mut sys, &mut networks, 0, 0);

        Self {
            system: Mutex::new(sys),
            networks: Mutex::new(networks),
            latest_metrics: Mutex::new(initial),
            last_sampled_at: Mutex::new(Instant::now()),
            wakeup: Arc::new((Mutex::new(false), Condvar::new())),
        }
    }

    pub fn notify_wakeup(&self) {
        let (lock, cvar) = &*self.wakeup;
        if let Ok(mut notified) = lock.lock() {
            *notified = true;
            cvar.notify_one();
        }
    }

    pub fn cached_or_fresh(&self, max_age: Duration) -> SystemMetrics {
        let is_stale = {
            let ts = self
                .last_sampled_at
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            ts.elapsed() > max_age
        };

        if !is_stale {
            let cached = self
                .latest_metrics
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if cached.total_memory > 0 {
                return cached.clone();
            }
        }

        // Hidden-pill / cold-cache safeguard: do a 2-point 180ms CPU delta sample
        // so MCP clients never receive stale or 0% CPU readings.
        {
            let mut sys = self.system.lock().unwrap_or_else(|e| e.into_inner());
            sys.refresh_cpu_specifics(CpuRefreshKind::nothing().with_cpu_usage());
        }
        std::thread::sleep(Duration::from_millis(180));

        let snapshot = {
            let mut sys = self.system.lock().unwrap_or_else(|e| e.into_inner());
            let mut networks = self.networks.lock().unwrap_or_else(|e| e.into_inner());
            sample_snapshot(&mut sys, &mut networks, 0, 0)
        };

        if let Ok(mut cached) = self.latest_metrics.lock() {
            *cached = snapshot.clone();
        }
        if let Ok(mut ts) = self.last_sampled_at.lock() {
            *ts = Instant::now();
        }

        snapshot
    }
}

#[cfg(windows)]
#[allow(non_snake_case, non_camel_case_types)]
#[repr(C)]
struct SYSTEM_POWER_STATUS {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[cfg(windows)]
extern "system" {
    #[allow(non_snake_case)]
    fn GetSystemPowerStatus(lpSystemPowerStatus: *mut SYSTEM_POWER_STATUS) -> i32;
}

#[cfg(windows)]
pub fn get_native_battery_status() -> (bool, u8, bool) {
    let mut status = SYSTEM_POWER_STATUS {
        ac_line_status: 255,
        battery_flag: 255,
        battery_life_percent: 255,
        system_status_flag: 0,
        battery_life_time: 0,
        battery_full_life_time: 0,
    };
    if unsafe { GetSystemPowerStatus(&mut status) } != 0 {
        if status.battery_flag != 128
            && status.battery_flag != 255
            && status.battery_life_percent <= 100
        {
            let is_charging = (status.battery_flag & 8) != 0 || status.ac_line_status == 1;
            return (true, status.battery_life_percent, is_charging);
        }
    }
    (false, 0, false)
}

#[cfg(not(windows))]
pub fn get_native_battery_status() -> (bool, u8, bool) {
    (false, 0, false)
}

/// Returns `true` if the interface name appears to represent a physical adapter.
/// Preserved from AndrewWangDev/Monitor_Tool (MIT License).
pub fn is_physical_interface(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    if n.is_empty() || n == "lo" {
        return false;
    }

    const IGNORED_KEYWORDS: &[&str] = &[
        "loopback",
        "vethernet",
        "virtual",
        "vmware",
        "docker",
        "hyper-v",
        "wsl",
        "npcap",
        "tailscale",
        "wireguard",
        "bluetooth",
    ];

    !IGNORED_KEYWORDS.iter().any(|kw| n.contains(kw))
}

pub fn sample_snapshot(
    sys: &mut System,
    networks: &mut Networks,
    rx_speed: u64,
    tx_speed: u64,
) -> SystemMetrics {
    sys.refresh_cpu_specifics(CpuRefreshKind::nothing().with_cpu_usage());
    sys.refresh_memory();
    networks.refresh(true);

    let cpu_usage = sys.global_cpu_usage();
    let total_memory = sys.total_memory();
    let used_memory = sys.used_memory();

    let (total_rx, total_tx) = networks
        .iter()
        .filter(|(name, _)| is_physical_interface(name))
        .fold((0u64, 0u64), |acc, (_, data)| {
            (
                acc.0.saturating_add(data.total_received()),
                acc.1.saturating_add(data.total_transmitted()),
            )
        });

    let (battery_available, battery_level, is_charging) = get_native_battery_status();

    SystemMetrics {
        cpu_usage,
        total_memory,
        used_memory,
        total_rx,
        total_tx,
        rx_speed,
        tx_speed,
        battery_available,
        battery_level,
        is_charging,
    }
}

#[cfg(test)]
mod tests {
    use super::is_physical_interface;

    #[test]
    fn filters_loopback_and_virtual_adapters() {
        assert!(!is_physical_interface("lo"));
        assert!(!is_physical_interface("LO"));
        assert!(!is_physical_interface("Loopback Pseudo-Interface 1"));
        assert!(!is_physical_interface("vEthernet (WSL)"));
        assert!(!is_physical_interface("VMware Network Adapter VMnet8"));
        assert!(!is_physical_interface("DockerNAT"));
        assert!(!is_physical_interface("Tailscale Tunnel"));
        assert!(!is_physical_interface("WireGuard Tunnel"));
        assert!(!is_physical_interface("Npcap Loopback Adapter"));
        assert!(!is_physical_interface(""));
        assert!(!is_physical_interface("   "));
    }

    #[test]
    fn retains_physical_adapters_including_local_area_connection() {
        assert!(is_physical_interface("Local Area Connection"));
        assert!(is_physical_interface("Local Area Connection* 2"));
        assert!(is_physical_interface("Ethernet"));
        assert!(is_physical_interface("Wi-Fi"));
        assert!(is_physical_interface("en0"));
        assert!(is_physical_interface("wlan0"));
    }
}
