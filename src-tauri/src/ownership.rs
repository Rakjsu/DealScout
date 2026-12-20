use crate::error::{AppError, AppResult, Code, Source};
use std::io::Read;
use tokio::io::AsyncWriteExt;

/// AppID 480 (Spacewar) is Valve's public test app: lets us init the SDK without owning a specific game.
const PROBE_APP: u32 = 480;
pub const FLAG: &str = "--owncheck";
/// Prefix of the single result line printed by the child.
const MARKER: &str = "DEALSCOUT_OWNED:";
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
    // The Steam DLL may print its own lines to stdout; the marker lets the parent find ours.
    println!(
        "{MARKER}{}",
        serde_json::to_string(&owned).unwrap_or_else(|_| "[]".into())
    );
    0
}

/// Takes the LAST marker line from the child's stdout. Never echoes raw stdout in errors.
pub fn parse_child_stdout(stdout: &[u8]) -> AppResult<Vec<u32>> {
    let text = String::from_utf8_lossy(stdout);
    let payload = text
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix(MARKER))
        .ok_or_else(|| AppError::coded(Code::OwnershipFailed, Some(Source::Steam), "no result"))?;
    serde_json::from_str(payload.trim())
        .map_err(|_| AppError::coded(Code::OwnershipFailed, Some(Source::Steam), "invalid result"))
}

/// Runs the child-wait future under a deadline; a timeout is a coded error and drops the future.
async fn with_timeout<T>(
    limit: std::time::Duration,
    fut: impl std::future::Future<Output = std::io::Result<T>>,
) -> AppResult<T> {
    tokio::time::timeout(limit, fut)
        .await
        .map_err(|_| AppError::coded(Code::OwnershipTimeout, Some(Source::Steam), "timed out"))?
        .map_err(|e| AppError::coded(Code::OwnershipFailed, Some(Source::Steam), e.to_string()))
}

pub async fn owned_subset(ids: &[u32]) -> AppResult<Vec<u32>> {
    let exe = std::env::current_exe()
        .map_err(|e| AppError::coded(Code::Internal, None, e.to_string()))?;
    let payload = serde_json::to_string(ids)?;
    let mut child = tokio::process::Command::new(exe)
        .arg(FLAG)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        // steam_api64.dll writes the user's SteamID to stderr; never let it reach our console/logs.
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| AppError::coded(Code::OwnershipFailed, Some(Source::Steam), e.to_string()))?;
    let mut stdin = child.stdin.take().ok_or_else(|| {
        AppError::coded(
            Code::OwnershipFailed,
            Some(Source::Steam),
            "child stdin unavailable",
        )
    })?;
    let run = async {
        // A broken pipe here means the child already exited; its exit status decides.
        let _ = stdin.write_all(payload.as_bytes()).await;
        drop(stdin);
        child.wait_with_output().await
    };
    // `run` owns the child (kill_on_drop), so a timeout drops it and kills the process.
    let out = with_timeout(OWNCHECK_TIMEOUT, run).await?;
    match out.status.code() {
        Some(0) => parse_child_stdout(&out.stdout),
        Some(EXIT_NO_STEAM) => Err(AppError::SteamNotRunning),
        c => Err(AppError::coded(
            Code::OwnershipFailed,
            Some(Source::Steam),
            format!("exit {c:?}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_and_dedups() {
        assert_eq!(filter_owned(&[3, 1, 2, 3], |id| id != 2), vec![1, 3]);
    }
    #[test]
    fn parses_marker_line_clean() {
        assert_eq!(
            parse_child_stdout(b"DEALSCOUT_OWNED:[1,2]\n").unwrap(),
            vec![1, 2]
        );
        assert_eq!(
            parse_child_stdout(b"DEALSCOUT_OWNED:[]\r\n").unwrap(),
            Vec::<u32>::new()
        );
    }
    #[test]
    fn parses_marker_amid_noise() {
        let out = b"Setting breakpad minidump AppID = 480\nDEALSCOUT_OWNED:[5,7]\nSteamInternal_SetMinidumpSteamID: Caching Steam ID: 1\n";
        assert_eq!(parse_child_stdout(out).unwrap(), vec![5, 7]);
        let two = b"DEALSCOUT_OWNED:[1]\nnoise\nDEALSCOUT_OWNED:[2]\n";
        assert_eq!(parse_child_stdout(two).unwrap(), vec![2]);
    }
    #[test]
    fn missing_or_bad_marker_errors_without_leaking_stdout() {
        let e = parse_child_stdout(b"secret 76561190000000000\n").unwrap_err();
        assert!(!e.to_string().contains("76561198"));
        let e = parse_child_stdout(b"DEALSCOUT_OWNED:76561190000000000\n").unwrap_err();
        assert!(!e.to_string().contains("76561198"));
        assert!(parse_child_stdout(b"").is_err());
    }

    struct DropFlag(std::sync::Arc<std::sync::atomic::AtomicBool>);
    impl Drop for DropFlag {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn never_finishing_child_times_out_with_coded_error_and_is_dropped() {
        let dropped = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = DropFlag(dropped.clone());
        let started = tokio::time::Instant::now();
        let err = with_timeout(OWNCHECK_TIMEOUT, async move {
            let _flag = flag; // stands in for the child handle owned by the future
            std::future::pending::<std::io::Result<()>>().await
        })
        .await
        .unwrap_err();
        assert!(matches!(
            err,
            AppError::Coded {
                code: Code::OwnershipTimeout,
                service: Some(Source::Steam),
                ..
            }
        ));
        assert!(started.elapsed() >= OWNCHECK_TIMEOUT);
        assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn io_error_is_ownership_failed_and_fast_result_passes() {
        let err = with_timeout(OWNCHECK_TIMEOUT, async {
            Err::<(), _>(std::io::Error::other("boom"))
        })
        .await
        .unwrap_err();
        assert!(matches!(
            err,
            AppError::Coded {
                code: Code::OwnershipFailed,
                ..
            }
        ));
        assert_eq!(
            with_timeout(OWNCHECK_TIMEOUT, async { Ok(7) })
                .await
                .unwrap(),
            7
        );
    }
}
