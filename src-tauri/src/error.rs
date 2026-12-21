use serde::Serialize;

/// Which service an error came from; the UI shows its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Steam,
    GgDeals,
    Itad,
    // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
    Augmented,
}
impl Source {
    pub fn id(self) -> &'static str {
        match self {
            Source::Steam => "steam",
            Source::GgDeals => "ggdeals",
            Source::Itad => "itad",
            Source::Augmented => "augmented",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Source::Steam => "Steam",
            Source::GgDeals => "GG.deals",
            Source::Itad => "IsThereAnyDeal",
            Source::Augmented => "Augmented Steam",
        }
    }
}

/// Stable machine-readable reason for an error. The UI turns each into a translated sentence;
/// the English `message` is only for logs and debugging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// The request took too long.
    Timeout,
    /// Could not connect (offline, DNS, firewall).
    Connect,
    /// The server answered with this HTTP status (not 401/403/429).
    Status(u16),
    /// The answer could not be read.
    Decode,
    /// Any other network failure.
    Network,
    /// HTTP 429 or the service's own quota message.
    RateLimited,
    /// HTTP 401/403: the key was refused.
    Unauthorized,
    /// The service answered without the expected data.
    BadResponse,
    /// The service refused the request with its own message (kept in `detail`).
    Refused,
    /// Steam answered with an empty or blocked page.
    SteamBlocked,
    /// The ownership check took too long.
    OwnershipTimeout,
    /// The ownership check failed.
    OwnershipFailed,
    /// The system keychain failed.
    Keychain,
    /// Unexpected internal failure.
    Internal,
}
impl Code {
    pub fn id(self) -> &'static str {
        match self {
            Code::Timeout => "timeout",
            Code::Connect => "connect",
            Code::Status(_) => "status",
            Code::Decode => "decode",
            Code::Network => "network",
            Code::RateLimited => "rateLimited",
            Code::Unauthorized => "unauthorized",
            Code::BadResponse => "badResponse",
            Code::Refused => "refused",
            Code::SteamBlocked => "steamBlocked",
            Code::OwnershipTimeout => "ownershipTimeout",
            Code::OwnershipFailed => "ownershipFailed",
            Code::Keychain => "keychain",
            Code::Internal => "internal",
        }
    }
    fn kind(self) -> &'static str {
        match self {
            Code::Timeout
            | Code::Connect
            | Code::Status(_)
            | Code::Network
            | Code::RateLimited
            | Code::Unauthorized => "http",
            Code::Decode | Code::BadResponse => "parse",
            _ => "other",
        }
    }
}

/// Classifies a failed request from the facts reqwest exposes (pure, so it is testable).
pub fn net_code(is_timeout: bool, is_connect: bool, is_decode: bool, status: Option<u16>) -> Code {
    match status {
        Some(429) => Code::RateLimited,
        Some(401 | 403) => Code::Unauthorized,
        Some(s) => Code::Status(s),
        None if is_timeout => Code::Timeout,
        None if is_connect => Code::Connect,
        None if is_decode => Code::Decode,
        None => Code::Network,
    }
}

/// Like `net_code`, but a keyless call never blames the key: 401/403 stay plain HTTP statuses.
pub fn net_code_for(
    keyed: bool,
    is_timeout: bool,
    is_connect: bool,
    is_decode: bool,
    status: Option<u16>,
) -> Code {
    match status {
        Some(s @ (401 | 403)) if !keyed => Code::Status(s),
        _ => net_code(is_timeout, is_connect, is_decode, status),
    }
}

/// An error for an HTTP answer that was not a success (429 and 401/403 get their own codes).
pub fn http_status_error(status: u16, source: Source) -> AppError {
    if status == 429 {
        log::warn!("rate limit (HTTP 429) from {}", source.label());
    }
    AppError::coded(
        net_code(false, false, false, Some(status)),
        Some(source),
        "",
    )
}

/// Structured error for the UI, also used as a payload field (`ggdealsError`, `error`, ...).
#[derive(Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
#[serde(from = "InfoRepr")]
pub struct ErrorInfo {
    pub code: String,
    #[serde(skip_serializing_if = "ErrorParams::is_empty")]
    pub params: ErrorParams,
    /// English text for logs and debugging; the UI does not show it as the main sentence.
    pub message: String,
}
#[derive(Serialize, serde::Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ErrorParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// `steamRateLimited` only: when Steam calls resume (unix seconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

/// Reads the structured form, or a plain string saved by an older version (kept as the message).
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum InfoRepr {
    Full {
        code: String,
        #[serde(default)]
        params: ErrorParams,
        #[serde(default)]
        message: String,
    },
    Legacy(String),
}
impl From<InfoRepr> for ErrorInfo {
    fn from(r: InfoRepr) -> Self {
        match r {
            InfoRepr::Full {
                code,
                params,
                message,
            } => ErrorInfo {
                code,
                params,
                message,
            },
            InfoRepr::Legacy(message) => ErrorInfo {
                // Not in the UI's code table, so it shows the generic sentence plus this text.
                code: "unknown".into(),
                params: ErrorParams::default(),
                message,
            },
        }
    }
}
impl ErrorParams {
    fn is_empty(&self) -> bool {
        self.source.is_none() && self.status.is_none() && self.until.is_none()
    }
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum AppError {
    #[error("database error: {0}")]
    Db(String),
    #[error("missing Steam API key or SteamID")]
    MissingKey,
    #[error("Steam client is not running")]
    SteamNotRunning,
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
    /// Steam answered 429 (or the pause it started is still on): no call to Steam is made until
    /// `until` (unix seconds). Shown as "Steam limited the requests; resuming at HH:MM".
    #[error("Steam: rate limited until {until} (unix)")]
    SteamRateLimited { until: i64 },
    /// A failure with a stable code; `detail` is English, for logs only.
    #[error("{}", coded_text(*service, *code, detail))]
    Coded {
        code: Code,
        service: Option<Source>,
        detail: String,
    },
}

fn coded_text(source: Option<Source>, code: Code, detail: &str) -> String {
    let who = source.map_or("request", Source::label);
    match code {
        Code::Status(s) => format!("{who}: HTTP {s}"),
        Code::Timeout => format!("{who}: timed out"),
        Code::Connect => format!("{who}: could not connect"),
        Code::RateLimited => format!("{who}: rate limit reached, try later"),
        Code::Unauthorized => format!("{who}: key refused"),
        _ if detail.is_empty() => format!("{who}: {}", code.id()),
        _ => format!("{who}: {detail}"),
    }
}
pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn coded(code: Code, service: Option<Source>, detail: impl Into<String>) -> Self {
        AppError::Coded {
            code,
            service,
            detail: detail.into(),
        }
    }
    /// Maps a reqwest error; `keyed` says an API key was sent (only then does 401/403 mean a bad key).
    pub fn from_reqwest(e: reqwest::Error, keyed: bool) -> Self {
        let e = e.without_url();
        let code = net_code_for(
            keyed,
            e.is_timeout(),
            e.is_connect(),
            e.is_decode(),
            e.status().map(|s| s.as_u16()),
        );
        AppError::coded(code, None, e.to_string())
    }
    /// Names the service when the error does not know it yet.
    pub fn with_source(self, s: Source) -> Self {
        match self {
            AppError::Coded {
                code,
                service: None,
                detail,
            } => AppError::Coded {
                code,
                service: Some(s),
                detail,
            },
            e => e,
        }
    }
    fn kind(&self) -> &'static str {
        match self {
            AppError::Db(_) => "db",
            AppError::MissingKey => "missingKey",
            AppError::SteamNotRunning => "steamNotRunning",
            AppError::Other(_) => "other",
            AppError::ScanInProgress => "scanInProgress",
            AppError::InvalidSteamId => "invalidSteamId",
            AppError::InvalidInput => "invalidInput",
            AppError::CheckInProgress => "checkInProgress",
            AppError::Cancelled => "cancelled",
            AppError::SteamRateLimited { .. } => "steamRateLimited",
            AppError::Coded { code, .. } => code.kind(),
        }
    }
    /// The code the UI translates: the kind for plain variants, the `Code` id for coded ones.
    fn code_id(&self) -> &'static str {
        match self {
            AppError::Coded { code, .. } => code.id(),
            AppError::Other(_) => "internal",
            e => e.kind(),
        }
    }
    /// Structured form for payload fields and for the serialized error.
    pub fn info(&self) -> ErrorInfo {
        let mut params = ErrorParams::default();
        if let AppError::SteamRateLimited { until } = self {
            params.source = Some(Source::Steam.id().to_string());
            params.until = Some(*until);
        }
        if let AppError::Coded { code, service, .. } = self {
            params.source = service.map(|s| s.id().to_string());
            if let Code::Status(s) = code {
                params.status = Some(*s);
            }
        }
        ErrorInfo {
            code: self.code_id().to_string(),
            params,
            message: self.to_string(),
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let info = self.info();
        let mut st = s.serialize_struct("AppError", 4)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("code", &info.code)?;
        st.serialize_field("params", &info.params)?;
        st.serialize_field("message", &info.message)?;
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
        AppError::from_reqwest(e, true)
    }
}
impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::coded(Code::Decode, None, e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializes_kind_and_message() {
        let v = serde_json::to_value(AppError::MissingKey).unwrap();
        assert_eq!(v["kind"], "missingKey");
        assert_eq!(v["code"], "missingKey");
        let v = serde_json::to_value(AppError::Db("x".into())).unwrap();
        assert_eq!(v["kind"], "db");
        assert_eq!(v["code"], "db");
        assert_eq!(v["message"], "database error: x");
        assert_eq!(
            serde_json::to_value(AppError::Cancelled).unwrap()["kind"],
            "cancelled"
        );
    }

    #[test]
    fn every_code_serializes_with_its_id_kind_and_params() {
        let cases = [
            (Code::Timeout, "timeout", "http"),
            (Code::Connect, "connect", "http"),
            (Code::Status(503), "status", "http"),
            (Code::Decode, "decode", "parse"),
            (Code::Network, "network", "http"),
            (Code::RateLimited, "rateLimited", "http"),
            (Code::Unauthorized, "unauthorized", "http"),
            (Code::BadResponse, "badResponse", "parse"),
            (Code::Refused, "refused", "other"),
            (Code::SteamBlocked, "steamBlocked", "other"),
            (Code::OwnershipTimeout, "ownershipTimeout", "other"),
            (Code::OwnershipFailed, "ownershipFailed", "other"),
            (Code::Keychain, "keychain", "other"),
            (Code::Internal, "internal", "other"),
        ];
        for (code, id, kind) in cases {
            let v =
                serde_json::to_value(AppError::coded(code, Some(Source::GgDeals), "d")).unwrap();
            assert_eq!(v["code"], id);
            assert_eq!(v["kind"], kind);
            assert_eq!(v["params"]["source"], "ggdeals");
        }
        let v = serde_json::to_value(http_status_error(503, Source::Itad)).unwrap();
        assert_eq!(v["params"], json!({"source": "itad", "status": 503}));
        assert_eq!(v["message"], "IsThereAnyDeal: HTTP 503");
        // No source and no status: params is an empty object.
        let v = serde_json::to_value(AppError::coded(Code::Keychain, None, "")).unwrap();
        assert_eq!(v["params"], json!({}));
    }

    #[test]
    fn plain_variants_get_a_code() {
        assert_eq!(AppError::Other("x".into()).info().code, "internal");
        assert_eq!(AppError::SteamNotRunning.info().code, "steamNotRunning");
    }

    #[test]
    fn net_code_maps_reqwest_facts() {
        assert_eq!(net_code(true, true, false, None), Code::Timeout);
        assert_eq!(net_code(false, true, false, None), Code::Connect);
        assert_eq!(net_code(false, false, true, None), Code::Decode);
        assert_eq!(net_code(false, false, false, None), Code::Network);
        assert_eq!(net_code(false, false, false, Some(429)), Code::RateLimited);
        assert_eq!(net_code(false, false, false, Some(401)), Code::Unauthorized);
        assert_eq!(net_code(false, false, false, Some(403)), Code::Unauthorized);
        assert_eq!(net_code(false, false, false, Some(500)), Code::Status(500));
        // A status wins over the other facts.
        assert_eq!(net_code(true, true, true, Some(404)), Code::Status(404));
    }

    #[test]
    fn keyless_calls_never_blame_the_key() {
        assert_eq!(
            net_code_for(false, false, false, false, Some(403)),
            Code::Status(403)
        );
        assert_eq!(
            net_code_for(false, false, false, false, Some(401)),
            Code::Status(401)
        );
        assert_eq!(
            net_code_for(true, false, false, false, Some(403)),
            Code::Unauthorized
        );
        assert_eq!(
            net_code_for(false, false, false, false, Some(429)),
            Code::RateLimited
        );
        assert_eq!(net_code_for(false, true, false, false, None), Code::Timeout);
    }

    #[test]
    fn old_saved_summaries_still_load() {
        // `error` as a plain string from a previous version, then null, then the structured form.
        let old: Option<ErrorInfo> =
            serde_json::from_value(json!("wishlist: network error: x")).unwrap();
        let old = old.unwrap();
        assert_eq!(old.code, "unknown");
        assert_eq!(old.message, "wishlist: network error: x");
        let none: Option<ErrorInfo> = serde_json::from_value(json!(null)).unwrap();
        assert!(none.is_none());
        let new: Option<ErrorInfo> =
            serde_json::from_value(json!({"code": "timeout", "params": {"source": "steam"}}))
                .unwrap();
        assert_eq!(new.unwrap().code, "timeout");
    }

    #[test]
    fn with_source_fills_only_a_missing_source() {
        let e = AppError::coded(Code::Timeout, None, "").with_source(Source::Steam);
        assert_eq!(e.info().params.source.as_deref(), Some("steam"));
        let e = e.with_source(Source::Itad);
        assert_eq!(e.info().params.source.as_deref(), Some("steam"));
    }

    #[test]
    fn error_info_reads_old_plain_strings() {
        let old: ErrorInfo = serde_json::from_value(json!("wishlist: boom")).unwrap();
        assert_eq!(old.code, "unknown");
        assert_eq!(old.message, "wishlist: boom");
        let new = http_status_error(500, Source::Steam).info();
        let back: ErrorInfo = serde_json::from_value(serde_json::to_value(&new).unwrap()).unwrap();
        assert_eq!(back, new);
    }
}
