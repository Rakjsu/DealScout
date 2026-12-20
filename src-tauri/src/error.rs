use serde::Serialize;

#[derive(Debug, Clone, thiserror::Error)]
pub enum AppError {
    #[error("network error: {0}")]
    Http(String),
    #[error("database error: {0}")]
    Db(String),
    #[error("missing Steam API key or SteamID")]
    MissingKey,
    #[error("Steam client is not running")]
    SteamNotRunning,
    #[error("unexpected response: {0}")]
    Parse(String),
    #[error("{0}")]
    Other(String),
    #[error("a scan is already running")]
    ScanInProgress,
    #[error("SteamID64 must be 17 digits")]
    InvalidSteamId,
    #[error("invalid input")]
    InvalidInput,
    #[error("a price check is already running")]
    CheckInProgress,
    #[error("scan cancelled")]
    Cancelled,
}
pub type AppResult<T> = Result<T, AppError>;

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let kind = match self {
            AppError::Http(_) => "http",
            AppError::Db(_) => "db",
            AppError::MissingKey => "missingKey",
            AppError::SteamNotRunning => "steamNotRunning",
            AppError::Parse(_) => "parse",
            AppError::Other(_) => "other",
            AppError::ScanInProgress => "scanInProgress",
            AppError::InvalidSteamId => "invalidSteamId",
            AppError::InvalidInput => "invalidInput",
            AppError::CheckInProgress => "checkInProgress",
            AppError::Cancelled => "cancelled",
        };
        let mut st = s.serialize_struct("AppError", 2)?;
        st.serialize_field("kind", kind)?;
        st.serialize_field("message", &self.to_string())?;
        st.end()
    }
}
impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Db(e.to_string())
    }
}
impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Http(e.without_url().to_string())
    }
}
impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Parse(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn serializes_kind_and_message() {
        let v = serde_json::to_value(AppError::MissingKey).unwrap();
        assert_eq!(v["kind"], "missingKey");
        let v = serde_json::to_value(AppError::Db("x".into())).unwrap();
        assert_eq!(v["kind"], "db");
        assert_eq!(v["message"], "database error: x");
        assert_eq!(
            serde_json::to_value(AppError::Cancelled).unwrap()["kind"],
            "cancelled"
        );
    }
}
