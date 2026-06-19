#[derive(Debug, Clone)]
pub struct Progress {
    pub current: usize,
    pub total: usize,
    pub message: String,
    pub percentage: f32,
    pub is_indeterminate: bool,
}

impl Progress {
    pub fn new(
        current: usize,
        total: usize,
        message: impl Into<String>,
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
            message: message.into(),
            percentage,
            is_indeterminate,
        }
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
