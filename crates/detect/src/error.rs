#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to get audio processes: {0}")]
    AudioProcessQuery(String),
}
