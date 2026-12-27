use desktop_runtime::{Result, ServiceError};

const MAX_TEXT_BYTES: usize = 100_000;

pub trait Insertion: Send + Sync {
    fn capture(&self) -> Result<String>;
    fn insert(&self, target: &str, text: &str) -> Result<()>;
}

pub fn validate(text: &str) -> Result<()> {
    if text.contains('\0') {
        return Err(ServiceError::Failed(
            "Dictation text contains an unsupported NUL character".into(),
        ));
    }
    if text.is_empty() || text.len() > MAX_TEXT_BYTES {
        return Err(ServiceError::Failed(
            "Dictation text is empty or too long".into(),
        ));
    }
    Ok(())
}

pub struct NativeInsertion;

#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_oversized_and_nul_text() {
        assert!(validate("Hello there.").is_ok());
        assert!(validate("").is_err());
        assert!(validate("a\0b").is_err());
        assert!(validate(&"a".repeat(MAX_TEXT_BYTES + 1)).is_err());
        assert!(validate(&"a".repeat(MAX_TEXT_BYTES)).is_ok());
    }
}
