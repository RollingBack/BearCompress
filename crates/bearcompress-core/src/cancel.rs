use crate::error::{err, Result};
use crate::i18n_message::i18n;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// 协作式取消/暂停令牌，在压缩/解压循环内检查。
/// 暂停在下一文件边界生效；单文件流式 ZSTD 仅支持取消。
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.paused.store(false, Ordering::Relaxed);
    }

    pub fn pause(&self) {
        self.paused.store(true, Ordering::Relaxed);
    }

    pub fn resume(&self) {
        self.paused.store(false, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// 在文件边界调用：若已暂停则阻塞，直到恢复或取消。
    pub fn check(&self) -> Result<()> {
        loop {
            if self.is_cancelled() {
                return Err(err(i18n("error.cancelled")));
            }
            if !self.is_paused() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// 流式阶段仅检查取消（不支持暂停）。
    pub fn check_cancel_only(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(err(i18n("error.cancelled")))
        } else {
            Ok(())
        }
    }

    pub fn reset(&self) {
        self.cancelled.store(false, Ordering::Relaxed);
        self.paused.store(false, Ordering::Relaxed);
    }
}
