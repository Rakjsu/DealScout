use std::time::Duration;
use tokio::{sync::Mutex, time::Instant};

/// Minimum gap between Steam Store API calls (project rule: >= 1.5 s).
pub const STEAM_STORE_GAP: Duration = Duration::from_millis(1500);

pub struct RateLimiter {
    min: Duration,
    last: Mutex<Option<Instant>>,
}
impl RateLimiter {
    pub fn new(min: Duration) -> Self {
        Self {
            min,
            last: Mutex::new(None),
        }
    }
    pub async fn wait(&self) {
        let mut last = self.last.lock().await;
        if let Some(t) = *last {
            let next = t + self.min;
            if Instant::now() < next {
                tokio::time::sleep_until(next).await;
            }
        }
        *last = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const GAP: Duration = STEAM_STORE_GAP;

    #[test]
    fn steam_store_gap_respects_the_minimum() {
        assert!(STEAM_STORE_GAP >= Duration::from_millis(1500));
    }

    #[tokio::test(start_paused = true)]
    async fn first_call_is_immediate_then_spaced() {
        let rl = RateLimiter::new(GAP);
        let t0 = Instant::now();
        rl.wait().await;
        assert_eq!(t0.elapsed(), Duration::ZERO);
        rl.wait().await;
        assert!(t0.elapsed() >= GAP);
        rl.wait().await;
        assert!(t0.elapsed() >= GAP * 2);
    }

    #[tokio::test(start_paused = true)]
    async fn no_extra_wait_when_gap_already_elapsed() {
        let rl = RateLimiter::new(GAP);
        rl.wait().await;
        tokio::time::advance(Duration::from_secs(5)).await;
        let t = Instant::now();
        rl.wait().await;
        assert_eq!(t.elapsed(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn concurrent_callers_queue_with_spacing() {
        let rl = std::sync::Arc::new(RateLimiter::new(GAP));
        let t0 = Instant::now();
        let mut hs = Vec::new();
        for _ in 0..4 {
            let rl = rl.clone();
            hs.push(tokio::spawn(async move {
                rl.wait().await;
                Instant::now()
            }));
        }
        let mut times = Vec::new();
        for h in hs {
            times.push(h.await.unwrap());
        }
        times.sort();
        assert_eq!(times[0] - t0, Duration::ZERO);
        for w in times.windows(2) {
            assert!(w[1] - w[0] >= GAP, "calls closer than the minimum gap");
        }
        assert!(times[3] - t0 >= GAP * 3);
    }
}
