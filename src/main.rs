//! TokenBar (Rust) — app de barre de menus macOS qui suit localement la
//! consommation de tokens et les limites de Claude Code.
//! Aucune télémétrie, aucune synchronisation : tout est lu sur le Mac.

mod claude;
mod menu;
mod model;
mod settings;
mod statusitem;
mod util;

use chrono::Local;
use model::{LiveState, Snapshot};
use settings::Settings;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tao::window::{Window, WindowBuilder};
use statusitem::{Anchor, StatusItem};
use wry::{WebView, WebViewBuilder};

/// Largeur du popover (points).
const POPOVER_WIDTH: f64 = 360.0;
/// Hauteur maximale du popover, réduite si l'écran est plus petit.
const POPOVER_MAX_HEIGHT: f64 = 1000.0;
/// Marge réservée à la barre de menus et au bas de l'écran.
const SCREEN_MARGIN: f64 = 60.0;

enum UserEvent {
    Click(Anchor),
    Ipc(String),
    Refreshing,
    Data(Box<Snapshot>),
}

enum Cmd {
    Refresh,
    Settings(Settings),
}

/// Thread de collecte : lit les données locales, puis les limites en direct
/// (plus lentes), et renvoie chaque instantané à la boucle principale.
fn spawn_worker(proxy: EventLoopProxy<UserEvent>, mut settings: Settings) -> Sender<Cmd> {
    let (tx, rx) = mpsc::channel::<Cmd>();
    std::thread::spawn(move || {
        let mut claude = claude::ClaudeScanner::new();
        let mut last_live: Option<(Vec<model::Limit>, LiveState)> = None;

        loop {
            let _ = proxy.send_event(UserEvent::Refreshing);
            let mut snap = Snapshot { claude: claude.scan(), updated: Local::now() };

            if !settings.live_claude {
                snap.claude.live = LiveState::Disabled;
            } else if let Some((limits, state)) = &last_live {
                snap.claude.limits = limits.clone();
                snap.claude.live = state.clone();
            }
            // Premier envoi immédiat avec les données locales.
            let _ = proxy.send_event(UserEvent::Data(Box::new(snap.clone())));

            if settings.live_claude {
                let (limits, state) = claude::fetch_live();
                // Erreur passagère : on garde la dernière lecture valide.
                let keep_previous = state == LiveState::Unavailable
                    && last_live.as_ref().map(|(l, _)| !l.is_empty()).unwrap_or(false);
                if !keep_previous {
                    last_live = Some((limits, state));
                }
                if let Some((l, s)) = &last_live {
                    snap.claude.limits = l.clone();
                    snap.claude.live = s.clone();
                }
                snap.updated = Local::now();
                let _ = proxy.send_event(UserEvent::Data(Box::new(snap)));
            }

            // Attente du prochain cycle ou d'une commande.
            let deadline = Instant::now() + Duration::from_secs(settings.interval_min.max(1) * 60);
            loop {
                match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(Cmd::Refresh) | Err(RecvTimeoutError::Timeout) => break,
                    Ok(Cmd::Settings(s)) => {
                        let live_changed = s.live_claude != settings.live_claude;
                        settings = s;
                        if live_changed {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    });
    tx
}

/// `tokenbar --dump` : affiche l'instantané dans le terminal (diagnostic).
fn dump() {
    let mut claude = claude::ClaudeScanner::new().scan();
    let (limits, state) = claude::fetch_live();
    claude.limits = limits;
    claude.live = state;
    println!("{:#?}", Snapshot { claude, updated: Local::now() });
}

/// Envoie l'état courant à l'interface web.
fn push_state(webview: &WebView, snapshot: Option<&Snapshot>, settings: &Settings, refreshing: bool) {
    let data = serde_json::json!({ "snapshot": snapshot, "settings": settings, "refreshing": refreshing });
    let _ = webview.evaluate_script(&format!("window.render && window.render({data})"));
}

/// Hauteur disponible : `POPOVER_MAX_HEIGHT`, limitée à la hauteur de l'écran courant.
fn max_popover_height(window: &Window) -> f64 {
    let screen = window
        .current_monitor()
        .map(|m| m.size().to_logical::<f64>(m.scale_factor()).height - SCREEN_MARGIN)
        .unwrap_or(POPOVER_MAX_HEIGHT);
    POPOVER_MAX_HEIGHT.min(screen).max(200.0)
}

/// Place le popover centré sous l'icône de la barre de menus.
fn show_popover(window: &Window, a: Anchor) {
    let w = window.outer_size().to_logical::<f64>(window.scale_factor()).width;
    let x = (a.x - w / 2.0).min(a.screen_right - w - 8.0).max(a.screen_left + 8.0);
    let y = a.y + 6.0;
    util::log(format!("show_popover anchor={a:?} -> ({x:.0}, {y:.0})"));
    window.set_outer_position(LogicalPosition::new(x, y));
    window.set_visible(true);
    window.set_focus();
}

fn main() {
    if std::env::args().any(|a| a == "--dump") {
        return dump();
    }
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    // Pas d'icône dans le Dock : app de barre de menus uniquement.
    event_loop.set_activation_policy(ActivationPolicy::Accessory);

    let proxy = event_loop.create_proxy();

    // Fenêtre popover : sans bordure ; le fond sombre et les coins arrondis sont dessinés en CSS.
    let window = WindowBuilder::new()
        .with_title("TokenBar")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_always_on_top(true)
        .with_transparent(true)
        .with_visible_on_all_workspaces(true)
        .with_inner_size(LogicalSize::new(POPOVER_WIDTH, 560.0))
        .build(&event_loop)
        .expect("création de la fenêtre");
    util::log("démarrage");

    let ipc_proxy = proxy.clone();
    let webview = WebViewBuilder::new()
        .with_html(include_str!("ui/index.html"))
        .with_transparent(true)
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().clone()));
        })
        .build(&window)
        .expect("création de la WebView");

    let mut settings = Settings::load();
    let worker = spawn_worker(proxy.clone(), settings.clone());

    let click_proxy = proxy.clone();
    let mut tray: Option<StatusItem> = None;
    let mut snapshot: Option<Snapshot> = None;
    let mut refreshing = true;
    let mut hidden_at = Instant::now() - Duration::from_secs(1);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        let mut dirty = false;
        match event {
            // Sur macOS, l'icône doit être créée une fois la boucle lancée.
            Event::NewEvents(StartCause::Init) => {
                let p = click_proxy.clone();
                tray = StatusItem::new("⚡", "TokenBar — consommation IA", move |a| {
                    let _ = p.send_event(UserEvent::Click(a));
                });
                util::log(format!("status item créé : {}", tray.is_some()));
            }
            Event::WindowEvent { event: WindowEvent::Focused(f), .. } if { util::log(format!("Focused({f})")); false } => {}
            Event::WindowEvent { event: WindowEvent::Focused(false), .. } => {
                window.set_visible(false);
                hidden_at = Instant::now();
            }
            Event::UserEvent(UserEvent::Click(a)) => {
                util::log(format!("clic visible={} depuis_masquage={:?}", window.is_visible(), hidden_at.elapsed()));
                if window.is_visible() {
                    window.set_visible(false);
                    hidden_at = Instant::now();
                } else if hidden_at.elapsed() > Duration::from_millis(400) {
                    // Un clic sur l'icône pendant que le popover est ouvert le
                    // ferme d'abord via la perte de focus : on ne le rouvre pas.
                    show_popover(&window, a);
                }
            }
            Event::UserEvent(UserEvent::Refreshing) => {
                refreshing = true;
                dirty = true;
            }
            Event::UserEvent(UserEvent::Data(s)) => {
                refreshing = settings.live_claude && s.claude.live == LiveState::Pending;
                snapshot = Some(*s);
                dirty = true;
            }
            Event::UserEvent(UserEvent::Ipc(msg)) => {
                if !msg.starts_with("ready") { util::log(format!("ipc {msg}")); } else { util::log("ipc ready"); }
                let (cmd, arg) = msg.split_once(':').unwrap_or((msg.as_str(), ""));
                match cmd {
                    "ready" => dirty = true,
                    "refresh" => {
                        let _ = worker.send(Cmd::Refresh);
                    }
                    "quit" => *control_flow = ControlFlow::Exit,
                    "hide" => {
                        window.set_visible(false);
                        hidden_at = Instant::now();
                    }
                    "login" => claude::open_login(),
                    "open_settings_dir" => {
                        settings.save();
                        if let Some(dir) = Settings::path().parent() {
                            let _ = std::process::Command::new("open").arg(dir).spawn();
                        }
                    }
                    "height" => {
                        if let Ok(h) = arg.parse::<f64>() {
                            window.set_inner_size(LogicalSize::new(POPOVER_WIDTH, h.clamp(200.0, max_popover_height(&window))));
                        }
                    }
                    "toggle" | "interval" | "bar" => {
                        match (cmd, arg) {
                            ("bar", v) => {
                                if let Some(v) = settings::BarDisplay::parse(v) {
                                    settings.bar_display = v;
                                }
                            }
                            ("toggle", "live_claude") => settings.live_claude = !settings.live_claude,
                            ("interval", m) => {
                                if let Ok(m) = m.parse() {
                                    settings.interval_min = m;
                                }
                            }
                            _ => {}
                        }
                        settings.save();
                        let _ = worker.send(Cmd::Settings(settings.clone()));
                        dirty = true;
                    }
                    _ => {}
                }
            }
            _ => {}
        }

        if dirty {
            push_state(&webview, snapshot.as_ref(), &settings, refreshing);
            if let Some(t) = &tray {
                t.set_title(&menu::title(snapshot.as_ref(), &settings));
            }
        }
    });
}
