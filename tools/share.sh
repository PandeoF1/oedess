#!/usr/bin/env bash
# Shares the parts of `tools/smoke.ps1` between the desktops of the CI, so that all of them take about as long.
#   tools/share.sh all              prints the matrix of the job, in JSON
# A part that is not in one of these lists would never be tried: `all` is there to be complained about.
set -euo pipefail
wanted=",$1,"

shares=(
    "looks:pictures figures snow icons"
    "panels:panels tray launcher menus edges"
    "windows:windows settings live taskbar screens"
)

for p in $(sed -nE "s/^if \(Want '([a-z]+)'.*/\1/p" "$(dirname "$0")/smoke.ps1" | sort -u); do
    [[ " ${shares[*]//:/ } " == *" $p "* ]] || { echo "share.sh: nobody tries '$p'" >&2; exit 1; }
done

out=()
for s in "${shares[@]}"; do
    mine=() icons=false
    for p in ${s#*:}; do
        [[ $wanted == *,all,* || $wanted == *",$p,"* ]] || continue
        if [ "$p" = icons ]; then icons=true; else mine+=("$p"); fi
    done
    [ ${#mine[@]} -gt 0 ] || $icons || continue
    out+=("{\"name\":\"${s%%:*}\",\"parts\":\"$(IFS=,; echo "${mine[*]-}")\",\"icons\":$icons}")
done
# Starting, showing up and leaving are always tried.
[ ${#out[@]} -gt 0 ] || out=('{"name":"start","parts":"","icons":false}')
(IFS=,; echo "[${out[*]}]")
