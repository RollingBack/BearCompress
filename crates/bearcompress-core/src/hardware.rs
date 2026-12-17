use std::sync::{Mutex, OnceLock};
use sysinfo::System;

#[derive(Debug, Clone, serde::Serialize)]
pub struct HardwareInfo {
    pub cpu_cores: usize,
    pub p_cores: usize,
    pub e_cores: usize,
    pub cpu_usage: f32,
    pub total_memory: u64,
    pub available_memory: u64,
}

/// sysinfo 0.40: `System::new` returns `Err` on unsupported platforms.
/// Cache the failure as `None` so callers can fall back to neutral values.
fn system_handle() -> Option<&'static Mutex<System>> {
    static SYS: OnceLock<Option<Mutex<System>>> = OnceLock::new();
    SYS.get_or_init(|| System::new().ok().map(Mutex::new)).as_ref()
}

pub fn get_hardware_info() -> HardwareInfo {
    let Some(handle) = system_handle() else {
        return HardwareInfo {
            cpu_cores: 0,
            p_cores: 0,
            e_cores: 0,
            cpu_usage: 0.0,
            total_memory: 0,
            available_memory: 0,
        };
    };
    let mut sys = handle.lock().unwrap_or_else(|e| e.into_inner());

    sys.refresh_cpu_all();
    sys.refresh_memory();

    let logical_cores = sys.cpus().len();
    let physical_cores = System::physical_core_count().unwrap_or(logical_cores);

    let (p_cores_est, e_cores_est) = {
        // sysinfo 无法区分 Intel P/E 核；超线程也不代表 E 核。保守地将全部物理核视为性能核。
        (physical_cores, 0)
    };

    let cpu_usage = if logical_cores > 0 {
        sys.cpus().iter().map(|cpu| cpu.usage()).sum::<f32>() / logical_cores as f32
    } else {
        0.0
    };

    HardwareInfo {
        cpu_cores: logical_cores,
        p_cores: p_cores_est,
        e_cores: e_cores_est,
        cpu_usage,
        total_memory: sys.total_memory(),
        available_memory: sys.available_memory(),
    }
}

pub fn is_system_heavily_loaded(hardware_info: &HardwareInfo) -> bool {
    hardware_info.cpu_usage > 70.0
        || (hardware_info.total_memory > 0
            && hardware_info.available_memory < hardware_info.total_memory / 5)
}

pub fn calculate_optimal_threads(hardware_info: &HardwareInfo, file_size_mb: u64) -> usize {
    let p_cores = hardware_info.p_cores;

    let target_threads = if p_cores > 0 {
        if p_cores > 2 {
            p_cores - 1
        } else {
            1
        }
    } else {
        let cores = hardware_info.cpu_cores;
        if cores > 4 {
            cores - 2
        } else if cores > 1 {
            cores - 1
        } else {
            1
        }
    };

    if file_size_mb < 50 {
        return 1;
    }
    target_threads.max(1)
}
