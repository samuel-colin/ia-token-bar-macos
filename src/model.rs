use chrono::{DateTime, Local, NaiveDate};
use serde::Serialize;
use std::collections::BTreeMap;

/// Nombre de jours d'historique conservés (graphique d'activité, modèles).
pub const HISTORY_DAYS: i64 = 14;

/// Une fenêtre de limite (session 5 h, semaine…).
#[derive(Clone, Debug, Serialize)]
pub struct Limit {
    pub label: String,
    pub used_pct: f64,
    pub reset: String,
}

/// État de la récupération des limites « en direct ».
#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum LiveState {
    Pending,
    Ok,
    SignedOut,
    CliMissing,
    Unavailable,
    Disabled,
}

/// Consommation locale reconstruite depuis les fichiers de l'outil.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Usage {
    /// L'outil semble installé (son dossier de données existe).
    pub installed: bool,
    /// Jour -> tokens (hors lectures de cache).
    pub by_day: BTreeMap<NaiveDate, u64>,
    /// Modèle -> tokens sur la période d'historique, trié décroissant.
    pub by_model: Vec<(String, u64)>,
    pub today: u64,
    pub last7: u64,
    pub messages_today: usize,
    pub sessions_today: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Provider {
    pub usage: Usage,
    pub limits: Vec<Limit>,
    pub live: LiveState,
    pub plan: Option<String>,
}

impl Provider {
    pub fn new(usage: Usage) -> Self {
        Self { usage, limits: Vec::new(), live: LiveState::Pending, plan: None }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub claude: Provider,
    pub updated: DateTime<Local>,
}


/// Calcule today / 7 jours à partir de `by_day`.
pub fn finalize(usage: &mut Usage, models: BTreeMap<String, u64>) {
    let today = Local::now().date_naive();
    let week_start = today - chrono::Duration::days(6);
    usage.today = usage.by_day.get(&today).copied().unwrap_or(0);
    usage.last7 = usage.by_day.range(week_start..).map(|(_, v)| *v).sum();
    let mut by_model: Vec<(String, u64)> = models.into_iter().filter(|(_, v)| *v > 0).collect();
    by_model.sort_by(|a, b| b.1.cmp(&a.1));
    usage.by_model = by_model;
}

pub fn history_start() -> NaiveDate {
    Local::now().date_naive() - chrono::Duration::days(HISTORY_DAYS - 1)
}
