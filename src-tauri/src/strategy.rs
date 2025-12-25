use crate::file_analyzer::FileAnalysis;
use crate::hardware::{calculate_optimal_threads, is_system_heavily_loaded, HardwareInfo};

#[derive(Debug, Clone, serde::Serialize)]
pub struct CompressionStrategy {
    pub compression_level: i32,        // 压缩级别 (0-9)
    pub threads: usize,                // 线程数
    pub use_dictionary: bool,          // 是否使用字典
    pub solid_block_size: Option<u64>, // 固实块大小
    pub description: String,           // 策略描述
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DecompressionStrategy {
    pub threads: usize,      // 线程数
    pub description: String, // 策略描述
}

/// 压缩级别枚举
#[derive(Debug, Clone, Copy)]
pub enum CompressionLevel {
    Fastest, // 最快速度，最大文件
    Fast,    // 快速，较大文件
    Normal,  // 平衡
    Maximum, // 最大压缩
    Ultra,   // 超高压缩（慢）
}

impl CompressionLevel {
    fn to_value(&self) -> i32 {
        match self {
            CompressionLevel::Fastest => 0,
            CompressionLevel::Fast => 3,
            CompressionLevel::Normal => 5,
            CompressionLevel::Maximum => 7,
            CompressionLevel::Ultra => 9,
        }
    }
}

/// 智能决定压缩策略
pub fn determine_compression_strategy(
    file_analysis: &FileAnalysis,
    hardware_info: &HardwareInfo,
) -> CompressionStrategy {
    let size_mb = file_analysis.total_size / (1024 * 1024);
    let system_loaded = is_system_heavily_loaded(hardware_info);

    // 计算最优线程数
    let mut threads = calculate_optimal_threads(hardware_info, size_mb);

    // 如果系统负载高，进一步减少线程数
    if system_loaded {
        threads = (threads / 2).max(1);
    }

    // 决定压缩级别
    let (compression_level, description) = if system_loaded {
        // 系统负载高，使用速度最快的模式
        (
            CompressionLevel::Fastest.to_value(),
            "strategy.desc.high_load".to_string(),
        )
    } else if hardware_info.available_memory < 1024 * 1024 * 1024 {
        // 内存少于1GB，保守策略
        (
            CompressionLevel::Fast.to_value(),
            "strategy.desc.low_memory".to_string(),
        )
    } else if size_mb < 100 {
        (
            CompressionLevel::Normal.to_value(),
            "strategy.desc.small_file".to_string(),
        )
    } else if size_mb < 2048 {
        (
            CompressionLevel::Maximum.to_value(),
            "strategy.desc.multi_thread".to_string(),
        )
    } else {
        // 只有在内存充足（>4GB空闲）时才开启 Ultra
        if hardware_info.available_memory > 4 * 1024 * 1024 * 1024 {
            (
                CompressionLevel::Ultra.to_value(),
                "strategy.desc.ultra".to_string(),
            )
        } else {
            (
                CompressionLevel::Maximum.to_value(),
                "strategy.desc.balance".to_string(),
            )
        }
    };

    // 固实块大小（用于固实压缩）
    let solid_block_size = if file_analysis.is_single_file {
        None // 单个文件不需要固实压缩
    } else if size_mb > 1024 && hardware_info.available_memory > 512 * 1024 * 1024 {
        Some(1024 * 1024 * 1024) // 1GB
    } else {
        None
    };

    CompressionStrategy {
        compression_level,
        threads,
        use_dictionary: !file_analysis.is_single_file && size_mb > 100,
        solid_block_size,
        description,
    }
}

/// 智能决定解压策略
pub fn determine_decompression_strategy(
    file_analysis: &FileAnalysis,
    hardware_info: &HardwareInfo,
) -> DecompressionStrategy {
    let size_mb = file_analysis.total_size / (1024 * 1024);
    let system_loaded = is_system_heavily_loaded(hardware_info);

    // 解压通常比压缩快，可以使用更多线程
    let mut threads = calculate_optimal_threads(hardware_info, size_mb);

    // 如果系统负载高，减少线程数
    if system_loaded {
        threads = (threads / 2).max(1);
    }

    let description = if size_mb > 1024 {
        "strategy.desc.big_file".to_string()
    } else {
        "strategy.desc.fast_decompress".to_string()
    };

    DecompressionStrategy {
        threads,
        description,
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct StrategyReport {
    pub file_size_mb: f64,
    pub file_count: usize,
    pub cpu_cores: usize,
    pub p_cores: usize,
    pub e_cores: usize,
    pub cpu_usage: f32,
    pub available_memory_gb: f64,
    pub recommended_action: String, // Keep for backward compatibility or direct use if key not found
    pub action_key: String,         // I18n Key
    pub action_params: Vec<String>, // Parameters like threads
}

/// 生成策略报告
pub fn generate_strategy_report(
    file_analysis: &FileAnalysis,
    hardware_info: &HardwareInfo,
    is_compress: bool,
) -> StrategyReport {
    let size_mb = file_analysis.total_size as f64 / (1024.0 * 1024.0);
    let memory_gb = hardware_info.available_memory as f64 / (1024.0 * 1024.0 * 1024.0);

    let (action_key, action_params, recommended_action) = if is_compress {
        let strategy = determine_compression_strategy(file_analysis, hardware_info);
        let level_key = match strategy.compression_level {
            0 => "level.fastest",
            1..=3 => "level.fast",
            4..=5 => "level.normal",
            6..=7 => "level.maximum",
            _ => "level.ultra",
        };
        (
            "strategy.compress".to_string(),
            vec![
                level_key.to_string(),
                strategy.threads.to_string(),
                strategy.description.clone(),
            ],
            format!(
                "Recommend {} compression, {} threads",
                level_key, strategy.threads
            ),
        )
    } else {
        let strategy = determine_decompression_strategy(file_analysis, hardware_info);
        (
            "strategy.decompress".to_string(),
            vec![strategy.threads.to_string(), strategy.description.clone()],
            format!("{} threads decompress", strategy.threads),
        )
    };

    StrategyReport {
        file_size_mb: size_mb,
        file_count: file_analysis.file_count,
        cpu_cores: hardware_info.cpu_cores,
        p_cores: hardware_info.p_cores,
        e_cores: hardware_info.e_cores,
        cpu_usage: hardware_info.cpu_usage,
        available_memory_gb: memory_gb,
        recommended_action,
        action_key,
        action_params,
    }
}
