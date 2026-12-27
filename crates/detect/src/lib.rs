mod error;
#[cfg(feature = "language")]
mod language;
#[cfg(feature = "list")]
mod list;
pub mod meeting_automation;
mod meeting_ax;
pub mod meeting_chat;
pub mod meeting_notice;
#[cfg(feature = "mic")]
mod mic;
#[cfg(feature = "screen")]
mod screen;

mod utils;

pub mod meeting_camera;

pub use error::Error;
pub use meeting_notice::NoticeDispatcher;

pub use utils::BackgroundTask;

#[cfg(feature = "language")]
pub use language::*;
#[cfg(feature = "list")]
pub use list::*;
pub use meeting_ax::*;
#[cfg(feature = "mic")]
pub use mic::*;
#[cfg(feature = "screen")]
pub use screen::*;

#[cfg(feature = "mic")]
#[derive(Debug, Clone)]
pub enum DetectEvent {
    MicStarted(Vec<InstalledApp>),
    MicStopped(Vec<InstalledApp>),
}

#[cfg(feature = "mic")]
pub type DetectCallback = std::sync::Arc<dyn Fn(DetectEvent) + Send + Sync + 'static>;

#[cfg(feature = "mic")]
pub fn new_callback<F>(f: F) -> DetectCallback
where
    F: Fn(DetectEvent) + Send + Sync + 'static,
{
    std::sync::Arc::new(f)
}

#[cfg(feature = "mic")]
pub(crate) trait Observer: Send + Sync {
    fn start(&mut self, f: DetectCallback);
    fn stop(&mut self);
}

#[cfg(feature = "mic")]
#[derive(Default)]
pub struct Detector {
    mic_detector: MicDetector,
}

#[cfg(feature = "mic")]
impl Detector {
    pub fn start(&mut self, f: DetectCallback) {
        self.mic_detector.start(f);
    }

    pub fn stop(&mut self) {
        self.mic_detector.stop();
    }
}
