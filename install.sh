#!/usr/bin/env bash
# Builds and installs into ~/.local/bin the terminal dashboard (glance) and glance-tracker, with its systemd user service.
# The service only starts if the configuration exists (after `glance-tracker init`).
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release -p glance-tracker -p glance-tui
install -Dm755 target/release/glance "$HOME/.local/bin/glance"
# Podcast clips (it also uses packaging/suoni.py, hence a link).
ln -sfn "$PWD/packaging/podcast.py" "$HOME/.local/bin/glance-podcast"
# Launcher entry.
install -Dm644 packaging/glance.desktop "$HOME/.local/share/applications/glance.desktop"
install -Dm644 packaging/glance.png "$HOME/.local/share/icons/hicolor/256x256/apps/glance.png"
install -Dm755 target/release/glance-tracker "$HOME/.local/bin/glance-tracker"
install -Dm644 packaging/glance-tracker.service "$HOME/.config/systemd/user/glance-tracker.service"
systemctl --user daemon-reload
if [ -f "${XDG_CONFIG_HOME:-$HOME/.config}/glance/tracker.toml" ]; then
    systemctl --user enable glance-tracker.service
    systemctl --user restart glance-tracker.service
    echo "glance-tracker installed and started."
else
    echo "Installed. Now run:  glance-tracker init"
    echo "then:                systemctl --user enable --now glance-tracker"
fi
