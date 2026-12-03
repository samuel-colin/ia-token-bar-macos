//! Claude Code : historique depuis `~/.claude/projects/**/*.jsonl` et limites
//! en direct via `claude -p /usage`.

use crate::model::{finalize, history_start, Limit, LiveState, Provider, Usage};
use crate::util::{find_binary, home, local_day, read_new_lines, run_with_timeout};
use chrono::NaiveDate;
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};
use walkdir::WalkDir;

#[derive(Clone)]
struct Entry {
    day: NaiveDate,
    uuid: Option<String>,
    session: Option<String>,
    /// (message id, modèle, tokens hors lectures de cache)
    usage: Option<(Option<String>, String, u64)>,
}

struct FileState {
    offset: u64,
    start: NaiveDate,
    entries: Vec<Entry>,
}

/// Parcourt les transcripts de façon incrémentale : seuls les octets ajoutés
/// depuis le dernier passage sont relus (les fichiers sont en append-only).
pub struct ClaudeScanner {
    root: PathBuf,
    files: HashMap<PathBuf, FileState>,
}

impl ClaudeScanner {
    pub fn new() -> Self {
        Self { root: home().join(".claude/projects"), files: HashMap::new() }
    }

    pub fn scan(&mut self) -> Provider {
        let start = history_start();
        let cutoff = SystemTime::now() - Duration::from_secs(60 * 60 * 24 * (crate::model::HISTORY_DAYS as u64 + 1));
        let mut usage = Usage { installed: home().join(".claude").exists(), ..Default::default() };

        let mut visited = HashSet::new();
        for entry in WalkDir::new(&self.root).into_iter().filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if meta.modified().map(|m| m < cutoff).unwrap_or(true) {
                continue;
            }
            visited.insert(path.to_path_buf());
            self.update_file(path, meta.len(), start);
        }
        self.files.retain(|p, _| visited.contains(p));

        // Agrégation avec déduplication : les sessions reprises/forkées
        // recopient les entrées (même uuid) et une réponse streamée peut
        // apparaître sur plusieurs lignes (même message id).
        let mut seen_lines = HashSet::new();
        let mut seen_msgs = HashSet::new();
        let mut models: BTreeMap<String, u64> = BTreeMap::new();
        let mut sessions_today = HashSet::new();
        let today = chrono::Local::now().date_naive();

        for state in self.files.values() {
            for e in &state.entries {
                if e.day < start {
                    continue;
                }
                if let Some(u) = &e.uuid {
                    if !seen_lines.insert(u.clone()) {
                        continue;
                    }
                }
                if e.day == today {
                    usage.messages_today += 1;
                    if let Some(s) = &e.session {
                        sessions_today.insert(s.clone());
                    }
                }
                let Some((msg_id, model, tokens)) = &e.usage else { continue };
                if let Some(id) = msg_id {
                    if !seen_msgs.insert(id.clone()) {
                        continue;
                    }
                }
                *usage.by_day.entry(e.day).or_default() += tokens;
                *models.entry(model.clone()).or_default() += tokens;
            }
        }
        usage.sessions_today = sessions_today.len();
        finalize(&mut usage, models);
        Provider::new(usage)
    }

    fn update_file(&mut self, path: &Path, len: u64, start: NaiveDate) {
        let state = self.files.entry(path.to_path_buf()).or_insert(FileState { offset: 0, start, entries: vec![] });
        // Changement de jour ou fichier réécrit : on repart de zéro.
        if state.start != start || len < state.offset {
            *state = FileState { offset: 0, start, entries: vec![] };
        }
        if len == state.offset {
            return;
        }
        let Some((text, new_offset)) = read_new_lines(path, state.offset) else { return };
        state.offset = new_offset;
        for line in text.lines() {
            if let Some(e) = parse_line(line, start) {
                state.entries.push(e);
            }
        }
    }
}

fn parse_line(line: &str, start: NaiveDate) -> Option<Entry> {
    if !line.contains("\"timestamp\"") {
        return None;
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let kind = v.get("type")?.as_str()?;
    if kind != "user" && kind != "assistant" {
        return None;
    }
    if v.get("isMeta").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let day = local_day(v.get("timestamp")?.as_str()?)?;
    if day < start {
        return None;
    }
    let sidechain = v.get("isSidechain").and_then(Value::as_bool) == Some(true);
    let session = if sidechain { None } else { v.get("sessionId").and_then(Value::as_str).map(String::from) };

    let mut usage = None;
    if kind == "assistant" {
        if let Some(msg) = v.get("message") {
            let model = msg.get("model").and_then(Value::as_str).unwrap_or("");
            if let (Some(u), false) = (msg.get("usage"), model.is_empty() || model == "<synthetic>") {
                let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
                // Même définition que stats-cache.json : les lectures de cache
                // sont exclues (elles rejouent tout le contexte à chaque tour).
                let tokens = n("input_tokens") + n("output_tokens") + n("cache_creation_input_tokens");
                let id = msg.get("id").and_then(Value::as_str).map(String::from);
                usage = Some((id, model.to_string(), tokens));
            }
        }
    }
    Some(Entry { day, uuid: v.get("uuid").and_then(Value::as_str).map(String::from), session, usage })
}

// ---------------------------------------------------------------------------
// Limites en direct
// ---------------------------------------------------------------------------

pub fn fetch_live() -> (Vec<Limit>, LiveState) {
    let Some(bin) = find_binary("claude") else { return (vec![], LiveState::CliMissing) };
    let args = ["-p", "/usage", "--output-format", "json", "--tools", "", "--no-session-persistence"];
    let Some(out) = run_with_timeout(&bin, &args, Duration::from_secs(30)) else {
        return (vec![], LiveState::Unavailable);
    };

    // Avec --output-format json, le rapport est dans "result".
    let report = serde_json::from_str::<Value>(&out.stdout)
        .ok()
        .and_then(|j| j.get("result").and_then(Value::as_str).map(String::from))
        .unwrap_or_else(|| out.stdout.clone());

    if out.status == Some(0) {
        let limits = parse_usage_text(&report);
        if !limits.is_empty() {
            return (limits, LiveState::Ok);
        }
    }
    if is_auth_failure(&format!("{}\n{}", out.stdout, out.stderr)) || !is_logged_in(&bin) {
        (vec![], LiveState::SignedOut)
    } else {
        (vec![], LiveState::Unavailable)
    }
}

fn is_auth_failure(text: &str) -> bool {
    let t = text.to_lowercase();
    ["/login", "not logged in", "token has expired", "token expired", "invalid api key", "authentication_error", "unauthorized"]
        .iter()
        .any(|m| t.contains(m))
}

fn is_logged_in(bin: &Path) -> bool {
    run_with_timeout(bin, &["auth", "status", "--json"], Duration::from_secs(5))
        .and_then(|o| serde_json::from_str::<Value>(&o.stdout).ok())
        .and_then(|j| j.get("loggedIn").and_then(Value::as_bool))
        .unwrap_or(true) // inconnu : on ne prétend pas que l'utilisateur est déconnecté
}

pub fn parse_usage_text(text: &str) -> Vec<Limit> {
    static PCT: OnceLock<Regex> = OnceLock::new();
    static WEEK: OnceLock<Regex> = OnceLock::new();
    let pct_re = PCT.get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?)\s*%").unwrap());
    static RESET: OnceLock<Regex> = OnceLock::new();
    let week_re = WEEK.get_or_init(|| Regex::new(r"(?i)current week \(([^)]+)\)").unwrap());
    let reset_re = RESET.get_or_init(|| Regex::new(r"(?i)resets\s+(.+)$").unwrap());

    let mut limits = Vec::new();
    for line in text.lines().map(str::trim) {
        let Some(pct) = pct_re.captures(line).and_then(|c| c[1].parse::<f64>().ok()) else { continue };
        let reset = reset_re.captures(line).map(|c| c[1].trim().to_string()).unwrap_or_default();
        let lower = line.to_lowercase();
        let label = if lower.contains("current session") {
            crate::menu::SESSION_LABEL.to_string()
        } else if let Some(c) = week_re.captures(line) {
            let l = c[1].trim();
            if l.eq_ignore_ascii_case("all models") {
                crate::menu::WEEK_LABEL.to_string()
            } else {
                format!("Semaine ({l})")
            }
        } else if lower.starts_with("current week") {
            crate::menu::WEEK_FALLBACK_LABEL.to_string()
        } else {
            continue;
        };
        limits.push(Limit { label, used_pct: pct, reset });
    }
    limits
}

/// Ouvre le terminal par défaut avec `claude auth login` (fichier .command,
/// pas besoin d'autorisation Automation).
pub fn open_login() {
    let Some(bin) = find_binary("claude") else { return };
    let dir = std::env::temp_dir().join("tokenbar");
    let _ = std::fs::create_dir_all(&dir);
    let script = dir.join("claude-login.command");
    let quoted = format!("'{}'", bin.display().to_string().replace('\'', "'\\''"));
    let body = format!(
        "#!/bin/zsh\nclear\necho \"Connexion à Claude Code…\"\necho\n{quoted} auth login\necho\necho \"Terminé. TokenBar prendra la nouvelle session en compte au prochain rafraîchissement.\"\n"
    );
    if std::fs::write(&script, body).is_ok() {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700));
        let _ = std::process::Command::new("open").arg(&script).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usage_report() {
        let text = "Current session: 42% used · resets 5pm (Europe/Paris)\n\
                    Current week (all models): 13% used · resets Nov 28\n\
                    Current week (Opus): 7.5% used · resets Nov 28";
        let l = parse_usage_text(text);
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].label, "Session (5 h)");
        assert_eq!(l[0].used_pct, 42.0);
        assert_eq!(l[0].reset, "5pm (Europe/Paris)");
        assert_eq!(l[1].label, "Semaine (tous modèles)");
        assert_eq!(l[2].label, "Semaine (Opus)");
        assert_eq!(l[2].used_pct, 7.5);
    }

    #[test]
    fn parses_assistant_line() {
        let line = r#"{"type":"assistant","timestamp":"2099-01-01T10:00:00Z","uuid":"u1","sessionId":"s1","message":{"id":"m1","model":"claude-opus","usage":{"input_tokens":10,"output_tokens":5,"cache_creation_input_tokens":100,"cache_read_input_tokens":9999}}}"#;
        let e = parse_line(line, NaiveDate::from_ymd_opt(2000, 1, 1).unwrap()).unwrap();
        let (id, model, tokens) = e.usage.unwrap();
        assert_eq!(id.as_deref(), Some("m1"));
        assert_eq!(model, "claude-opus");
        assert_eq!(tokens, 115);
    }
}
