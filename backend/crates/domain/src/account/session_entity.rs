use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};

use super::session_token_vo::SessionTokenHash;
use super::user_entity::UserId;

/// How stale `last_seen_at` may get before it is written again, so that an
/// active session costs at most one write per minute.
const TOUCH_INTERVAL: Duration = Duration::from_secs(60);

/// A server-side session with a sliding expiry: it stays valid while the time
/// since its last use is shorter than the lifetime (`ttl`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    token_hash: SessionTokenHash,
    user_id: UserId,
    created_at: DateTime<Utc>,
    last_seen_at: DateTime<Utc>,
}

impl Session {
    pub fn create(token_hash: SessionTokenHash, user_id: UserId, now: DateTime<Utc>) -> Self {
        Self {
            token_hash,
            user_id,
            created_at: now,
            last_seen_at: now,
        }
    }

    /// Rehydrates a stored session, without applying creation rules.
    pub fn restore(
        token_hash: SessionTokenHash,
        user_id: UserId,
        created_at: DateTime<Utc>,
        last_seen_at: DateTime<Utc>,
    ) -> Self {
        Self {
            token_hash,
            user_id,
            created_at,
            last_seen_at,
        }
    }

    /// Sessions last used at or before this instant have expired by `now`.
    pub fn expiry_cutoff(now: DateTime<Utc>, ttl: Duration) -> DateTime<Utc> {
        TimeDelta::from_std(ttl)
            .ok()
            .and_then(|ttl| now.checked_sub_signed(ttl))
            .unwrap_or(DateTime::<Utc>::MIN_UTC)
    }

    pub fn is_expired(&self, now: DateTime<Utc>, ttl: Duration) -> bool {
        self.last_seen_at <= Self::expiry_cutoff(now, ttl)
    }

    /// Whether using the session now should be recorded: it was last recorded
    /// more than `min(60 s, ttl / 2)` ago, so short lifetimes still slide.
    pub fn needs_touch(&self, now: DateTime<Utc>, ttl: Duration) -> bool {
        let threshold = TOUCH_INTERVAL.min(ttl / 2);
        now.signed_duration_since(self.last_seen_at)
            .to_std()
            .is_ok_and(|idle| idle > threshold)
    }

    /// Records a use of the session, which restarts its lifetime.
    pub fn touch(&mut self, now: DateTime<Utc>) {
        self.last_seen_at = now;
    }

    pub const fn token_hash(&self) -> &SessionTokenHash {
        &self.token_hash
    }

    pub const fn user_id(&self) -> UserId {
        self.user_id
    }

    pub const fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub const fn last_seen_at(&self) -> DateTime<Utc> {
        self.last_seen_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEEK: Duration = Duration::from_secs(604_800);

    fn session_last_seen(ago: Duration, now: DateTime<Utc>) -> Session {
        let last_seen = now - TimeDelta::from_std(ago).unwrap();
        Session::restore(
            SessionTokenHash::from_trusted("hash".to_owned()),
            UserId::generate(),
            last_seen,
            last_seen,
        )
    }

    #[test]
    fn session_expires_after_ttl_of_inactivity() {
        let now = Utc::now();
        let second = Duration::from_secs(1);

        assert!(session_last_seen(WEEK + second, now).is_expired(now, WEEK));
        assert!(session_last_seen(WEEK, now).is_expired(now, WEEK));
        assert!(!session_last_seen(WEEK - second, now).is_expired(now, WEEK));
    }

    #[test]
    fn session_needs_touch_after_a_minute_or_half_the_ttl() {
        let now = Utc::now();
        let short = Duration::from_secs(10);
        let after = |secs| session_last_seen(Duration::from_secs(secs), now);

        assert!(!after(30).needs_touch(now, WEEK));
        assert!(!after(60).needs_touch(now, WEEK));
        assert!(after(61).needs_touch(now, WEEK));
        assert!(!after(4).needs_touch(now, short));
        assert!(after(6).needs_touch(now, short));
    }

    #[test]
    fn touching_restarts_the_lifetime() {
        let now = Utc::now();
        let mut session = session_last_seen(WEEK - Duration::from_secs(1), now);

        session.touch(now);

        assert_eq!(session.last_seen_at(), now);
        assert!(!session.is_expired(now, WEEK));
        assert!(!session.needs_touch(now, WEEK));
    }

    #[test]
    fn an_absurdly_long_lifetime_never_expires() {
        let now = Utc::now();
        let session = session_last_seen(WEEK, now);

        assert!(!session.is_expired(now, Duration::from_secs(u64::MAX)));
    }
}
