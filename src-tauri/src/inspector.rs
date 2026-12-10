use netstat2::{
    get_sockets_info, AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use sysinfo::{Pid, ProcessesToUpdate, System};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory_bytes: u64,
    pub start_time: u64,
    pub exe_path: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ListeningPort {
    pub port: u16,
    pub local_addr: String,
    pub protocol: String,
    pub pid: u32,
    pub process_name: String,
    pub start_time: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct KillResult {
    pub killed: bool,
    pub access_denied: bool,
    pub message: String,
}

pub fn sort_processes(list: &mut [ProcessInfo], sort_by: &str, descending: bool) {
    list.sort_by(|a, b| {
        let ord = match sort_by {
            "memory" => a
                .memory_bytes
                .cmp(&b.memory_bytes)
                .then_with(|| a.cpu_usage.total_cmp(&b.cpu_usage)),
            "name" => a
                .name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| a.pid.cmp(&b.pid)),
            "pid" => a.pid.cmp(&b.pid),
            _ => a
                .cpu_usage
                .total_cmp(&b.cpu_usage)
                .then_with(|| a.memory_bytes.cmp(&b.memory_bytes)),
        };
        let ordered = if descending { ord.reverse() } else { ord };
        ordered.then_with(|| a.pid.cmp(&b.pid))
    });
}

pub fn list_processes_sorted(
    system: &Mutex<System>,
    limit: usize,
    sort_by: &str,
    descending: bool,
) -> Vec<ProcessInfo> {
    let mut sys = system.lock().unwrap_or_else(|e| e.into_inner());
    sys.refresh_processes(ProcessesToUpdate::All, true);

    let mut list: Vec<ProcessInfo> = sys
        .processes()
        .values()
        .map(|p| ProcessInfo {
            pid: p.pid().as_u32(),
            name: p.name().to_string_lossy().into_owned(),
            cpu_usage: p.cpu_usage(),
            memory_bytes: p.memory(),
            start_time: p.start_time(),
            exe_path: p
                .exe()
                .map(|path| path.to_string_lossy().into_owned())
                .unwrap_or_default(),
        })
        .collect();

    sort_processes(&mut list, sort_by, descending);
    list.truncate(limit.clamp(1, 200));
    list
}

pub fn list_top_processes(system: &Mutex<System>, limit: usize) -> Vec<ProcessInfo> {
    list_processes_sorted(system, limit, "cpu", true)
}

pub fn list_listening_ports(
    system: &Mutex<System>,
    port_min: Option<u16>,
    port_max: Option<u16>,
) -> Result<Vec<ListeningPort>, String> {
    let proc_map: HashMap<u32, (String, u64)> = {
        let mut sys = system.lock().unwrap_or_else(|e| e.into_inner());
        sys.refresh_processes(ProcessesToUpdate::All, true);
        sys.processes()
            .values()
            .map(|p| {
                (
                    p.pid().as_u32(),
                    (p.name().to_string_lossy().into_owned(), p.start_time()),
                )
            })
            .collect()
    };

    let sockets = get_sockets_info(
        AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6,
        ProtocolFlags::TCP,
    )
    .map_err(|e| format!("Failed querying OS socket table: {e}"))?;

    let mut seen: HashSet<(u16, u32, String)> = HashSet::new();
    let mut results = Vec::new();

    for si in sockets {
        if let ProtocolSocketInfo::Tcp(tcp) = si.protocol_socket_info {
            if tcp.state != TcpState::Listen {
                continue;
            }
            if let Some(min) = port_min {
                if tcp.local_port < min {
                    continue;
                }
            }
            if let Some(max) = port_max {
                if tcp.local_port > max {
                    continue;
                }
            }

            let addr_str = tcp.local_addr.to_string();
            let pids = if si.associated_pids.is_empty() {
                vec![0]
            } else {
                si.associated_pids
            };

            for pid in pids {
                if !seen.insert((tcp.local_port, pid, addr_str.clone())) {
                    continue;
                }
                let (process_name, start_time) = proc_map
                    .get(&pid)
                    .cloned()
                    .unwrap_or_else(|| ("System / Unknown".to_string(), 0));

                results.push(ListeningPort {
                    port: tcp.local_port,
                    local_addr: addr_str.clone(),
                    protocol: "TCP".to_string(),
                    pid,
                    process_name,
                    start_time,
                });
            }
        }
    }

    results.sort_by(|a, b| a.port.cmp(&b.port).then_with(|| a.pid.cmp(&b.pid)));
    Ok(results)
}

/// Safely terminates a process after verifying `(pid, expected_start_time)` to
/// prevent PID-reuse race conditions.
pub fn kill_process_safe(
    system: &Mutex<System>,
    pid: u32,
    expected_start_time: u64,
) -> KillResult {
    if pid == 0 || pid == std::process::id() {
        return KillResult {
            killed: false,
            access_denied: false,
            message: "Refusing to terminate PID 0 or CommandHUD itself.".to_string(),
        };
    }

    let mut sys = system.lock().unwrap_or_else(|e| e.into_inner());
    let target_pid = Pid::from_u32(pid);
    sys.refresh_processes(ProcessesToUpdate::Some(&[target_pid]), true);

    match sys.process(target_pid) {
        None => KillResult {
            killed: false,
            access_denied: false,
            message: format!("Process PID {pid} is no longer running."),
        },
        Some(proc) => {
            if expected_start_time > 0 && proc.start_time() != expected_start_time {
                return KillResult {
                    killed: false,
                    access_denied: false,
                    message: format!(
                        "Aborted: PID {pid} was recycled (expected start_time {expected_start_time}, got {}).",
                        proc.start_time()
                    ),
                };
            }

            let name = proc.name().to_string_lossy().into_owned();
            if proc.kill() {
                KillResult {
                    killed: true,
                    access_denied: false,
                    message: format!("Terminated {name} (PID {pid})."),
                }
            } else {
                KillResult {
                    killed: false,
                    access_denied: true,
                    message: format!(
                        "Access denied killing {name} (PID {pid}). Retry with Administrator privileges."
                    ),
                }
            }
        }
    }
}

#[cfg(windows)]
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: *mut core::ffi::c_void,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> isize;
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// On-demand UAC elevation fallback for a single PID kill without elevating
/// the entire CommandHUD desktop process.
#[cfg(windows)]
pub fn kill_process_elevated(pid: u32) -> Result<String, String> {
    if pid == 0 || pid == std::process::id() {
        return Err("Refusing to terminate PID 0 or CommandHUD itself.".to_string());
    }
    let verb = to_wide_null("runas");
    let file = to_wide_null("taskkill.exe");
    let params = to_wide_null(&format!("/PID {pid} /F"));

    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            0, // SW_HIDE
        )
    };

    if rc > 32 {
        Ok(format!("Elevated taskkill requested for PID {pid}."))
    } else {
        Err(format!(
            "UAC elevation cancelled or failed (ShellExecuteW code {rc})."
        ))
    }
}

#[cfg(not(windows))]
pub fn kill_process_elevated(_pid: u32) -> Result<String, String> {
    Err("On-demand UAC elevation is only supported on Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::{sort_processes, ProcessInfo};

    fn sample_procs() -> Vec<ProcessInfo> {
        vec![
            ProcessInfo {
                pid: 200,
                name: "chrome.exe".into(),
                cpu_usage: 5.0,
                memory_bytes: 2_000,
                start_time: 1,
                exe_path: String::new(),
            },
            ProcessInfo {
                pid: 100,
                name: "node.exe".into(),
                cpu_usage: 45.0,
                memory_bytes: 500,
                start_time: 1,
                exe_path: String::new(),
            },
            ProcessInfo {
                pid: 300,
                name: "Code.exe".into(),
                cpu_usage: 12.0,
                memory_bytes: 1_200,
                start_time: 1,
                exe_path: String::new(),
            },
        ]
    }

    #[test]
    fn sorts_by_cpu_memory_name_and_pid() {
        let mut list = sample_procs();
        sort_processes(&mut list, "cpu", true);
        assert_eq!(list[0].pid, 100);

        sort_processes(&mut list, "memory", true);
        assert_eq!(list[0].pid, 200);

        sort_processes(&mut list, "memory", false);
        assert_eq!(list[0].pid, 100);

        sort_processes(&mut list, "name", false);
        assert_eq!(list[0].name, "chrome.exe");

        sort_processes(&mut list, "pid", true);
        assert_eq!(list[0].pid, 300);
    }
}
