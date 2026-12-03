use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Valeur affichée dans la barre de menus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BarDisplay {
    /// % utilisé de la session de 5 h.
    #[default]
    Session,
    /// % utilisé de la limite hebdomadaire (tous modèles).
    Week,
    /// Tokens consommés aujourd'hui.
    Tokens,
    /// Rien : l'éclair seul.
    None,
}

impl BarDisplay {
    pub fn parse(s: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(s.to_string())).ok()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Intervalle de rafraîchissement automatique, en minutes.
    pub interval_min: u64,
    /// Valeur affichée à côté de l'éclair dans la barre de menus.
    pub bar_display: BarDisplay,
    /// Interroger `claude -p /usage` pour les limites en direct.
    pub live_claude: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { interval_min: 5, bar_display: BarDisplay::Session, live_claude: true }
    }
}

impl Settings {
    fn config_dir() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| crate::util::home().join("Library/Application Support"))
    }

    pub fn path() -> PathBuf {
        Self::config_dir().join("token-bar-macos").join("settings.json")
    }

    /// Emplacement des versions précédentes, relu tant que le nouveau fichier n'existe pas.
    fn legacy_path() -> PathBuf {
        Self::config_dir().join("TokenBar").join("settings.json")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .or_else(|_| std::fs::read_to_string(Self::legacy_path()))
            .ok()
            .and_then(|s| Self::from_json(&s))
            .unwrap_or_default()
    }

    /// Lit les réglages, en reprenant l'ancien booléen `show_in_bar` s'il est seul présent.
    fn from_json(json: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(json).ok()?;
        let mut settings: Self = serde_json::from_value(value.clone()).ok()?;
        if value.get("bar_display").is_none() && value.get("show_in_bar") == Some(&serde_json::Value::Bool(false)) {
            settings.bar_display = BarDisplay::None;
        }
        Some(settings)
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_show_in_bar() {
        assert_eq!(Settings::from_json(r#"{"show_in_bar":false}"#).unwrap().bar_display, BarDisplay::None);
        assert_eq!(Settings::from_json(r#"{"show_in_bar":true}"#).unwrap().bar_display, BarDisplay::Session);
        assert_eq!(Settings::from_json(r#"{"bar_display":"tokens"}"#).unwrap().bar_display, BarDisplay::Tokens);
    }

    #[test]
    fn parses_bar_display() {
        assert_eq!(BarDisplay::parse("week"), Some(BarDisplay::Week));
        assert_eq!(BarDisplay::parse("none"), Some(BarDisplay::None));
        assert_eq!(BarDisplay::parse("bogus"), None);
    }
}
