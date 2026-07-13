use crate::i18n_message::I18nMessage;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct Progress {
    pub current: usize,
    pub total: usize,
    pub message: I18nMessage,
    pub percentage: f32,
    pub is_indeterminate: bool,
    /// 操作开始时间（首次 report 时设置，之后不再更新）
    pub started_at: Option<Instant>,
}

impl Progress {
    pub fn new(
        current: usize,
        total: usize,
        message: I18nMessage,
        is_indeterminate: bool,
    ) -> Self {
        let percentage = if total > 0 {
            (current as f32 / total as f32) * 100.0
        } else {
            0.0
        };
        Self {
            current,
            total,
            message,
            percentage,
            is_indeterminate,
            started_at: None,
        }
    }

    /// 计算基于当前进度的预估剩余时间（秒），若无足够数据则返回 None。
    pub fn eta_seconds(&self) -> Option<f64> {
        let started = self.started_at?;
        let elapsed = started.elapsed().as_secs_f64();
        if elapsed <= 0.0 || self.percentage <= 0.0 || self.percentage >= 100.0 {
            return None;
        }
        let pct_f64 = self.percentage as f64;
        let rate = pct_f64 / elapsed;
        let remaining_pct = 100.0 - pct_f64;
        Some(remaining_pct / rate)
    }
}

pub trait ProgressReporter {
    fn report(&mut self, progress: Progress);
}

/// 静默进度（CLI / 批处理场景）
pub struct NoopProgress;

impl ProgressReporter for NoopProgress {
    fn report(&mut self, _progress: Progress) {}
}

/// 回调式进度
pub struct FnProgress<F>
where
    F: FnMut(Progress),
{
    callback: F,
}

impl<F> FnProgress<F>
where
    F: FnMut(Progress),
{
    pub fn new(callback: F) -> Self {
        Self { callback }
    }
}

impl<F> ProgressReporter for FnProgress<F>
where
    F: FnMut(Progress),
{
    fn report(&mut self, progress: Progress) {
        (self.callback)(progress);
    }
}
