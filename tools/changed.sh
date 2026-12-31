#!/usr/bin/env bash
# Which parts of `tools/smoke.ps1`, and which of the other checks, the changes since a commit call for.
#   tools/changed.sh COMMIT     prints for example: panels,tray,icons
# What is not listed here calls for everything.
set -euo pipefail
since=$1

parts=()
want() { parts+=("$@"); }

# The parts of the test itself that were edited.
edited() {
    git diff -U0 "$since" HEAD -- tools/smoke.ps1 | sed -nE 's/^@@ [^+]*\+([0-9]+)(,([0-9]+))? @@.*/\1 \3/p' |
        while read -r from n; do
            awk -v from="$from" -v to="$((from + ${n:-1}))" '
                { sub(/\r$/, "") }
                match($0, /^if \(Want \047[a-z]+/) { part = substr($0, 11, RLENGTH - 10) }
                NR >= from && NR < to && $0 != "" { print part == "" ? "all" : part }
                /^}$/ { part = "" }' tools/smoke.ps1
        done | sort -u
}

while read -r f; do
    [ -n "$f" ] || continue
    case $f in
        *.md | docs/* | *.example.toml | .github/* | .git* | .dockerignore | tools/changed.sh | tools/plan.sh | tools/logo.mjs | tools/site.mjs | tools/film/* | tools/pictures.ps1 | rustfmt.toml) ;;
        tools/smoke.ps1) want $(edited) ;;
        tools/icons.ps1) want icons ;;
        tools/installer.ps1 | installer/* | assets/* | crates/shell/build.rs) want installer ;;

        crates/core/src/text.rs) ;;
        crates/core/src/config.rs) want settings ;;
        crates/core/src/style.rs) want pictures settings ;;
        crates/core/src/tray.rs) want tray ;;
        crates/core/src/sum.rs) want launcher ;;
        crates/core/src/update.rs) ;;
        crates/core/src/icon.rs) want pictures icons ;;

        */views/bar.rs) want pictures panels tray ;;
        */views/launcher.rs) want pictures launcher goings ;;
        */views/menu.rs) want pictures menus ;;
        */views/power.rs) want pictures launcher ;;
        */views/snow.rs | */gfx/snow*.hlsl) want pictures snow ;;
        */views/dock.rs) want pictures windows edges screens ;;
        */views/desk.rs) want pictures edges screens ;;
        */app/desk.rs | */sys/desktop.rs) want edges screens ;;
        */views/settings.rs) want pictures settings ;;
        */views/widgets.rs) want pictures edges ;;
        */views/goings.rs) want pictures goings ;;
        */views/control.rs) want pictures panels goings ;;
        */views/*.rs) want pictures panels ;;
        */src/preview.rs) want pictures ;;
        */src/gfx/* | */src/paint.rs | */src/ui.rs) want pictures panels settings live ;;

        */sys/tray.rs) want tray ;;
        */sys/pictures.rs | */sys/apps.rs) want icons launcher screens ;;
        */sys/menus.rs) want menus ;;
        */sys/winkey.rs) want windows live ;;
        */src/live.rs) want live ;;
        */sys/taskbar.rs) want taskbar edges ;;
        */sys/update.rs | */app/update.rs) want installer ;;
        */app/power.rs) want launcher ;;
        */app/snow.rs | crates/core/src/snow/*) want snow ;;
        */app/goings.rs | */sys/bluetooth.rs | */sys/call.rs | */sys/finder.rs | */sys/quiet.rs | crates/core/src/timer.rs) want goings ;;
        */sys/about.rs | */sys/audio.rs | */sys/net.rs | */sys/stats.rs) want panels ;;

        */app/popups.rs | */app/actions.rs) want panels menus launcher goings tray ;;
        */src/app.rs | */app/events.rs | */src/screen.rs | */src/window.rs) want windows edges screens taskbar live ;;
        *) want all ;;
    esac
done < <(git diff --name-only "$since" HEAD)

printf '%s\n' "${parts[@]:-}" | sort -u | paste -sd, - | sed 's/^,//'
