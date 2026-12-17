use jmu_ipc::{Adapter, Settings};
use std::time::{Duration, Instant};

pub fn select(
    settings: &Settings,
    adapters: &[Adapter],
    active: Option<&Adapter>,
) -> Option<Adapter> {
    if !settings.adapter.is_empty() {
        return adapters
            .iter()
            .find(|a| a.guid.eq_ignore_ascii_case(&settings.adapter))
            .cloned();
    }
    // Keep the connected card even if Windows changes the enumeration order.
    active
        .and_then(|old| adapters.iter().find(|a| a.up && a.guid == old.guid))
        .or_else(|| adapters.iter().find(|a| a.up && a.name == "以太网"))
        .or_else(|| adapters.iter().find(|a| a.up))
        .or_else(|| adapters.first())
        .cloned()
}

#[derive(Default)]
pub struct Policy {
    pub wanted: bool,
    pub due: Option<Instant>,
    pub attempts: u32,
}

impl Policy {
    pub fn start(&mut self) {
        self.wanted = true;
        self.attempts = 0;
        self.due = Some(Instant::now());
    }

    pub fn stop(&mut self) {
        self.wanted = false;
        self.due = None;
        self.attempts = 0;
    }

    pub fn unplugged(&mut self, reconnect: bool) {
        self.wanted &= reconnect;
        self.due = None;
    }

    pub fn restored(&mut self) {
        if self.wanted {
            self.due = Some(Instant::now());
        }
    }

    pub fn failure(&mut self, retryable: bool, reconnect: bool) -> Option<u64> {
        if !self.wanted || !retryable || !reconnect {
            self.stop();
            return None;
        }
        let delay = [3, 5, 10, 30, 60][self.attempts.min(4) as usize];
        self.attempts = self.attempts.saturating_add(1);
        self.due = Some(Instant::now() + Duration::from_secs(delay));
        Some(delay)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_disconnect_and_rejection_are_sticky() {
        let mut auth = Policy::default();
        auth.start();
        auth.stop();
        auth.restored();
        assert!(auth.due.is_none());
        auth.start();
        assert_eq!(auth.failure(false, true), None);
        auth.unplugged(true);
        auth.restored();
        assert!(auth.due.is_none());
    }

    #[test]
    fn cable_and_retry_schedule() {
        let mut auth = Policy::default();
        auth.start();
        for seconds in [3, 5, 10, 30, 60, 60] {
            assert_eq!(auth.failure(true, true), Some(seconds));
        }
        auth.unplugged(true);
        assert!(auth.due.is_none());
        auth.restored();
        assert!(auth.due.unwrap() <= Instant::now());
        auth.unplugged(false);
        auth.restored();
        assert!(auth.due.is_none());
    }

    #[test]
    fn auto_picks_wired_and_respects_explicit_choice() {
        let mut settings = Settings::default();
        let cards = [
            Adapter {
                guid: "a".into(),
                up: true,
                ..Default::default()
            },
            Adapter {
                guid: "b".into(),
                name: "以太网".into(),
                up: true,
                ..Default::default()
            },
        ];
        assert_eq!(select(&settings, &cards, None).unwrap().guid, "b");
        assert_eq!(
            select(&settings, &cards, Some(&cards[0])).unwrap().guid,
            "a"
        );
        settings.adapter = "missing".into();
        assert!(select(&settings, &cards, None).is_none());
    }
}
