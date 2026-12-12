//! Resource policy is deliberately separate from WebView2 calls. Unknown pages are never suspended.
use std::time::Duration;

pub const BALANCED_SLEEP: Duration = Duration::from_secs(600);
pub const MAXIMUM_SLEEP: Duration = Duration::from_secs(120);
pub const DEEP_SLEEP: Duration = Duration::from_secs(900);

pub fn lower_target(mode: &str, protected: bool, idle: Duration) -> bool {
    if protected {return false;}
    match mode { "balanced" => idle >= BALANCED_SLEEP, "maximum" => idle >= MAXIMUM_SLEEP, _ => false }
}

// A soft target does not stop scripts, networking or discard document state.
pub fn soft_target(mode: &str, protected: bool, hard_guard: bool, idle: Duration) -> bool {
    if protected || !hard_guard { return false; }
    match mode { "balanced" => idle >= Duration::from_secs(30), "maximum" => idle >= Duration::from_secs(15), _ => false }
}

pub fn suspend(mode: &str, protected: bool, guard: bool, idle: Duration) -> bool {
    lower_target(mode, protected || guard, idle)
}

pub fn discard(mode: &str, manual: bool, protected: bool, guard: bool, idle: Duration, engine_suspended: bool) -> bool {
    !protected && !guard && engine_suspended && (manual || (mode == "maximum" && idle >= DEEP_SLEEP))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn secs(s: u64) -> Duration { Duration::from_secs(s) }
    #[test]
    fn soft_target_is_separate_from_suspend() {
        assert!(!soft_target("balanced", false, true, secs(29)));
        assert!(soft_target("balanced", false, true, secs(30)));
        assert!(soft_target("maximum", false, true, secs(15)));
        assert!(!soft_target("maximum", true, true, secs(900)));
        assert!(!soft_target("maximum", false, false, secs(900)));
        assert!(!soft_target("performance", false, true, secs(900)));
    }
    #[test]
    fn balanced_waits_ten_minutes_and_never_auto_discards() {
        assert!(!lower_target("balanced", false, secs(599)));
        assert!(lower_target("balanced", false, secs(600)));
        assert!(suspend("balanced", false, false, secs(600)));
        assert!(!discard("balanced", false, false, false, secs(1800), true));
    }
    #[test]
    fn protected_and_unknown_pages_are_not_suspended_or_discarded() {
        assert!(!lower_target("maximum", true, secs(1800)));
        assert!(!suspend("maximum", true, false, secs(1800)));
        assert!(!suspend("maximum", false, true, secs(1800)));
        assert!(!discard("maximum", true, true, false, secs(1800), true));
        assert!(!discard("maximum", true, false, true, secs(1800), true));
    }
    #[test]
    fn maximum_waits_two_minutes_and_discards_after_fifteen() {
        assert!(!suspend("maximum", false, false, secs(119)));
        assert!(suspend("maximum", false, false, secs(120)));
        assert!(!discard("maximum", false, false, false, secs(899), true));
        assert!(!discard("maximum", true, false, false, secs(1800), false));
        assert!(discard("maximum", false, false, false, secs(900), true));
        assert!(discard("balanced", true, false, false, secs(600), true));
    }
    #[test]
    fn performance_never_auto_suspends() {
        assert!(!lower_target("performance", false, secs(1800)));
        assert!(!suspend("performance", false, false, secs(1800)));
        assert!(!discard("performance", false, false, false, secs(1800), true));
        assert!(!lower_target("unknown", false, secs(1800)));
    }
}
