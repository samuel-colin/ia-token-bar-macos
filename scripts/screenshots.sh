#!/usr/bin/env bash
# Génère des captures d'écran anonymisées du popover dans docs/screenshots/.
# Les données sont entièrement fictives : aucune lecture de ~/.claude.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/docs/screenshots"
CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$OUT"

# Données de démonstration injectées à la place de l'IPC Rust.
cat > "$TMP/demo.js" <<'JS'
(() => {
  const p = new URLSearchParams(location.search);
  const iso = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  const series = [0.8, 1.4, 0, 0, 2.1, 1.7, 2.6, 1.2, 3.1, 0, 0.4, 2.4, 1.9, 1.3].map((v) => Math.round(v * 1e6));
  const by_day = {};
  const today = new Date();
  series.forEach((v, i) => { const d = new Date(today); d.setDate(today.getDate() - (13 - i)); by_day[iso(d)] = v; });
  const last7 = series.slice(7).reduce((a, b) => a + b, 0);
  const updated = new Date(); updated.setHours(14, 32, 0, 0);
  const snapshot = {
    updated: updated.toISOString(),
    claude: {
      plan: 'Max',
      live: 'Ok',
      limits: [
        { label: 'Session (5 h)', used_pct: 38, reset: '7pm (Europe/Paris)' },
        { label: 'Semaine · tous modèles', used_pct: 64, reset: 'Dec 1 at 9am (Europe/Paris)' },
        { label: 'Semaine · Opus', used_pct: 87, reset: 'Dec 1 at 9am (Europe/Paris)' },
      ],
      usage: {
        installed: true, by_day,
        by_model: [['claude-opus-4-5', 11.8e6], ['claude-sonnet-4-5', 5.9e6], ['claude-haiku-4-5', 1.1e6]],
        today: series[13], last7, messages_today: 86, sessions_today: 5,
      },
    },
  };
  window.ipc = { postMessage: (m) => {
    if (m === 'ready') window.render({ snapshot, settings: { bar_display: 'session', live_claude: true, interval_min: 5 }, refreshing: false });
    if (m.startsWith('height:')) document.title = 'H=' + m.slice(7);
  } };
  const w = p.get('w'), h = p.get('h');
  if (w) document.head.insertAdjacentHTML('beforeend', `<style>html{width:${w}px;height:${h}px;margin:0 auto}#app{height:100%}*{animation:none!important;transition:none!important}</style>`);
  addEventListener('load', () => {
    if (p.get('view') === 'settings') document.querySelector('#btn-settings').click();
    const hover = p.get('hover');
    if (hover) {
      const col = document.querySelector(`.col[data-i="${hover}"]`);
      col.style.background = 'var(--track)';
      col.dispatchEvent(new Event('mouseenter'));
    }
  });
})();
JS

# La page reçoit le stub avant son propre script.
sed 's#<script>#<script src="demo.js"></script>\n<script>#' "$ROOT/src/ui/index.html" > "$TMP/index.html"

W=360
shot() { # nom, paramètres
  local name="$1" query="$2" h
  # 1er passage : hauteur demandée par la page (même calcul que le popover natif).
  h=$("$CHROME" --headless --disable-gpu --window-size=800,1200 --virtual-time-budget=2000 \
      --dump-dom "file://$TMP/index.html?w=$W&h=1000&$query" 2>/dev/null | sed -n 's/.*<title>H=\([0-9]*\)<\/title>.*/\1/p')
  h=${h:-560}
  "$CHROME" --headless --disable-gpu --hide-scrollbars --force-device-scale-factor=2 \
      --default-background-color=00000000 --window-size=800,$h --virtual-time-budget=2000 \
      --screenshot="$OUT/$name.png" "file://$TMP/index.html?w=$W&h=$h&$query" >/dev/null 2>&1
  # Recadrage centré sur le popover (centré horizontalement par le CSS ci-dessus).
  sips --cropToHeightWidth $((h * 2)) $((W * 2)) "$OUT/$name.png" >/dev/null
  echo "$OUT/$name.png (${W}×$h)"
}

shot popover ""
shot settings "view=settings"
