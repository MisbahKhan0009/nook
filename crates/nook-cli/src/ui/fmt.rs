//! Number and text formatting for the side panel, the chip and the pane header.

/// Token count: `950`, `18.2k`, `124k`, `1.92M`.
pub fn tokens(n: u64) -> String {
    if n < 1_000 {
        return n.to_string();
    }
    if n < 99_950 {
        let k = format!("{:.1}", n as f64 / 1_000.0);
        return format!("{}k", k.strip_suffix(".0").unwrap_or(&k));
    }
    if n < 999_500 {
        return format!("{}k", (n + 500) / 1_000);
    }
    let m = n as f64 / 1_000_000.0;
    if m < 9.995 {
        format!("{m:.2}M")
    } else if m < 99.95 {
        format!("{m:.1}M")
    } else if m < 999.5 {
        format!("{m:.0}M")
    } else {
        format!("{:.2}B", m / 1_000.0)
    }
}

/// Dollars: `$0.31`, `$4.18`, `$12.4`, `$124`.
pub fn usd(f: f64) -> String {
    let f = if f.is_finite() { f.max(0.0) } else { 0.0 };
    if f < 10.0 {
        format!("${f:.2}")
    } else if f < 100.0 {
        format!("${f:.1}")
    } else {
        format!("${f:.0}")
    }
}

/// Seconds: `42s`, `3m05s`, `1h02m`.
pub fn secs(f: f64) -> String {
    let s = if f.is_finite() { f.max(0.0).round() as u64 } else { 0 };
    if s < 60 {
        format!("{s}s")
    } else if s < 3_600 {
        format!("{}m{:02}s", s / 60, s % 60)
    } else {
        format!("{}h{:02}m", s / 3_600, (s % 3_600) / 60)
    }
}

/// Milliseconds as `3h12m` or `14m` (`<1m` under a minute).
pub fn duration_ms(ms: u64) -> String {
    let m = ms / 60_000;
    if m >= 60 {
        format!("{}h{:02}m", m / 60, m % 60)
    } else if m == 0 {
        "<1m".to_string()
    } else {
        format!("{m}m")
    }
}

/// Claude pane header right text: `opus 5.5 · session 3h12m`. Unknown parts are omitted.
pub fn session_header(model: Option<&str>, duration_ms_: Option<u64>) -> String {
    let mut parts = Vec::new();
    if let Some(m) = model.map(str::trim).filter(|m| !m.is_empty()) {
        parts.push(m.to_lowercase());
    }
    if let Some(d) = duration_ms_ {
        parts.push(format!("session {}", duration_ms(d)));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_formats() {
        assert_eq!(tokens(0), "0");
        assert_eq!(tokens(950), "950");
        assert_eq!(tokens(18_200), "18.2k");
        assert_eq!(tokens(124_000), "124k");
        assert_eq!(tokens(99_960), "100k");
        assert_eq!(tokens(1_920_000), "1.92M");
        assert_eq!(tokens(86_000), "86k");
        assert_eq!(tokens(26_000), "26k");
        assert_eq!(tokens(12_300_000), "12.3M");
    }

    #[test]
    fn money_and_time() {
        assert_eq!(usd(4.18), "$4.18");
        assert_eq!(usd(0.31), "$0.31");
        assert_eq!(usd(12.43), "$12.4");
        assert_eq!(usd(124.6), "$125");
        assert_eq!(secs(42.2), "42s");
        assert_eq!(secs(185.0), "3m05s");
        assert_eq!(secs(3_720.0), "1h02m");
        assert_eq!(duration_ms(3 * 3_600_000 + 12 * 60_000), "3h12m");
        assert_eq!(duration_ms(14 * 60_000), "14m");
        assert_eq!(duration_ms(5_000), "<1m");
    }

    #[test]
    fn header_parts() {
        assert_eq!(session_header(Some("Opus 5.5"), Some(11_520_000)), "opus 5.5 · session 3h12m");
        assert_eq!(session_header(Some("opus"), None), "opus");
        assert_eq!(session_header(None, Some(60_000)), "session 1m");
        assert_eq!(session_header(None, None), "");
    }
}
