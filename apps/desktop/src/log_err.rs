#[macro_export]
macro_rules! log_err {
    ($result:expr $(,)?) => {
        match $result {
            Ok(value) => Some(value),
            Err(error) => {
                ::tracing::error!(%error);
                None
            }
        }
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn log_err_returns_some_on_ok_and_none_on_err() {
        assert_eq!(crate::log_err!(Err::<u8, _>("the stop failed")), None);
        assert_eq!(crate::log_err!(Ok::<u8, &str>(7)), Some(7));
    }
}
