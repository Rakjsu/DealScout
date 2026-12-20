use crate::error::{AppError, AppResult, Code};
const SERVICE: &str = "DealScout";
pub const STEAM_KEY: &str = "steam_api_key";
pub const GGDEALS_KEY: &str = "ggdeals_api_key";
pub const ITAD_KEY: &str = "itad_api_key";

fn entry(name: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, name)
        .map_err(|e| AppError::coded(Code::Keychain, None, e.to_string()))
}
pub fn get(name: &str) -> AppResult<Option<String>> {
    match entry(name)?.get_password() {
        Ok(v) => Ok(Some(v)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(AppError::coded(Code::Keychain, None, e.to_string())),
    }
}
pub fn set(name: &str, value: &str) -> AppResult<()> {
    entry(name)?
        .set_password(value)
        .map_err(|e| AppError::coded(Code::Keychain, None, e.to_string()))
}
pub fn delete(name: &str) -> AppResult<()> {
    match entry(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(AppError::coded(Code::Keychain, None, e.to_string())),
    }
}
