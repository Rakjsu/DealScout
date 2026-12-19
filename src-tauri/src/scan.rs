use crate::{
    db::Db,
    error::AppResult,
    ownership,
    sources::steam::{AppDetails, OwnedGame, Steam},
};
use serde::Serialize;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MissingDlc {
    pub game_appid: u32,
    pub game_name: String,
    pub dlc: AppDetails,
}

#[derive(Serialize, Clone)]
pub struct Progress {
    pub phase: &'static str,
    pub done: u32,
    pub total: u32,
}

pub fn missing(dlc_by_game: &[(OwnedGame, Vec<u32>)], owned: &[u32]) -> Vec<(OwnedGame, u32)> {
    dlc_by_game
        .iter()
        .flat_map(|(g, ids)| {
            ids.iter()
                .filter(|id| !owned.contains(id))
                .map(move |&id| (g.clone(), id))
        })
        .collect()
}

/// Shared flag: true while a scan runs. Managed as Tauri state.
#[derive(Default)]
pub struct ScanState {
    running: AtomicBool,
    last: Mutex<Option<AppResult<Vec<MissingDlc>>>>,
}

pub struct ScanGuard<'a>(&'a AtomicBool);

impl ScanState {
    /// Claims the scan slot; the returned guard releases it on drop (every exit path).
    pub fn try_start(&self) -> Option<ScanGuard<'_>> {
        self.running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| ScanGuard(&self.running))
    }
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }
    /// Stores the outcome of the latest scan so remounted pages can fetch it.
    pub fn store(&self, outcome: AppResult<Vec<MissingDlc>>) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
    }
    pub fn last(&self) -> Option<AppResult<Vec<MissingDlc>>> {
        self.last.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

const WEEK: i64 = 7 * 24 * 3600;
const DAY: i64 = 24 * 3600;

pub async fn run(
    steam: &Steam,
    db: &Db,
    key: &str,
    steamid: &str,
    cc: &str,
    lang: &str,
    on_progress: impl Fn(Progress),
) -> AppResult<Vec<MissingDlc>> {
    // Fail fast (seconds) if Steam isn't running, before the long games phase.
    ownership::owned_subset(&[]).await?;
    let games = steam.owned_games(db, key, steamid).await?;
    let total = games.len() as u32;
    let mut dlc_by_game = Vec::new();
    for (i, g) in games.into_iter().enumerate() {
        // Game DLC lists change rarely: cache a week. Failures on one game don't stop the scan.
        if let Ok(Some(d)) = steam.app_details(db, g.appid, cc, lang, WEEK).await
            && !d.dlc.is_empty()
        {
            dlc_by_game.push((g, d.dlc));
        }
        on_progress(Progress {
            phase: "games",
            done: i as u32 + 1,
            total,
        });
    }
    let all: Vec<u32> = dlc_by_game
        .iter()
        .flat_map(|(_, ids)| ids.clone())
        .collect();
    let owned = ownership::owned_subset(&all).await?;
    let mut out = Vec::new();
    let todo = missing(&dlc_by_game, &owned);
    let total = todo.len() as u32;
    for (i, (g, dlc_id)) in todo.into_iter().enumerate() {
        if let Ok(Some(d)) = steam.app_details(db, dlc_id, cc, lang, DAY).await {
            out.push(MissingDlc {
                game_appid: g.appid,
                game_name: g.name.clone(),
                dlc: d,
            });
        }
        on_progress(Progress {
            phase: "dlcs",
            done: i as u32 + 1,
            total,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sources::steam::OwnedGame;
    #[test]
    fn scan_guard_blocks_second_and_releases_on_drop() {
        let st = ScanState::default();
        {
            let _g = st.try_start().expect("first start");
            assert!(st.is_running());
            assert!(st.try_start().is_none());
        }
        assert!(!st.is_running());
        assert!(st.try_start().is_some());
    }
    #[test]
    fn stores_and_returns_last_outcome() {
        let st = ScanState::default();
        assert!(st.last().is_none());
        st.store(Err(crate::error::AppError::MissingKey));
        assert!(matches!(
            st.last(),
            Some(Err(crate::error::AppError::MissingKey))
        ));
        st.store(Ok(vec![]));
        assert!(matches!(st.last(), Some(Ok(v)) if v.is_empty()));
    }
    #[test]
    fn keeps_only_unowned_in_game_order() {
        let g = |id, n: &str| OwnedGame {
            appid: id,
            name: n.into(),
        };
        let input = vec![(g(1, "A"), vec![10, 11]), (g(2, "B"), vec![20])];
        let r = missing(&input, &[11]);
        assert_eq!(
            r.iter().map(|(g, d)| (g.appid, *d)).collect::<Vec<_>>(),
            vec![(1, 10), (2, 20)]
        );
    }
}
