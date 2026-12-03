# IA TokenBar pour Claude Code sur MacOS

![Version](https://img.shields.io/badge/version-1.0-informational) ![Réalisé avec IA](https://img.shields.io/badge/R%C3%A9alis%C3%A9%20avec-IA-D97757?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0id2hpdGUiPjxwYXRoIGQ9Ik0xMCAybDEuOSA1LjZMMTcuNSA5LjVsLTUuNiAxLjlMMTAgMTdsLTEuOS01LjZMMi41IDkuNWw1LjYtMS45eiIvPjxwYXRoIGQ9Ik0xOC41IDEzbC45NSAyLjU1TDIyIDE2LjVsLTIuNTUuOTVMMTguNSAyMGwtLjk1LTIuNTVMMTUgMTYuNWwyLjU1LS45NXoiLz48L3N2Zz4=) 

App de barre de menus macOS, écrite en Rust, qui suit **localement** la consommation
de tokens et les limites de **Claude Code**.

Aucune télémétrie, aucun appel réseau propre à l'app : tout est lu sur le Mac.

## Interface

Un clic sur ⚡ ouvre un **popover**  (WebView, thème sombre opaque) :
total du jour, carte Claude Code avec jauges de limites colorées, histogramme 14 jours
interactif (survol = détail du jour), top des modèles et panneau Réglages.
Raccourcis dans le popover : ⌘R, ⌘, , Échap, ⌘Q.

<p align="center">
  <img src="docs/screenshots/popover.png" alt="Popover TokenBar : total du jour, limites Claude Code, activité 14 jours et modèles" width="300">
  &nbsp;&nbsp;
  <img src="docs/screenshots/settings.png" alt="Panneau Réglages de TokenBar" width="300">
</p>

## Ce qu'elle affiche

- **Barre de menus** : valeur au choix à côté de ⚡ — `⚡ 18 %` (session de 5 h, par défaut), `⚡ 6 %` (semaine, tous modèles),
  `⚡ 1.2M` (tokens du jour) ou `⚡` seul. Les pourcentages nécessitent les limites en direct ; `⚡` seul tant qu'ils sont inconnus.
- **Claude Code**
  - limites en direct (session 5 h, semaine, semaine par modèle) via `claude -p /usage` ;
  - tokens du jour / 7 jours, messages et sessions du jour, reconstruits depuis
    `~/.claude/projects/**/*.jsonl` (lecture incrémentale, dédoublonnage des sessions reprises) ;
  - bouton *Se connecter à Claude Code…* si la session a expiré.
- **Activité 14 jours** : histogramme jour par jour.
- **Modèles** : répartition des tokens par modèle sur 14 jours.
- **Réglages** : intervalle (1/5/10/30 min), valeur affichée dans la barre (Session 5 h / Semaine / Tokens / Rien), limites Claude en direct.
  Enregistrés dans `~/Library/Application Support/token-bar-macos/settings.json`.

Les tokens comptés excluent les lectures de cache (même convention que `stats-cache.json`
de Claude Code), sinon elles écraseraient tout le reste.

## Environnement Technique

| Élément | Version | Usage |
|---|---|---|
| Rust (édition 2021) | testé avec 1.100.0 | Langage de l'app |
| macOS | 12.0 minimum (`LSMinimumSystemVersion`), compatible 26+ | Plateforme cible |

Versions des crates telles que résolues dans `Cargo.lock`.

## Compiler

Prérequis : Rust (`brew install rust` ou [rustup](https://rustup.rs)) et les Xcode Command Line Tools.

```bash
cargo test
cargo run              # lancement direct, pour développer
./build_app.sh         # produit build/TokenBar.app
open build/TokenBar.app
```

Pour un lancement automatique : Réglages Système → Général → Ouverture → ajouter `TokenBar.app`.

## Architecture

| Fichier | Rôle |
|---|---|
| `src/main.rs` | Boucle `tao`, popover `wry`, IPC, thread de collecte |
| `src/statusitem.rs` | Icône ⚡ native (`NSStatusItem` + cible/action, compatible macOS 26+) |
| `src/claude.rs` | Scan des transcripts Claude Code + `claude -p /usage` |
| `src/ui/index.html` | Interface du popover (HTML/CSS/JS, embarquée dans le binaire) |
| `src/menu.rs` | Titre de la barre de menus |
| `src/model.rs` | Types partagés (instantané, limites, usage) |
| `src/settings.rs` | Réglages persistants |
| `src/util.rs` | Formatage, lancement de CLI avec délai, lecture incrémentale |
| `scripts/screenshots.sh` | Captures du popover avec données fictives (Chrome headless) |
| `assets/icon.svg` · `assets/TokenBar.icns` | Icône de l'app (source SVG et `.icns` copié par `build_app.sh`) |
| `scripts/icon.sh` | Régénère `assets/TokenBar.icns` depuis `assets/icon.svg` (Chrome headless + `iconutil`) |

## Diagnostic

Un journal est écrit dans `~/Library/Logs/TokenBar.log`. `tokenbar --dump` affiche l'instantané dans le terminal.