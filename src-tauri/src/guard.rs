//! Keeps one failure from taking the rest of the app with it (item 68): poison-tolerant locking
//! and a wrapper that turns a panic inside a task into a plain error.
//!
//! A panic while a `std` mutex is held poisons it, and a plain `lock().unwrap()` then panics on
//! every later call. The data behind these locks is a SQLite connection, counters and caches, all
//! of which stay consistent after a panic, so the guard is simply recovered.

use std::{
    future::Future,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

/// Locks `m`, recovering the guard when a previous holder panicked.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `fut` as its own task and returns its output, or the panic text when it panicked (or an
/// error text when the task was cancelled). Needs a Tokio runtime.
pub async fn catch_panic<T, F>(fut: F) -> Result<T, String>
where
    F: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    match tokio::spawn(fut).await {
        Ok(v) => Ok(v),
        Err(e) if e.is_panic() => Err(crate::diag::panic_text(&*e.into_panic())),
        Err(e) => Err(e.to_string()),
    }
}

/// Runs `iteration` again and again while `keep_going()` says so. An iteration that panics is
/// logged, reported through `on_failure` and followed by a pause of `pause`; the loop itself never
/// ends because of it.
pub async fn supervise<F, Fut>(
    mut iteration: F,
    pause: Duration,
    mut keep_going: impl FnMut() -> bool,
    mut on_failure: impl FnMut(&str),
) where
    F: FnMut() -> Fut,
    Fut: Future<Output = ()> + Send + 'static,
{
    while keep_going() {
        if let Err(msg) = catch_panic(iteration()).await {
            log::error!("background iteration failed, continuing: {msg}");
            on_failure(&msg);
            tokio::time::sleep(pause).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn lock_works_after_a_holder_panicked() {
        let m = Arc::new(Mutex::new(5));
        let m2 = Arc::clone(&m);
        let _ = std::thread::spawn(move || {
            let _g = m2.lock().unwrap();
            panic!("poisoning on purpose");
        })
        .join();
        assert!(m.is_poisoned(), "the setup must really poison the mutex");
        assert!(m.lock().is_err(), "a plain lock fails now");
        let mut g = lock(&m);
        assert_eq!(*g, 5);
        *g = 6;
        drop(g);
        assert_eq!(*lock(&m), 6);
    }

    #[tokio::test]
    async fn catch_panic_returns_the_value_or_the_panic_text() {
        assert_eq!(catch_panic(async { 7 }).await, Ok(7));
        let r: Result<(), String> = catch_panic(async { panic!("it broke") }).await;
        assert_eq!(r, Err("it broke".to_string()));
        let r: Result<(), String> = catch_panic(async {
            let n = 3;
            panic!("formatted {n}")
        })
        .await;
        assert_eq!(r, Err("formatted 3".to_string()));
    }

    #[tokio::test(start_paused = true)]
    async fn the_loop_goes_on_after_an_iteration_panics() {
        let calls = Arc::new(AtomicUsize::new(0));
        let done = Arc::new(AtomicUsize::new(0));
        let failures = Arc::new(AtomicUsize::new(0));
        let (c, d, f) = (calls.clone(), done.clone(), failures.clone());
        let started = tokio::time::Instant::now();
        supervise(
            move || {
                let n = c.fetch_add(1, Ordering::SeqCst);
                let d = d.clone();
                async move {
                    if n == 0 {
                        panic!("first round dies");
                    }
                    d.fetch_add(1, Ordering::SeqCst);
                }
            },
            Duration::from_secs(1800),
            {
                let calls = calls.clone();
                move || calls.load(Ordering::SeqCst) < 3
            },
            move |msg| {
                assert_eq!(msg, "first round dies");
                f.fetch_add(1, Ordering::SeqCst);
            },
        )
        .await;
        assert_eq!(calls.load(Ordering::SeqCst), 3);
        assert_eq!(
            done.load(Ordering::SeqCst),
            2,
            "the rounds after the panic ran"
        );
        assert_eq!(failures.load(Ordering::SeqCst), 1);
        assert!(
            started.elapsed() >= Duration::from_secs(1800),
            "it paused after the failure"
        );
    }
}
