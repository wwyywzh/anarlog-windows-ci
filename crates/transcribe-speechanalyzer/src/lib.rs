use std::path::Path;
use std::str::FromStr;

use owhisper_interface::{batch, stream};

pub const LOCAL_BASE_URL: &str = "apple-speech://local";
pub const MODEL_ID: &str = "apple-speech";

const MIN_SYNTHETIC_DURATION_SECONDS: f64 = 0.05;

pub fn is_local_base_url(base_url: &str) -> bool {
    base_url.trim_end_matches('/') == LOCAL_BASE_URL
}

pub fn local_model_from_request(base_url: &str, model: &str) -> Option<AppleSpeechModel> {
    let model = model.parse().ok()?;
    is_local_base_url(base_url).then_some(model)
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, Eq, Hash, PartialEq)]
pub enum AppleSpeechModel {
    #[serde(rename = "apple-speech")]
    Default,
}

impl AppleSpeechModel {
    const ALL: &'static [Self] = &[Self::Default];

    pub const fn all() -> &'static [Self] {
        Self::ALL
    }

    pub const fn selectable() -> &'static [Self] {
        Self::ALL
    }

    pub const fn as_str(self) -> &'static str {
        MODEL_ID
    }

    pub const fn display_name(self) -> &'static str {
        "Apple Speech"
    }

    pub const fn description(self) -> &'static str {
        "Realtime transcription built into macOS 26."
    }

    pub const fn size_bytes(self) -> u64 {
        0
    }

    pub const fn supports_live(self) -> bool {
        true
    }

    pub fn is_available_on_current_platform(self) -> bool {
        false
    }

    pub fn supports_live_on_current_platform(self) -> bool {
        self.is_available_on_current_platform()
    }

    pub const fn batch_model(self) -> Self {
        self
    }

    pub fn supports_language(self, language: &anlg_language::Language) -> bool {
        let requested = language.bcp47_code();
        let Ok(preferred) = preferred_locales() else {
            return false;
        };

        preferred
            .iter()
            .any(|locale| locale_matches(locale, &requested))
    }

    pub fn can_transcribe_language(self, language: &anlg_language::Language) -> bool {
        let requested = language.bcp47_code();
        let Ok(supported) = supported_locales() else {
            return false;
        };

        supported
            .iter()
            .any(|locale| locale_matches(locale, &requested))
    }

    pub fn supports_languages(self, languages: &[anlg_language::Language]) -> bool {
        languages
            .iter()
            .all(|language| self.supports_language(language))
    }
}

fn locale_matches(supported: &str, requested: &str) -> bool {
    if supported.eq_ignore_ascii_case(requested) {
        return true;
    }

    let supported_primary = supported.split('-').next().unwrap_or_default();
    let requested_primary = requested.split('-').next().unwrap_or_default();

    !requested.contains('-') && supported_primary.eq_ignore_ascii_case(requested_primary)
}

impl std::fmt::Display for AppleSpeechModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AppleSpeechModel {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        if value == MODEL_ID {
            Ok(Self::Default)
        } else {
            Err(Error::UnsupportedModel(value.to_string()))
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Availability {
    pub status: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadState {
    pub status: String,
    pub current_file: Option<String>,
    pub progress_percent: Option<u8>,
    pub local_path: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileTranscript {
    pub text: String,
    pub duration_seconds: f64,
    #[serde(default)]
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscriptSource {
    Microphone,
    System,
}

impl TranscriptSource {
    pub const fn channel_index(self) -> i32 {
        match self {
            Self::Microphone => 0,
            Self::System => 1,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePartial {
    pub source: String,
    pub text: String,
    pub is_final: bool,
    pub start: f64,
    pub end: f64,
    #[serde(default)]
    pub words: Vec<Word>,
}

impl LivePartial {
    pub fn source(&self) -> TranscriptSource {
        match self.source.as_str() {
            "system" => TranscriptSource::System,
            _ => TranscriptSource::Microphone,
        }
    }

    pub fn into_stream_response(self) -> stream::StreamResponse {
        let source = self.source();
        let channel_index = vec![source.channel_index(), 2];
        let start = self.start.max(0.0);
        let duration = (self.end - self.start).max(MIN_SYNTHETIC_DURATION_SECONDS);
        let text = normalize_transcript_text(&self.text);
        let is_final = self.is_final;

        let words = if self.words.is_empty() {
            stream_words_from_text(&text, start, duration)
        } else {
            self.words
                .into_iter()
                .map(|word| stream::Word {
                    word: word.text.clone(),
                    start: word.start,
                    end: word.end.max(word.start + MIN_SYNTHETIC_DURATION_SECONDS),
                    confidence: word.confidence.unwrap_or(1.0),
                    speaker: None,
                    punctuated_word: Some(word.text),
                    language: None,
                })
                .collect()
        };

        stream::StreamResponse::TranscriptResponse {
            start,
            duration,
            is_final,
            speech_final: is_final,
            from_finalize: false,
            channel: stream::Channel {
                alternatives: vec![stream::Alternatives {
                    transcript: text,
                    words,
                    confidence: 1.0,
                    languages: vec![],
                }],
            },
            metadata: metadata(),
            channel_index,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported Apple Speech model: {0}")]
    UnsupportedModel(String),
    #[error("Apple Speech is unsupported on this platform")]
    UnsupportedPlatform,
    #[error(
        "Apple Speech can only transcribe languages available in the system; none of yours are supported."
    )]
    NoSupportedSystemLanguage,
    #[error("Apple Speech bridge failed: {0}")]
    Bridge(String),
    #[error("failed to parse Apple Speech bridge response: {0}")]
    ResponseParse(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn availability() -> Result<Availability> {
    Err(Error::UnsupportedPlatform)
}

pub fn supported_locales() -> Result<Vec<String>> {
    Err(Error::UnsupportedPlatform)
}

pub fn preferred_locales() -> Result<Vec<String>> {
    Err(Error::UnsupportedPlatform)
}

pub fn resolve_session_locale(languages: &[anlg_language::Language]) -> Option<String> {
    session_locale(&preferred_locales().ok()?, languages)
}

pub fn session_locale(
    preferred: &[String],
    languages: &[anlg_language::Language],
) -> Option<String> {
    if languages.is_empty() {
        return preferred.first().cloned();
    }

    languages.iter().find_map(|language| {
        let requested = language.bcp47_code();
        preferred
            .iter()
            .find(|locale| locale_matches(locale, &requested))
            .cloned()
    })
}

pub fn settings_locale() -> Result<String> {
    Err(Error::UnsupportedPlatform)
}

pub fn installed_locales() -> Result<Vec<String>> {
    Err(Error::UnsupportedPlatform)
}

pub fn model_download_state(_locale: &str) -> Result<ModelDownloadState> {
    Err(Error::UnsupportedPlatform)
}

pub fn start_model_download(_locale: &str) -> Result<()> {
    Err(Error::UnsupportedPlatform)
}

pub fn release_locale(_locale: &str) -> Result<()> {
    Err(Error::UnsupportedPlatform)
}

pub fn is_model_downloaded(locale: &str) -> Result<bool> {
    Ok(model_download_state(locale)?.status == "ready")
}

pub fn is_model_downloading(locale: &str) -> Result<bool> {
    Ok(model_download_state(locale)?.status == "downloading")
}

pub fn transcribe_samples(_samples: &[f32], _locale: &str) -> Result<FileTranscript> {
    Err(Error::UnsupportedPlatform)
}

pub fn transcribe_file(_path: impl AsRef<Path>, _locale: &str) -> Result<FileTranscript> {
    Err(Error::UnsupportedPlatform)
}

pub struct LiveTranscriptionSession {
    _private: (),
}

impl LiveTranscriptionSession {
    pub fn start(_locale: &str) -> Result<Self> {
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

    pub fn stop(self) -> Result<()> {
        Ok(())
    }
}

pub fn batch_response_from_transcripts(channels: Vec<FileTranscript>) -> batch::Response {
    let channels = if channels.is_empty() {
        vec![FileTranscript {
            text: String::new(),
            duration_seconds: MIN_SYNTHETIC_DURATION_SECONDS,
            words: Vec::new(),
        }]
    } else {
        channels
    };

    let duration_seconds = channels
        .iter()
        .map(|channel| channel.duration_seconds)
        .fold(MIN_SYNTHETIC_DURATION_SECONDS, f64::max);
    let metadata = metadata_json(duration_seconds, channels.len() as u32);

    batch::Response {
        metadata,
        results: batch::Results {
            channels: channels
                .into_iter()
                .enumerate()
                .map(|(channel_index, channel)| {
                    let transcript = normalize_transcript_text(&channel.text);
                    let words = channel
                        .words
                        .into_iter()
                        .map(|word| batch::Word {
                            word: word.text.clone(),
                            start: word.start,
                            end: word.end.max(word.start + MIN_SYNTHETIC_DURATION_SECONDS),
                            confidence: word.confidence.unwrap_or(1.0),
                            channel: channel_index as i32,
                            speaker: None,
                            punctuated_word: Some(word.text),
                        })
                        .collect();

                    batch::Channel {
                        alternatives: vec![batch::Alternatives {
                            words,
                            transcript,
                            confidence: 1.0,
                        }],
                    }
                })
                .collect(),
        },
    }
}

fn metadata() -> stream::Metadata {
    stream::Metadata {
        model_info: stream::ModelInfo {
            name: MODEL_ID.to_string(),
            version: "1".to_string(),
            arch: "apple-speech".to_string(),
        },
        extra: Some(stream::Extra::default().into()),
        ..Default::default()
    }
}

fn metadata_json(duration_seconds: f64, channels: u32) -> serde_json::Value {
    let mut value = serde_json::to_value(metadata()).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(object) = value.as_object_mut() {
        object.insert("duration".to_string(), serde_json::json!(duration_seconds));
        object.insert("channels".to_string(), serde_json::json!(channels));
        object.insert("timing_source".to_string(), serde_json::json!("native"));
    }
    value
}

fn stream_words_from_text(text: &str, start: f64, duration: f64) -> Vec<stream::Word> {
    let word_strs = split_words(text);
    let count = word_strs.len();

    if count == 0 {
        return Vec::new();
    }

    word_strs
        .into_iter()
        .enumerate()
        .map(|(index, word)| {
            let word_start = start + (index as f64 / count as f64) * duration;
            let word_end = if index + 1 == count {
                (start + duration - MIN_SYNTHETIC_DURATION_SECONDS)
                    .max(word_start + MIN_SYNTHETIC_DURATION_SECONDS)
            } else {
                start + ((index + 1) as f64 / count as f64) * duration
            };

            stream::Word {
                word: word.to_string(),
                start: word_start,
                end: word_end,
                confidence: 1.0,
                speaker: None,
                punctuated_word: Some(word.to_string()),
                language: None,
            }
        })
        .collect()
}

fn split_words(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .filter(|word| !word.is_empty())
        .collect()
}

fn normalize_transcript_text(text: &str) -> String {
    split_words(text).join(" ")
}

#[cfg(test)]
mod tests;
