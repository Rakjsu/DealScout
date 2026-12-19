use crate::error::{AppError, AppResult};
use std::io::Read;
use tokio::io::AsyncWriteExt;

/// AppID 480 (Spacewar) is Valve's public test app: lets us init the SDK without owning a specific game.
const PROBE_APP: u32 = 480;
pub const FLAG: &str = "--owncheck";
const EXIT_NO_STEAM: i32 = 3;
const EXIT_BAD_INPUT: i32 = 2;
const OWNCHECK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(20);

pub fn filter_owned(ids: &[u32], is_owned: impl Fn(u32) -> bool) -> Vec<u32> {
    let mut v: Vec<u32> = ids.iter().copied().filter(|&id| is_owned(id)).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Child-process entry. Short-lived so Steam shows "in-game" only for the seconds it runs.
pub fn run_child() -> i32 {
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return EXIT_BAD_INPUT;
    }
    let ids: Vec<u32> = match serde_json::from_str(&input) {
        Ok(v) => v,
        Err(_) => return EXIT_BAD_INPUT,
    };
    let client = match steamworks::Client::init_app(PROBE_APP) {
        Ok(c) => c,
        Err(_) => return EXIT_NO_STEAM,
    };
    let apps = client.apps();
    let owned = filter_owned(&ids, |id| apps.is_subscribed_app(steamworks::AppId(id)));
    println!(
        "{}",
        serde_json::to_string(&owned).unwrap_or_else(|_| "[]".into())
    );
    0
}

pub async fn owned_subset(ids: &[u32]) -> AppResult<Vec<u32>> {
    let exe = std::env::current_exe().map_err(|e| AppError::Other(e.to_string()))?;
    let payload = serde_json::to_string(ids)?;
    let mut child = tokio::process::Command::new(exe)
        .arg(FLAG)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| AppError::Other(e.to_string()))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| AppError::Other("child stdin unavailable".into()))?;
    let run = async {
        // A broken pipe here means the child already exited; its exit status decides.
        let _ = stdin.write_all(payload.as_bytes()).await;
        drop(stdin);
        child.wait_with_output().await
    };
    let out = tokio::time::timeout(OWNCHECK_TIMEOUT, run)
        .await
        .map_err(|_| AppError::Other("Steam ownership check timed out".into()))?
        .map_err(|e| AppError::Other(e.to_string()))?;
    match out.status.code() {
        Some(0) => Ok(serde_json::from_slice(&out.stdout)?),
        Some(EXIT_NO_STEAM) => Err(AppError::SteamNotRunning),
        c => Err(AppError::Other(format!("ownership check failed ({c:?})"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_and_dedups() {
        assert_eq!(filter_owned(&[3, 1, 2, 3], |id| id != 2), vec![1, 3]);
    }
}
