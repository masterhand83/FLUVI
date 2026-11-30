//! Ordinary-street rule lookup and its v1 interpretation.
//! Periodic streets use a separate snapshot movement algorithm.

#[path = "../traffic_rules.rs"]
mod table;

/// Raw v1 table lookup. Missing neighborhoods are not rules with result zero.
pub fn rule(upstream: u8, center: u8, downstream: u8) -> Option<u8> {
    if upstream > 7 || center > 7 || downstream > 7 {
        return None;
    }
    table::RULES[usize::from(upstream) * 64 + usize::from(center) * 8 + usize::from(downstream)]
}

/// Resolve a valid neighborhood, retaining the center when a rule is missing
/// or when an occupied cell remains occupied. Vehicle classes must not change.
pub(super) fn transition(upstream: u8, center: u8, downstream: u8) -> u8 {
    match rule(upstream, center, downstream) {
        Some(result) if result > 0 && center > 0 => center,
        Some(result) => result,
        None => center,
    }
}
