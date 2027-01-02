#!/usr/bin/env bash
# Takes the screenshots in docs/screenshots/ (README and user guide) from the
# real app in a virtual X display. Needs xvfb, xdotool and imagemagick, and a
# release build: cargo build --release -p kloggr-app
#
#   scripts/screenshots.sh [path/to/kloggr]
#
# The log comes from scripts/screenshots/sample-log.py (fixed seed) and the
# colours from kloggr's built-in "Log levels" highlighter set, so a new run
# gives the same pictures unless the interface changed. Check them before
# committing: the clicks use fixed positions in a 1200x760 window.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
bin=${1:-$root/target/release/kloggr}
out=$root/docs/screenshots
work=$(mktemp -d)
display=:${KLOGGR_SHOT_DISPLAY:-97}
trap 'kill $(jobs -p) 2>/dev/null || true; rm -rf "$work"' EXIT

mkdir -p "$out"
python3 "$root/scripts/screenshots/sample-log.py" "$work/orders.log" 20000

Xvfb "$display" -screen 0 1200x760x24 >/dev/null 2>&1 &
sleep 1
export DISPLAY=$display

# Starts kloggr on the sample log with a fresh configuration; $1 is the style.
start() {
    pkill -x kloggr 2>/dev/null || true
    sleep 0.5
    rm -rf "$work/cfg"
    mkdir -p "$work/cfg"
    python3 "$root/scripts/screenshots/highlighters.py" \
        "$root/crates/kloggr-core/src/highlight/builtin/log-levels.toml" "$work/cfg"
    cat > "$work/cfg/settings.toml" <<EOF
[view]
style = "$1"

[shortcuts]
"mainwindow.highlighters" = ["ctrl-alt-h"]
"mainwindow.table_formats" = ["ctrl-alt-f"]
EOF
    touch "$work/orders.log"
    env -u WAYLAND_DISPLAY KLOGGR_CONFIG_DIR="$work/cfg" "$bin" "$work/orders.log" \
        >"$work/kloggr.log" 2>&1 &
    for _ in $(seq 50); do
        xdotool search --name kloggr >/dev/null 2>&1 && break
        sleep 0.2
    done
    sleep 2
    xdotool windowfocus "$(xdotool search --name kloggr | head -1)"
}

# Types a search in the search bar and runs it.
search() {
    xdotool key ctrl+s
    sleep 0.3
    xdotool key ctrl+a
    xdotool type --delay 20 "$1"
    xdotool key Return
    sleep 2
}

# Saves the window (or the part $2, WxH+X+Y) as docs/screenshots/$1, with a
# 256-colour palette: a quarter of the size, and no visible difference for
# text on flat colours. The app embeds these files for Help > Documentation.
shot() {
    xdotool mousemove 1199 759
    sleep 0.5
    import -window root ${2:+-crop "$2"} "$work/shot.png"
    convert "$work/shot.png" +repage -dither None -colors 256 "PNG8:$out/$1"
    echo "wrote docs/screenshots/$1"
}

# The main window: a search, its results in the filtered view, and the main
# view at the clicked result (the second row, an ERROR line with a stack trace).
start light
search 'ERROR|WARN'
xdotool mousemove 600 530 click 1
sleep 1
shot main-window.png

# Quick find in the main view, with its count.
xdotool mousemove 600 200 click 1
xdotool key ctrl+f
sleep 0.3
xdotool type --delay 20 timeout
xdotool key Return
sleep 1.5
shot quick-find.png
xdotool key Escape

# The highlighters dialog.
xdotool mousemove 600 200 click 1
xdotool key ctrl+alt+h
sleep 1.5
shot highlighters.png 900x580+152+76
xdotool key Escape

# Table mode (#53): the sample log split into columns, filtered by the
# last search (ERROR|WARN), around a stack trace, with quick find's matches
# highlighted in the cells; then the Table Formats dialog on its format.
xdotool mousemove 600 200 click 1
xdotool key ctrl+shift+t
sleep 1.5
xdotool key ctrl+l
sleep 0.5
xdotool type 960
xdotool key Return
sleep 1
xdotool key ctrl+f
sleep 0.5
xdotool key ctrl+a
xdotool type --delay 20 timeout
xdotool key Return
sleep 1
shot table-mode.png
xdotool key ctrl+alt+f
sleep 1.5
shot table-formats.png
xdotool key Escape
xdotool key ctrl+shift+t
sleep 1

# The dark style, with a boolean search.
start dark
xdotool key alt+7
search '"PaymentClient" and not "authorized"'
xdotool mousemove 600 530 click 1
sleep 1
shot dark-style.png

pkill -x kloggr || true
