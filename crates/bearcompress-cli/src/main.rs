use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bearcompress_core::*;
use clap::Parser;

/// Shared configuration for compress / decompress batch operations.
#[derive(Debug, Clone)]
struct BatchConfig {
    format: String,
    tier: String,
    show_report: bool,
    compute_sha: bool,
    show_stats: bool,
    continue_on_exists: bool,
    output: Option<PathBuf>,
}

#[derive(clap::Parser)]
#[command(
    name = "bearcompress",
    about = "BearCompress CLI — ZSTD-preferring compression tool with hardware-aware tiered strategy",
    version
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Show compression strategy report before starting.
    #[arg(global = true, long, short)]
    report: bool,

    /// Compute and display SHA-256 of the output archive.
    #[arg(global = true, long, short)]
    sha256: bool,

    /// Show detailed statistics after completion (JSON).
    #[arg(global = true, long, short = 'J')]
    stats: bool,
}

#[derive(clap::Subcommand)]
enum Commands {
    /// Compress a file or directory.
    Compress {
        /// Source file or directory to compress (omitted when using --list).
        source: Option<PathBuf>,

        /// Output archive path (default: auto-derived from source name).
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Archive format (zst, zip, 7z, tar, tar.gz, tar.xz, bz2).
        #[arg(short, long, default_value = "zst")]
        format: String,

        /// Compression tier: auto, fast, normal, extreme.
        #[arg(short, long, default_value = "auto")]
        tier: String,

        /// Read source paths from a file (one per line), process each.
        #[arg(long, short = 'l')]
        list: Option<PathBuf>,

        /// Skip items whose output already exists.
        #[arg(long, short = 'c')]
        resume: bool,
    },

    /// Decompress an archive.
    Decompress {
        /// Source archive path (omitted when using --list).
        source: Option<PathBuf>,

        /// Output directory (default: next unique path derived from source name).
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Read source paths from a file (one per line), process each.
        #[arg(long, short = 'l')]
        list: Option<PathBuf>,

        /// Skip items whose output already exists.
        #[arg(long, short = 'c')]
        resume: bool,
    },

    /// Verify an archive's integrity.
    Verify {
        /// Archive path to verify.
        path: PathBuf,
    },

    /// Show information about an archive or file (analysis only, no compression).
    Info {
        /// File or directory to analyze.
        path: PathBuf,
    },

    /// List supported archive formats.
    ListFormats,

    /// Batch compress/decompress from a list of paths.
    Batch {
        #[command(subcommand)]
        action: BatchAction,
    },
}

#[derive(clap::Subcommand)]
enum BatchAction {
    /// Batch compress files from a list.
    Compress {
        /// Path to a file containing source paths (one per line).
        /// If omitted, reads from stdin.
        list: Option<PathBuf>,

        /// Archive format.
        #[arg(short, long, default_value = "zst")]
        format: String,

        /// Compression tier.
        #[arg(short, long, default_value = "auto")]
        tier: String,

        /// Output directory (applied to all items).
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Skip items whose output already exists.
        #[arg(long, short = 'c')]
        resume: bool,

        /// Number of parallel workers (0 = auto).
        #[arg(long, default_value = "0")]
        parallel: usize,
    },

    /// Batch decompress archives from a list.
    Decompress {
        /// Path to a file containing archive paths (one per line).
        /// If omitted, reads from stdin.
        list: Option<PathBuf>,

        /// Output directory (applied to all items).
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Skip items whose output already exists.
        #[arg(long, short = 'c')]
        resume: bool,

        /// Number of parallel workers (0 = auto).
        #[arg(long, default_value = "0")]
        parallel: usize,
    },
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        Commands::Compress {
            source,
            output,
            format,
            tier,
            list,
            resume,
        } => {
            if let Some(list_path) = list {
                batch_compress_from_file(&list_path, &BatchConfig {
                    format, tier,
                    show_report: cli.report,
                    compute_sha: cli.sha256,
                    show_stats: cli.stats,
                    continue_on_exists: resume,
                    output,
                })
            } else if let Some(src) = source {
                cmd_compress(src, output, &format, &tier, cli.report, cli.sha256, cli.stats)
            } else {
                eprintln!("Error: provide either <source> or --list <file>.");
                None
            }
        }
        Commands::Decompress { source, output, list, resume } => {
            if let Some(list_path) = list {
                batch_decompress_from_file(&list_path, &BatchConfig {
                    format: String::new(),
                    tier: String::new(),
                    show_report: cli.report,
                    compute_sha: false,
                    show_stats: cli.stats,
                    continue_on_exists: resume,
                    output,
                })
            } else if let Some(src) = source {
                cmd_decompress(src, output, cli.report, cli.stats)
            } else {
                eprintln!("Error: provide either <source> or --list <file>.");
                None
            }
        }
        Commands::Verify { path } => cmd_verify(path),
        Commands::Info { path } => cmd_info(path),
        Commands::ListFormats => cmd_list_formats(),
        Commands::Batch { action } => cmd_batch(action, cli.report, cli.sha256, cli.stats),
    };

    if let Some(false) = result {
        std::process::exit(1);
    }
}

fn build_token(ctrl_c_flag: &Arc<AtomicBool>) -> CancelToken {
    let token = CancelToken::new();
    let token_for_thread = token.clone();
    let flag = ctrl_c_flag.clone();
    std::thread::spawn(move || {
        loop {
            if flag.load(Ordering::Relaxed) {
                token_for_thread.cancel();
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    token
}

struct CliProgress {
    start: Instant,
}

impl CliProgress {
    fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }

    fn report(&self, p: &Progress) {
        if p.is_indeterminate {
            eprint!("  \r{} ...", p.message.key);
            std::io::Write::flush(&mut std::io::stderr()).ok();
        } else if p.total > 0 {
            let elapsed = self.start.elapsed().as_secs_f64();
            let eta_str = p.eta_seconds()
                .map(|s| format!(" ETA {s:.0}s"))
                .unwrap_or_default();
            eprint!(
                "\r  [{:>5}] {}/{} ({}%) {} — {}{} ({}s)",
                format!("{:.1}%", p.percentage),
                format_size(p.current as u64),
                format_size(p.total as u64),
                p.percentage as usize,
                p.message.key,
                format_size(p.total as u64),
                eta_str,
                format!("{:.1}", elapsed),
            );
            if p.percentage >= 100.0 {
                eprintln!();
            }
        }
    }
}

impl ProgressReporter for CliProgress {
    fn report(&mut self, p: Progress) {
        CliProgress::report(self, &p);
    }
}

// ── Compress ──────────────────────────────────────────────────────

fn cmd_compress(
    source: PathBuf,
    output: Option<PathBuf>,
    format_str: &str,
    tier: &str,
    show_report: bool,
    compute_sha: bool,
    show_stats: bool,
) -> Option<bool> {
    let hw = get_hardware_info();

    let tier_pref = match TierPreference::try_from_str(tier) {
        Ok(t) => t,
        Err(_) => {
            eprintln!("Error: invalid tier '{}'. Use: auto, fast, normal, extreme.", tier);
            return None;
        }
    };

    let analysis = match analyze_path(&source) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Error: {}", e);
            return None;
        }
    };

    let strategy = determine_compression_strategy(&analysis, &hw, tier_pref);

    if show_report {
        let report = generate_strategy_report(&analysis, &hw, true, tier_pref);
        println!("--- Compression Strategy Report ---");
        println!("  Source:       {}", analysis.path);
        println!("  Format:       {}", format_str);
        println!("  Tier:         {}", report.tier);
        println!("  Compression:  level {} (zstd level {})", strategy.compression_level, strategy.zstd_level);
        println!("  Threads:      {}", strategy.threads);
        println!("  CPU:          {} cores ({}P + {}E, usage {:.1}%)", report.cpu_cores, report.p_cores, report.e_cores, report.cpu_usage);
        println!("  Memory:       {:.1} GB available", report.available_memory_gb);
        println!("  Files:        {} files, {} dirs", analysis.file_count, analysis.dir_count);
        println!("  Size:         {}", format_size(analysis.total_size));
        println!("-----------------------------------");
    }

    let fmt = match ArchiveFormat::from_str(format_str) {
        Some(f) => f,
        None => {
            eprintln!("Error: unsupported format '{}'. Use: zst, zip, 7z, tar, tar.gz, tar.xz, bz2.", format_str);
            return None;
        }
    };

    let output = match resolve_output_path(&source, output, true, Some(fmt)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Error: {}", e);
            return None;
        }
    };

    let ctrl_c_flag = Arc::new(AtomicBool::new(false));
    let cancel = build_token(&ctrl_c_flag);

    let mut progress = CliProgress::new();

    let result = compress(
        CompressRequest {
            source: source.clone(),
            output: output.clone(),
            format: fmt,
            strategy,
            analysis: Some(analysis),
            entry_paths: None,
            cancel: Some(cancel),
            compute_output_sha256: compute_sha,
            exclude_junk: false,
            crypto: None,
        },
        &mut progress,
    );

    match result {
        Ok(r) => {
            if show_stats {
                let json = serde_json::json!({
                    "output": r.output_path.display().to_string(),
                    "format": r.format.label(),
                    "original_size": r.original_size,
                    "compressed_size": r.compressed_size,
                    "ratio_percent": r.ratio_percent,
                    "duration_secs": r.duration_secs,
                    "sha256": r.sha256,
                });
                println!("{}", serde_json::to_string_pretty(&json).unwrap());
            } else {
                println!("Compressed: {}", r.output_path.display());
                println!(
                    "  {} -> {}  ({:.1}%)  {:.2}s",
                    format_size(r.original_size),
                    format_size(r.compressed_size),
                    r.ratio_percent,
                    r.duration_secs,
                );
                if let Some(ref sha) = r.sha256 {
                    println!("  SHA-256: {}", sha);
                }
            }
            Some(true)
        }
        Err(e) => {
            let msg = e.i18n_message();
            if msg.key == "error.cancelled" {
                eprintln!("Cancelled.");
            } else {
                eprintln!("Error: {}", e);
            }
            None
        }
    }
}

// ── Decompress ────────────────────────────────────────────────────

fn cmd_decompress(
    source: PathBuf,
    output: Option<PathBuf>,
    show_report: bool,
    show_stats: bool,
) -> Option<bool> {
    let hw = get_hardware_info();

    let analysis = match analyze_path(&source) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Error: {}", e);
            return None;
        }
    };

    let strategy = determine_decompression_strategy(&analysis, &hw);

    if show_report {
        let report = generate_strategy_report(&analysis, &hw, false, TierPreference::Auto);
        println!("--- Decompression Strategy Report ---");
        println!("  Source:     {}", analysis.path);
        println!("  Threads:    {}", strategy.threads);
        println!("  CPU:        {} cores (usage {:.1}%)", report.cpu_cores, report.cpu_usage);
        println!("  Memory:     {:.1} GB available", report.available_memory_gb);
        println!("  Files:      {} files", analysis.file_count);
        println!("  Size:       {}", format_size(analysis.total_size));
        println!("-------------------------------------");
    }

    let output = match resolve_output_path(&source, output, false, None) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Error: {}", e);
            return None;
        }
    };

    let ctrl_c_flag = Arc::new(AtomicBool::new(false));
    let cancel = build_token(&ctrl_c_flag);

    let mut progress = CliProgress::new();

    let result = decompress(
        DecompressRequest {
            source: source.clone(),
            output: output.clone(),
            strategy,
            cancel: Some(cancel),
            crypto: None,
        },
        &mut progress,
    );

    match result {
        Ok(r) => {
            if show_stats {
                let json = serde_json::json!({
                    "output": r.output_path.display().to_string(),
                    "file_count": r.file_count,
                    "total_size": r.total_size,
                    "duration_secs": r.duration_secs,
                });
                println!("{}", serde_json::to_string_pretty(&json).unwrap());
            } else {
                println!("Decompressed: {} files, {} in {:.2}s", r.file_count, format_size(r.total_size), r.duration_secs);
                println!("  Output: {}", r.output_path.display());
            }
            Some(true)
        }
        Err(e) => {
            let msg = e.i18n_message();
            if msg.key == "error.cancelled" {
                eprintln!("Cancelled.");
            } else {
                eprintln!("Error: {}", e);
            }
            None
        }
    }
}

// ── Verify ────────────────────────────────────────────────────────

fn cmd_verify(path: PathBuf) -> Option<bool> {
    match verify_archive(&path) {
        Ok(r) => {
            println!("{} — {}", if r.valid { "OK" } else { "FAIL" }, r.message);
            if r.entry_count > 0 {
                println!("  Entries: {}", r.entry_count);
            }
            Some(r.valid)
        }
        Err(e) => {
            eprintln!("Verify failed: {}", e);
            None
        }
    }
}

// ── Info ──────────────────────────────────────────────────────────

fn cmd_info(path: PathBuf) -> Option<bool> {
    let hw = get_hardware_info();

    let analysis = match analyze_path(&path) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Error: {}", e);
            return None;
        }
    };

    let strategy = determine_compression_strategy(&analysis, &hw, TierPreference::Auto);
    let report = generate_strategy_report(&analysis, &hw, true, TierPreference::Auto);

    println!("--- File Analysis ---");
    println!("  Path:        {}", analysis.path);
    println!("  Type:        {}", if analysis.is_single_file { "file" } else { "directory" });
    println!("  Size:        {}", format_size(analysis.total_size));
    println!("  Files:       {}", analysis.file_count);
    println!("  Directories: {}", analysis.dir_count);
    println!("");
    println!("--- Compression Report ---");
    println!("  Tier:           {}", report.tier);
    println!("  Compression:    level {} (zstd level {})", strategy.compression_level, strategy.zstd_level);
    println!("  Threads:        {}", strategy.threads);
    println!("  CPU Cores:      {} ({}P + {}E, usage {:.1}%)", report.cpu_cores, report.p_cores, report.e_cores, report.cpu_usage);
    println!("  Memory:         {:.1} GB available", report.available_memory_gb);
    println!("  Total Memory:   {:.1} GB", hw.total_memory as f64 / (1024.0 * 1024.0 * 1024.0));
    println!("  System Loaded:  {}", is_system_heavily_loaded(&hw));
    println!("-----------------------");

    Some(true)
}

// ── List Formats ──────────────────────────────────────────────────

fn cmd_list_formats() -> Option<bool> {
    let formats = [
        ArchiveFormat::Zstd,
        ArchiveFormat::Zip,
        ArchiveFormat::SevenZ,
        ArchiveFormat::Tar,
        ArchiveFormat::TarGz,
        ArchiveFormat::TarXz,
        ArchiveFormat::Bzip2,
    ];
    println!("{:<10}  {:<10}  {}", "Format", "Extension", "Description");
    println!("{:-<10}  {:-<10}  {}", "------", "---------", "-----------");
    for f in formats {
        let suffix = f.output_suffix(false);
        let desc = match f {
            ArchiveFormat::Zstd => "ZSTD (default, fastest)",
            ArchiveFormat::Zip => "ZIP (universal)",
            ArchiveFormat::SevenZ => "7Z (high compression)",
            ArchiveFormat::Tar => "TAR (untarred)",
            ArchiveFormat::TarGz => "TAR.GZ (gzip)",
            ArchiveFormat::TarXz => "TAR.XZ (lzma)",
            ArchiveFormat::Bzip2 => "BZIP2 (single file)",
        };
        println!("{:<10}  .{}       {}", f.label(), suffix, desc);
    }
    Some(true)
}

// ── Batch processing ─────────────────────────────────────────────

fn read_lines(path: &Path) -> std::io::Result<Vec<String>> {
    let content = std::fs::read_to_string(path)?;
    let lines: Vec<String> = content
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    Ok(lines)
}

fn read_lines_stdin() -> std::io::Result<Vec<String>> {
    use std::io::Read;
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf)?;
    let lines: Vec<String> = buf
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    Ok(lines)
}

fn compute_workers(parallel: usize) -> usize {
    if parallel > 0 {
        return parallel;
    }
    let hw = get_hardware_info();
    let p = hw.p_cores;
    if p > 0 {
        ((p + 1) / 2).max(1)
    } else {
        1
    }
}

fn batch_compress_from_file(list_path: &Path, config: &BatchConfig) -> Option<bool> {
    let lines = match read_lines(list_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Error: {e}");
            return None;
        }
    };
    if lines.is_empty() {
        eprintln!("No items in list file.");
        return None;
    }
    batch_compress_impl(&lines, config)
}

fn batch_compress_impl(lines: &[String], config: &BatchConfig) -> Option<bool> {
    let hw = get_hardware_info();
    let fmt = match ArchiveFormat::from_str(&config.format) {
        Some(f) => f,
        None => {
            eprintln!("Error: unsupported format '{}'.", config.format);
            return None;
        }
    };
    let tier_pref = match TierPreference::try_from_str(&config.tier) {
        Ok(t) => t,
        Err(_) => {
            eprintln!("Error: invalid tier '{}'.", config.tier);
            return None;
        }
    };

    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;

    for (i, line) in lines.iter().enumerate() {
        let source = PathBuf::from(line);
        if !source.exists() {
            eprintln!("[{}/{}] SKIP: {} not found", i + 1, lines.len(), source.display());
            skipped += 1;
            continue;
        }

        if config.continue_on_exists {
            let auto_output = match resolve_output_path(&source, config.output.clone(), true, Some(fmt)) {
                Ok(p) => p,
                Err(_) => source.with_extension("zst"),
            };
            if auto_output.exists() {
                eprintln!("[{}/{}] SKIP: {} already exists", i + 1, lines.len(), auto_output.display());
                skipped += 1;
                continue;
            }
        }

        eprintln!("[{}/{}] Processing: {}", i + 1, lines.len(), source.display());

        let analysis = match analyze_path(&source) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("[{}/{}] Error analyzing {}: {}", i + 1, lines.len(), source.display(), e);
                failed += 1;
                continue;
            }
        };

        let strategy = determine_compression_strategy(&analysis, &hw, tier_pref);

        let output = match resolve_output_path(&source, config.output.clone(), true, Some(fmt)) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[{}/{}] Error resolving output for {}: {}", i + 1, lines.len(), source.display(), e);
                failed += 1;
                continue;
            }
        };

        let ctrl_c_flag = Arc::new(AtomicBool::new(false));
        let cancel = build_token(&ctrl_c_flag);
        let mut progress = CliProgress::new();

        let result = compress(
            CompressRequest {
                source: source.clone(),
                output: output.clone(),
                format: fmt,
                strategy,
                analysis: Some(analysis),
                entry_paths: None,
                cancel: Some(cancel),
                compute_output_sha256: config.compute_sha,
                exclude_junk: false,
                crypto: None,
            },
            &mut progress,
        );

        match result {
            Ok(r) => {
                succeeded += 1;
                if config.show_stats {
                    let json = serde_json::json!({
                        "input": source.display().to_string(),
                        "output": r.output_path.display().to_string(),
                        "format": r.format.label(),
                        "original_size": r.original_size,
                        "compressed_size": r.compressed_size,
                        "ratio_percent": r.ratio_percent,
                        "duration_secs": r.duration_secs,
                        "sha256": r.sha256,
                    });
                    println!("{}", serde_json::to_string(&json).unwrap());
                } else {
                    println!("  {} -> {} ({:.1}%) {:.2}s",
                        format_size(r.original_size),
                        format_size(r.compressed_size),
                        r.ratio_percent,
                        r.duration_secs,
                    );
                }
            }
            Err(e) => {
                failed += 1;
                eprintln!("[{}/{}] FAILED: {}", i + 1, lines.len(), e);
            }
        }
    }

    eprintln!("\nBatch complete: {succeeded} succeeded, {failed} failed, {skipped} skipped (out of {total})",
        total = lines.len());

    if failed > 0 { None } else { Some(true) }
}

fn batch_decompress_from_file(list_path: &Path, config: &BatchConfig) -> Option<bool> {
    let lines = match read_lines(list_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Error: {e}");
            return None;
        }
    };
    if lines.is_empty() {
        eprintln!("No items in list file.");
        return None;
    }
    batch_decompress_impl(&lines, config)
}

fn batch_decompress_impl(lines: &[String], config: &BatchConfig) -> Option<bool> {
    let hw = get_hardware_info();

    let mut succeeded = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;

    for (i, line) in lines.iter().enumerate() {
        let source = PathBuf::from(line);
        if !source.exists() {
            eprintln!("[{}/{}] SKIP: {} not found", i + 1, lines.len(), source.display());
            skipped += 1;
            continue;
        }

        if config.continue_on_exists {
            let auto_output = match resolve_output_path(&source, config.output.clone(), false, None) {
                Ok(p) => p,
                Err(_) => {
                    let name = source
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("output");
                    source.with_file_name(strip_archive_suffix(name))
                }
            };
            if auto_output.exists() {
                eprintln!("[{}/{}] SKIP: {} already exists", i + 1, lines.len(), auto_output.display());
                skipped += 1;
                continue;
            }
        }

        eprintln!("[{}/{}] Processing: {}", i + 1, lines.len(), source.display());

        let analysis = match analyze_path(&source) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("[{}/{}] Error analyzing {}: {}", i + 1, lines.len(), source.display(), e);
                failed += 1;
                continue;
            }
        };

        let strategy = determine_decompression_strategy(&analysis, &hw);

        let output = match resolve_output_path(&source, config.output.clone(), false, None) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[{}/{}] Error resolving output for {}: {}", i + 1, lines.len(), source.display(), e);
                failed += 1;
                continue;
            }
        };

        let ctrl_c_flag = Arc::new(AtomicBool::new(false));
        let cancel = build_token(&ctrl_c_flag);
        let mut progress = CliProgress::new();

        let result = decompress(
            DecompressRequest {
                source: source.clone(),
                output: output.clone(),
                strategy,
                cancel: Some(cancel),
                crypto: None,
            },
            &mut progress,
        );

        match result {
            Ok(r) => {
                succeeded += 1;
                if config.show_stats {
                    let json = serde_json::json!({
                        "input": source.display().to_string(),
                        "output": r.output_path.display().to_string(),
                        "file_count": r.file_count,
                        "total_size": r.total_size,
                        "duration_secs": r.duration_secs,
                    });
                    println!("{}", serde_json::to_string(&json).unwrap());
                } else {
                    println!("  {} files, {} in {:.2}s", r.file_count, format_size(r.total_size), r.duration_secs);
                }
            }
            Err(e) => {
                failed += 1;
                eprintln!("[{}/{}] FAILED: {}", i + 1, lines.len(), e);
            }
        }
    }

    eprintln!("\nBatch complete: {succeeded} succeeded, {failed} failed, {skipped} skipped (out of {total})",
        total = lines.len());

    if failed > 0 { None } else { Some(true) }
}

fn cmd_batch(action: BatchAction, show_report: bool, compute_sha: bool, show_stats: bool) -> Option<bool> {
    match action {
        BatchAction::Compress { list, format, tier, output, resume, parallel: _ } => {
            let lines = match list {
                Some(p) => read_lines(&p).unwrap_or_else(|e| { eprintln!("Error: {e}"); std::process::exit(1); }),
                None => read_lines_stdin().unwrap_or_else(|e| { eprintln!("Error: {e}"); std::process::exit(1); }),
            };
            if lines.is_empty() {
                eprintln!("No items to process.");
                return None;
            }
            batch_compress_impl(&lines, &BatchConfig {
                format, tier,
                show_report,
                compute_sha,
                show_stats,
                continue_on_exists: resume,
                output,
            })
        }
        BatchAction::Decompress { list, output, resume, parallel: _ } => {
            let lines = match list {
                Some(p) => read_lines(&p).unwrap_or_else(|e| { eprintln!("Error: {e}"); std::process::exit(1); }),
                None => read_lines_stdin().unwrap_or_else(|e| { eprintln!("Error: {e}"); std::process::exit(1); }),
            };
            if lines.is_empty() {
                eprintln!("No items to process.");
                return None;
            }
            batch_decompress_impl(&lines, &BatchConfig {
                format: String::new(),
                tier: String::new(),
                show_report,
                compute_sha,
                show_stats,
                continue_on_exists: resume,
                output,
            })
        }
    }
}
