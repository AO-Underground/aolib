//! Tick helpers. `[soundt]` and MS `sfx_delay` are in ticks of this many ms.

/// Milliseconds per tick.
pub const TICK_MS: i64 = 40;

/// Milliseconds to ticks, rounding half up (e.g. 500 ms -> 13 ticks).
pub fn ms_to_ticks(ms: i64) -> i64 {
    ((ms as f64) / TICK_MS as f64 + 0.5).floor() as i64
}

/// Ticks to milliseconds.
pub fn ticks_to_ms(ticks: i64) -> i64 {
    ticks * TICK_MS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_half_up() {
        assert_eq!(ms_to_ticks(500), 13);
        assert_eq!(ms_to_ticks(480), 12);
        assert_eq!(ticks_to_ms(8), 320);
    }
}
