use desktop_runtime::Result;
use futures::{
    StreamExt,
    future::BoxFuture,
    stream::{self, BoxStream},
};

use super::ai::{ProviderAdapter, ProviderEvent, Request};

pub struct FoundationModel;

const CONTEXT_WINDOW: usize = 4096;

impl ProviderAdapter for FoundationModel {
    fn stream(
        &self,
        request: Request,
    ) -> BoxFuture<'static, Result<BoxStream<'static, Result<ProviderEvent>>>> {
        Box::pin(async move {
            let text = generate(request).await?;
            Ok(stream::iter([Ok(ProviderEvent::Text(text))]).boxed())
        })
    }

    fn context_window(&self) -> Option<usize> {
        Some(CONTEXT_WINDOW)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    Available,
    Unavailable(String),
}

pub fn parse_availability(raw: &str) -> Availability {
    let Ok(status) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Availability::Unavailable("Apple Intelligence is currently unavailable.".into());
    };
    if status["status"] == "available" {
        return Availability::Available;
    }
    let reason = match status["reason"].as_str() {
        Some("unsupported_os") => "Requires macOS 26 or later.",
        Some("device_not_eligible") => "This Mac does not support Apple Intelligence.",
        Some("apple_intelligence_not_enabled") => "Enable Apple Intelligence in System Settings.",
        Some("model_not_ready") => "Apple Intelligence model is still downloading.",
        _ => "Apple Intelligence is currently unavailable.",
    };
    Availability::Unavailable(reason.into())
}

pub async fn availability() -> Availability {
    Availability::Unavailable("Requires macOS 26 with Apple Intelligence.".into())
}

async fn generate(_: Request) -> Result<String> {
    Err(desktop_runtime::ServiceError::Unsupported(
        "Apple Foundation Models requires macOS and Apple Intelligence.".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::{Availability, parse_availability};

    #[test]
    fn parse_availability_maps_native_status_reasons() {
        assert_eq!(
            parse_availability(r#"{"status":"available","reason":null}"#),
            Availability::Available
        );
        assert_eq!(
            parse_availability(r#"{"status":"unsupported","reason":"unsupported_os"}"#),
            Availability::Unavailable("Requires macOS 26 or later.".into())
        );
        assert_eq!(
            parse_availability(r#"{"status":"unavailable","reason":"device_not_eligible"}"#),
            Availability::Unavailable("This Mac does not support Apple Intelligence.".into())
        );
        assert_eq!(
            parse_availability(
                r#"{"status":"unavailable","reason":"apple_intelligence_not_enabled"}"#
            ),
            Availability::Unavailable("Enable Apple Intelligence in System Settings.".into())
        );
        assert_eq!(
            parse_availability(r#"{"status":"unavailable","reason":"model_not_ready"}"#),
            Availability::Unavailable("Apple Intelligence model is still downloading.".into())
        );
        assert_eq!(
            parse_availability("not-json"),
            Availability::Unavailable("Apple Intelligence is currently unavailable.".into())
        );
    }
}
