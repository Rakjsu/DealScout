use std::time::Duration;
use tokio::{sync::Mutex, time::Instant};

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
    #[tokio::test]
    async fn spaces_calls() {
        let rl = RateLimiter::new(Duration::from_millis(100));
        let t = std::time::Instant::now();
        rl.wait().await;
        rl.wait().await;
        rl.wait().await;
        assert!(t.elapsed() >= Duration::from_millis(200));
    }
}
