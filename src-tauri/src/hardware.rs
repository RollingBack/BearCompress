use sysinfo::System;

#[derive(Debug, Clone, serde::Serialize)]
pub struct HardwareInfo {
    pub cpu_cores: usize, // 逻辑核心总数
    pub p_cores: usize,   // 估计的高性能核心 (P-cores)
    pub e_cores: usize,   // 估计的能效核心 (E-cores)
    pub cpu_usage: f32,
    pub total_memory: u64,
    pub available_memory: u64,
}

pub fn get_hardware_info() -> HardwareInfo {
    let mut sys = System::new_all();

    // 刷新一次以获取初始状态
    sys.refresh_cpu_all();
    sys.refresh_memory();

    let logical_cores = sys.cpus().len();
    // sysinfo 0.39+ 把 physical_core_count 从方法改成了关联函数 (无 self)
    let physical_cores = System::physical_core_count().unwrap_or(logical_cores);

    // 启发式识别 P-Core 和 E-Core (针对 Intel 混合架构)
    // P-Core 通常支持超线程 (SMT)，E-Core 则不支持
    let (p_cores_est, e_cores_est) = if logical_cores > physical_cores {
        let p = logical_cores - physical_cores;
        let e = physical_cores - p;
        (p, e)
    } else {
        // 非混合架构
        (physical_cores, 0)
    };

    let cpu_usage = if logical_cores > 0 {
        sys.cpus().iter().map(|cpu| cpu.cpu_usage()).sum::<f32>() / logical_cores as f32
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
    // 调低阈值以更早触发负载保护，确保“无感”
    hardware_info.cpu_usage > 70.0
        || (hardware_info.total_memory > 0
            && hardware_info.available_memory < hardware_info.total_memory / 5)
}

pub fn calculate_optimal_threads(hardware_info: &HardwareInfo, file_size_mb: u64) -> usize {
    let p_cores = hardware_info.p_cores;

    // “无感”调度策略：
    // 1. 尽可能跑在 P-Core 上以保证速度
    // 2. 始终保留所有的 E-Core 和至少一个 P-Core 线程给用户系统

    let target_threads = if p_cores > 0 {
        if p_cores > 2 {
            p_cores - 1 // 留一个 P-Core 给系统响应
        } else {
            1
        }
    } else {
        // 传统架构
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
