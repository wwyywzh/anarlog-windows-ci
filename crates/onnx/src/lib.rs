mod error;
pub use error::*;

use ort::{
    Result,
    session::{
        Session,
        builder::{GraphOptimizationLevel, SessionBuilder},
    },
};

pub use ndarray;
pub use ort;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Accelerator {
    DirectMl,
    Cpu,
}

const fn select_accelerator(directml: bool) -> Accelerator {
    if directml {
        Accelerator::DirectMl
    } else {
        Accelerator::Cpu
    }
}

const fn active_accelerator() -> Accelerator {
    select_accelerator(cfg!(feature = "directml"))
}

pub fn load_model_from_bytes(bytes: &[u8]) -> Result<Session, Error> {
    Ok(session_builder()?.commit_from_memory(bytes)?)
}

pub fn load_model_from_bytes_accelerated(bytes: &[u8]) -> Result<Session, Error> {
    if active_accelerator() == Accelerator::Cpu {
        return load_model_from_bytes(bytes);
    }
    load_model_from_bytes_with_fallback(
        bytes,
        commit_accelerated,
        clear_accelerator_cache,
        load_model_from_bytes,
    )
}

fn load_model_from_bytes_with_fallback<T>(
    bytes: &[u8],
    commit_accelerated: impl Fn(&[u8]) -> Result<T, Error>,
    clear_cache: impl Fn() -> bool,
    fallback_cpu: impl FnOnce(&[u8]) -> Result<T, Error>,
) -> Result<T, Error> {
    let result = match commit_accelerated(bytes) {
        Ok(session) => Ok(session),
        Err(err) if clear_cache() => {
            tracing::warn!(error = %err, "accelerated session cache rebuilt");
            commit_accelerated(bytes)
        }
        Err(err) => Err(err),
    };
    match result {
        Ok(session) => Ok(session),
        Err(err) => {
            tracing::warn!(
                error = %err,
                "accelerated session unavailable, falling back to CPU"
            );
            fallback_cpu(bytes)
        }
    }
}

fn session_builder() -> Result<SessionBuilder, Error> {
    Ok(Session::builder()?
        .with_intra_threads(1)?
        .with_inter_threads(1)?
        .with_optimization_level(GraphOptimizationLevel::Level3)?)
}

fn clear_accelerator_cache() -> bool {
    false
}

#[cfg(feature = "directml")]
fn commit_accelerated(bytes: &[u8]) -> Result<Session, Error> {
    use ort::execution_providers::DirectMLExecutionProvider;

    let provider = DirectMLExecutionProvider::default()
        .build()
        .error_on_failure();
    let builder = session_builder()?
        .with_memory_pattern(false)?
        .with_parallel_execution(false)?
        .with_execution_providers([provider])?;
    Ok(builder.commit_from_memory(bytes)?)
}

#[cfg(not(feature = "directml"))]
fn commit_accelerated(bytes: &[u8]) -> Result<Session, Error> {
    load_model_from_bytes(bytes)
}

pub fn load_model_from_path(path: impl AsRef<std::path::Path>) -> Result<Session, Error> {
    let bytes = std::fs::read(path)?;
    load_model_from_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use ort::value::TensorRef;

    use super::*;

    const IDENTITY_ONNX: &[u8] = &[
        0x08, 0x07, 0x3a, 0x38, 0x0a, 0x10, 0x0a, 0x01, b'x', 0x12, 0x01, b'y', 0x22, 0x08, b'I',
        b'd', b'e', b'n', b't', b'i', b't', b'y', 0x12, 0x02, b'i', b'd', 0x5a, 0x0f, 0x0a, 0x01,
        b'x', 0x12, 0x0a, 0x0a, 0x08, 0x08, 0x01, 0x12, 0x04, 0x0a, 0x02, 0x08, 0x01, 0x62, 0x0f,
        0x0a, 0x01, b'y', 0x12, 0x0a, 0x0a, 0x08, 0x08, 0x01, 0x12, 0x04, 0x0a, 0x02, 0x08, 0x01,
        0x42, 0x02, 0x10, 0x0d,
    ];

    fn run_identity(session: &mut Session, value: f32) -> f32 {
        let input = ndarray::array![value];
        let outputs = session
            .run(ort::inputs!["x" => TensorRef::from_array_view(input.view()).unwrap()])
            .unwrap();
        let output = outputs["y"].try_extract_array::<f32>().unwrap();
        output[[0]]
    }

    #[test]
    fn load_model_from_bytes_accelerated_runs_valid_model_and_rejects_invalid_bytes() {
        let mut session = load_model_from_bytes_accelerated(IDENTITY_ONNX).unwrap();
        assert_eq!(run_identity(&mut session, 7.25), 7.25);

        assert!(matches!(
            load_model_from_bytes_accelerated(b"not-an-onnx-model"),
            Err(Error::Ort(_))
        ));
    }

    #[test]
    fn accelerated_load_falls_back_to_cpu_when_accelerator_fails() {
        let mut session = load_model_from_bytes_with_fallback(
            IDENTITY_ONNX,
            |_| Err(Error::Ort(ort::Error::new("DirectML unavailable"))),
            || false,
            load_model_from_bytes,
        )
        .unwrap();

        assert_eq!(run_identity(&mut session, 3.5), 3.5);
    }

    #[test]
    fn accelerated_load_retries_after_cache_clear_before_cpu_fallback() {
        let attempts = Cell::new(0);
        let mut recovered = load_model_from_bytes_with_fallback(
            IDENTITY_ONNX,
            |bytes| {
                let attempt = attempts.get();
                attempts.set(attempt + 1);
                if attempt == 0 {
                    Err(Error::Ort(ort::Error::new("corrupt accelerator cache")))
                } else {
                    load_model_from_bytes(bytes)
                }
            },
            || true,
            |_| panic!("CPU fallback should not run when cache rebuild succeeds"),
        )
        .unwrap();
        assert_eq!(attempts.get(), 2);
        assert_eq!(run_identity(&mut recovered, -2.0), -2.0);

        let fallback_attempts = Cell::new(0);
        let mut fell_back = load_model_from_bytes_with_fallback(
            IDENTITY_ONNX,
            |_| {
                fallback_attempts.set(fallback_attempts.get() + 1);
                Err(Error::Ort(ort::Error::new("accelerator unavailable")))
            },
            || true,
            load_model_from_bytes,
        )
        .unwrap();
        assert_eq!(fallback_attempts.get(), 2);
        assert_eq!(run_identity(&mut fell_back, 9.0), 9.0);
    }

    #[test]
    fn directml_activates_only_when_enabled() {
        assert_eq!(select_accelerator(true), Accelerator::DirectMl);
        assert_eq!(select_accelerator(false), Accelerator::Cpu);

        let expected_active = if cfg!(feature = "directml") {
            Accelerator::DirectMl
        } else {
            Accelerator::Cpu
        };
        assert_eq!(active_accelerator(), expected_active);
    }
}
