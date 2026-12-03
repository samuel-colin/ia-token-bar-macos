//! Titre affiché dans la barre de menus.

use crate::model::Snapshot;
use crate::settings::{BarDisplay, Settings};

/// Libellé de la limite de session Claude (fenêtre glissante de 5 h).
pub const SESSION_LABEL: &str = "Session (5 h)";
/// Libellé de la limite hebdomadaire tous modèles.
pub const WEEK_LABEL: &str = "Semaine (tous modèles)";
/// Libellé hebdomadaire quand `/usage` ne précise pas les modèles.
pub const WEEK_FALLBACK_LABEL: &str = "Semaine";

/// Titre selon `settings.bar_display` : « ⚡ 18 % » (session ou semaine),
/// « ⚡ 1.2M » (tokens du jour) ou « ⚡ » seul. Juste « ⚡ » aussi tant que
/// la valeur n'est pas connue (lecture en cours, CLI absente, déconnecté…).
pub fn title(snapshot: Option<&Snapshot>, settings: &Settings) -> String {
    let value = snapshot.and_then(|s| {
        let pct = |labels: &[&str]| {
            labels
                .iter()
                .find_map(|lbl| s.claude.limits.iter().find(|l| l.label == *lbl))
                .map(|l| format!("{:.0} %", l.used_pct))
        };
        match settings.bar_display {
            BarDisplay::Session => pct(&[SESSION_LABEL]),
            BarDisplay::Week => pct(&[WEEK_LABEL, WEEK_FALLBACK_LABEL]),
            BarDisplay::Tokens => Some(format_tokens(s.claude.usage.today)),
            BarDisplay::None => None,
        }
    });
    match value {
        Some(v) => format!("⚡ {v}"),
        None => "⚡".to_string(),
    }
}

/// 1234 -> « 1.2K », 1_500_000 -> « 1.5M » (même format que le popover).
pub fn format_tokens(n: u64) -> String {
    let one = |v: f64| {
        let s = if v >= 100.0 { format!("{v:.0}") } else { format!("{v:.1}") };
        s.strip_suffix(".0").map(str::to_string).unwrap_or(s)
    };
    let n_f = n as f64;
    if n >= 1_000_000_000 {
        format!("{}B", one(n_f / 1e9))
    } else if n >= 1_000_000 {
        format!("{}M", one(n_f / 1e6))
    } else if n >= 1_000 {
        format!("{}K", one(n_f / 1e3))
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Limit, Provider, Usage};

    fn snapshot(limits: Vec<Limit>, today: u64) -> Snapshot {
        let mut claude = Provider::new(Usage { today, ..Usage::default() });
        claude.limits = limits;
        Snapshot { claude, updated: chrono::Local::now() }
    }

    fn limit(label: &str, pct: f64) -> Limit {
        Limit { label: label.into(), used_pct: pct, reset: String::new() }
    }

    fn with(display: BarDisplay) -> Settings {
        Settings { bar_display: display, ..Settings::default() }
    }

    #[test]
    fn shows_session_percentage() {
        let s = snapshot(vec![limit(WEEK_LABEL, 6.0), limit(SESSION_LABEL, 18.4)], 0);
        assert_eq!(title(Some(&s), &Settings::default()), "⚡ 18 %");
    }

    #[test]
    fn shows_week_percentage() {
        let s = snapshot(vec![limit(SESSION_LABEL, 18.4), limit("Semaine (Opus)", 40.0), limit(WEEK_LABEL, 6.2)], 0);
        assert_eq!(title(Some(&s), &with(BarDisplay::Week)), "⚡ 6 %");
        let s = snapshot(vec![limit(WEEK_FALLBACK_LABEL, 33.0)], 0);
        assert_eq!(title(Some(&s), &with(BarDisplay::Week)), "⚡ 33 %");
    }

    #[test]
    fn shows_tokens_without_live_limits() {
        let s = snapshot(vec![], 1_234_567);
        assert_eq!(title(Some(&s), &with(BarDisplay::Tokens)), "⚡ 1.2M");
    }

    #[test]
    fn falls_back_without_value_or_when_hidden() {
        assert_eq!(title(Some(&snapshot(vec![], 0)), &Settings::default()), "⚡");
        assert_eq!(title(None, &with(BarDisplay::Tokens)), "⚡");
        let s = snapshot(vec![limit(SESSION_LABEL, 50.0)], 1000);
        assert_eq!(title(Some(&s), &with(BarDisplay::None)), "⚡");
    }

    #[test]
    fn formats_tokens() {
        assert_eq!(format_tokens(999), "999");
        assert_eq!(format_tokens(1_000), "1K");
        assert_eq!(format_tokens(12_345), "12.3K");
        assert_eq!(format_tokens(150_000_000), "150M");
        assert_eq!(format_tokens(2_000_000_000), "2B");
    }
}
