use std::path::{Path, PathBuf};

mod error;
mod model;
mod responses;
mod types;

pub use error::{Error, Result};
pub use model::{
    LOCAL_BASE_URL, SoniqoModel, is_local_base_url, is_loopback_http_base_url,
    local_model_from_request,
};
pub use responses::{
    batch_response_from_channels, batch_response_from_text, stream_response_from_text,
};
pub use types::{
    DiarizationSegment, FileTranscript, FileTranscriptChunk, LivePartial, ModelDownloadState,
    TranscriptSource,
};

pub fn model_cache_dir(_model: SoniqoModel) -> Result<PathBuf> {
    Err(Error::UnsupportedPlatform)
}

pub fn model_download_state(_model: SoniqoModel) -> Result<ModelDownloadState> {
    Err(Error::UnsupportedPlatform)
}

pub fn start_model_download(_model: SoniqoModel) -> Result<()> {
    Err(Error::UnsupportedPlatform)
}

pub fn reset_model(_model: SoniqoModel) -> Result<()> {
    Err(Error::UnsupportedPlatform)
}

pub fn is_model_downloaded(model: SoniqoModel) -> Result<bool> {
    Ok(model_download_state(model)?.status == "ready")
}

pub fn is_model_downloading(model: SoniqoModel) -> Result<bool> {
    Ok(model_download_state(model)?.status == "downloading")
}

pub fn delete_model(model: SoniqoModel) -> Result<()> {
    reset_model(model)
}

pub fn transcribe_file(
    _model: SoniqoModel,
    _path: impl AsRef<Path>,
    _language: Option<&str>,
) -> Result<FileTranscript> {
    Err(Error::UnsupportedPlatform)
}

pub fn diarize_samples(
    _model: SoniqoModel,
    _samples: &[f32],
    _exact_speakers: usize,
) -> Result<Vec<DiarizationSegment>> {
    Err(Error::UnsupportedPlatform)
}

pub struct LiveTranscriptionSession {
    model: SoniqoModel,
}

impl LiveTranscriptionSession {
    pub fn start(_model: SoniqoModel) -> Result<Self> {
        Err(Error::UnsupportedPlatform)
    }

    pub fn append(
        &mut self,
        _source: TranscriptSource,
        _samples: &[f32],
    ) -> Result<Vec<LivePartial>> {
        Err(Error::UnsupportedPlatform)
    }

    pub fn finalize(&mut self, _source: TranscriptSource) -> Result<Vec<LivePartial>> {
        Err(Error::UnsupportedPlatform)
    }

    pub fn model(&self) -> SoniqoModel {
        self.model
    }

    pub fn stop(self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
