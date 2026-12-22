#!/bin/sh
# Builds the release binary and installs it for the current user. Run again to update.
# --autostart also opens the app at login, so the deadline reminders work every morning.
# --uninstall removes the app. Plans and settings are never touched.
set -eu
cd "$(dirname "$0")/.."
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin/plannerslayer"
entry="$data/applications/plannerslayer.desktop"
icon="$data/icons/hicolor/256x256/apps/plannerslayer.png"
autostart="${XDG_CONFIG_HOME:-$HOME/.config}/autostart/plannerslayer.desktop"

case "${1:-}" in
--uninstall)
    rm -f "$bin" "$entry" "$icon" "$autostart"
    echo "PLANNERSLAYER removido. Seus planos continuam em ${PLANS_DIR:-$data/daily-plan}."
    exit ;;
"" | --autostart) ;;
*) echo "uso: $0 [--autostart | --uninstall]" >&2; exit 2 ;;
esac

cargo build --release --locked -p plannerslayer
install -D -m 755 target/release/plannerslayer "$bin"
install -D -m 644 packaging/plannerslayer.png "$icon"
mkdir -p "$(dirname "$entry")"
sed "s|@BIN@|$bin|" packaging/plannerslayer.desktop > "$entry"
if [ "${1:-}" = --autostart ]; then
    install -D -m 644 "$entry" "$autostart"
fi
update-desktop-database "$(dirname "$entry")" 2>/dev/null || true
echo "Instalado em $bin"
