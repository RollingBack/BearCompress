use crate::analysis::FileAnalysis;
use crate::hardware::{calculate_optimal_threads, is_system_heavily_loaded, HardwareInfo};

/// 三档压缩策略
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompressionTier {
    Fast,
    Normal,
    Extreme,
}

/// 用户偏好（含自动）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierPreference {
    Auto,
    Fast,
    Normal,
    Extreme,
}

impl TierPreference {
    pub fn from_str(s: &str) -> Self {
        Self::try_from_str(s).unwrap_or(TierPreference::Auto)
    }

    pub fn try_from_str(s: &str) -> Result<Self, &'static str> {
        match s.to_lowercase().as_str() {
            "auto" => Ok(TierPreference::Auto),
            "fast" => Ok(TierPreference::Fast),
            "normal" => Ok(TierPreference::Normal),
            "extreme" => Ok(TierPreference::Extreme),
            _ => Err("invalid_tier"),
        }
    }
}

impl CompressionTier {
    pub fn i18n_key(self) -> &'static str {
        match self {
            CompressionTier::Fast => "tier.fast",
            CompressionTier::Normal => "tier.normal",
            CompressionTier::Extreme => "tier.extreme",
        }
    }

    pub fn compression_level(self) -> i32 {
        match self {
            CompressionTier::Fast => 1,
            CompressionTier::Normal => 5,
            CompressionTier::Extreme => 9,
        }
    }

    pub fn zstd_level(self, hw: &HardwareInfo) -> i32 {
        match self {
            CompressionTier::Fast => 3,
            CompressionTier::Normal => 9,
            CompressionTier::Extreme => {
                if hw.available_memory > 4 * 1024 * 1024 * 1024 {
                    19
                } else {
                    15
                }
            }
        }
    }

    pub fn zip_level(self) -> i32 {
        match self {
            CompressionTier::Fast => 1,
            CompressionTier::Normal => 6,
            CompressionTier::Extreme => 9,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CompressionStrategy {
    pub tier: CompressionTier,
    pub compression_level: i32,
    pub zstd_level: i32,
    pub threads: usize,
    pub description: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DecompressionStrategy {
    pub threads: usize,
    pub description: String,
}

pub fn resolve_tier_auto(
    file_analysis: &FileAnalysis,
    hardware_info: &HardwareInfo,
) -> CompressionTier {
    let size_mb = file_analysis.total_size / (1024 * 1024);
    let mem_gb = hardware_info.available_memory as f64 / (1024.0 * 1024.0 * 1024.0);

    if is_system_heavily_loaded(hardware_info) || mem_gb < 1.0 {
        return CompressionTier::Fast;
    }

    if size_mb >= 512 && mem_gb >= 4.0 && hardware_info.cpu_usage < 50.0 {
        return CompressionTier::Extreme;
    }

    CompressionTier::Normal
}

pub fn resolve_tier(
    preference: TierPreference,
    file_analysis: &FileAnalysis,
    hardware_info: &HardwareInfo,
) -> CompressionTier {
    match preference {
        TierPreference::Auto => resolve_tier_auto(file_analysis, hardware_info),
        TierPreference::Fast => CompressionTier::Fast,
        TierPreference::Normal => CompressionTier::Normal,
        TierPreference::Extreme => {
            if hardware_info.available_memory < 1024 * 1024 * 1024 {
                CompressionTier::Normal
            } else {
                CompressionTier::Extreme
            }
        }
    }
}

fn threads_for_tier(
    tier: CompressionTier,
    hardware_info: &HardwareInfo,
    file_analysis: &FileAnalysis,
) -> usize {
    let size_mb = file_analysis.total_size / (1024 * 1024);
    let base = calculate_optimal_threads(hardware_info, size_mb);

    let tier_threads = match tier {
        CompressionTier::Fast => base,
        CompressionTier::Normal => (base * 3 / 4).max(1),
        CompressionTier::Extreme => (base / 2).max(1),
    };

    if is_system_heavily_loaded(hardware_info) {
        (tier_threads / 2).max(1)
    } else {
        tier_threads.max(1)
    }
}

pub fn determine_compression_strategy(
    file_analysis: &FileAnalysis,
    hardware_info: &HardwareInfo,
    preference: TierPreference,
) -> CompressionStrategy {
    let tier = resolve_tier(preference, file_analysis, hardware_info);
    let threads = threads_for_tier(tier, hardware_info, file_analysis);

    CompressionStrategy {
        tier,
        compression_level: tier.compression_level(),
        zstd_level: tier.zstd_level(hardware_info),
        threads,
        description: tier.i18n_key().to_string(),
    }
}

pub fn determine_decompression_strategy(
    file_analysis: &FileAnalysis,
    hardware_info: &HardwareInfo,
) -> DecompressionStrategy {
    let size_mb = file_analysis.total_size / (1024 * 1024);
    let mut threads = calculate_optimal_threads(hardware_info, size_mb);

    if is_system_heavily_loaded(hardware_info) {
        threads = (threads / 2).max(1);
    }

    DecompressionStrategy {
        threads,
        description: "strategy.desc.fast_decompress".to_string(),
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
    pub tier: String,
    pub tier_key: String,
    pub action_key: String,
    pub action_params: Vec<String>,
}

pub fn generate_strategy_report(
    file_analysis: &FileAnalysis,
    hardware_info: &HardwareInfo,
    is_compress: bool,
    preference: TierPreference,
) -> StrategyReport {
    let size_mb = file_analysis.total_size as f64 / (1024.0 * 1024.0);
    let memory_gb = hardware_info.available_memory as f64 / (1024.0 * 1024.0 * 1024.0);

    let (tier, action_key, action_params) = if is_compress {
        let strategy = determine_compression_strategy(file_analysis, hardware_info, preference);
        let tier_key = strategy.tier.i18n_key();
        (
            strategy.tier,
            "strategy.compress".to_string(),
            vec![
                tier_key.to_string(),
                strategy.threads.to_string(),
                strategy.zstd_level.to_string(),
            ],
        )
    } else {
        let strategy = determine_decompression_strategy(file_analysis, hardware_info);
        (
            CompressionTier::Normal,
            "strategy.decompress".to_string(),
            vec![strategy.threads.to_string(), strategy.description.clone()],
        )
    };

    let tier_key = tier.i18n_key();

    StrategyReport {
        file_size_mb: size_mb,
        file_count: file_analysis.file_count,
        cpu_cores: hardware_info.cpu_cores,
        p_cores: hardware_info.p_cores,
        e_cores: hardware_info.e_cores,
        cpu_usage: hardware_info.cpu_usage,
        available_memory_gb: memory_gb,
        tier: tier_key.replace("tier.", ""),
        tier_key: tier_key.to_string(),
        action_key,
        action_params,
    }
}
