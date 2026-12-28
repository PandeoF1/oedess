#!/usr/bin/env bash
# What the CI has to do for the commit that is checked out. Prints, for $GITHUB_OUTPUT:
#   parts=,panels,tray,     parts of tools/smoke.ps1 and other checks, or `all`: see tools/changed.sh. `,none,` when all has been tried
#                           [only snow live] in the message asks for these parts and nothing else: to look into something
#   run=123                 a run in which the very same files have passed: what it built is taken from there. Empty otherwise
set -euo pipefail

runs() { gh api -X GET "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs" -f status=success "$@"; }
passed() { runs -f branch="$1" -f per_page=20 --jq '[.workflow_runs[] | select(.head_commit.message | contains("[only ") | not)][0].head_sha // empty'; }

parts=all run=
only='\[only ([a-z ]+)\]'
if [[ $GITHUB_EVENT_NAME == push && $GITHUB_REF == refs/heads/* && $GITHUB_REF_NAME != main && ${MESSAGE:-} =~ $only ]]; then
    parts=${BASH_REMATCH[1]// /,}
elif [[ $GITHUB_EVENT_NAME == push && $GITHUB_REF == refs/heads/* && ${MESSAGE:-} != *'[full]'* ]]; then
    # Merging a branch that is up to date leads to the files that it had.
    tree=$(git rev-parse 'HEAD^{tree}')
    while read -r id same message; do
        [ "$same" = "$tree" ] || continue
        left=$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$id/artifacts" \
            --jq '[.artifacts[] | select((.name == "oedess" or .name == "program") and (.expired | not))] | length')
        [ "$left" = 2 ] || continue
        run=$id
        # On its branch it may have skipped what did not seem to be concerned. On `main` that is made up for, once.
        [[ $GITHUB_REF_NAME == main && $message != *'[full]'* ]] || parts=none
        break
    done < <(runs -f event=push -f per_page=30 \
        --jq '.workflow_runs[] | select(.head_commit.message | contains("[only ") | not) | "\(.id) \(.head_commit.tree_id) \(.head_commit.message | gsub("\\s+"; " "))"' || true)

    if [[ -z $run && $GITHUB_REF_NAME != main ]]; then
        since=$(passed "$GITHUB_REF_NAME" || true)
        since=${since:-$(passed main || true)}
        if [ -n "$since" ] && git fetch --quiet --depth=1 origin "$since"; then
            parts=$("$(dirname "$0")/changed.sh" "$since")
            [[ ",$parts," != *,all,* ]] || parts=all
        fi
    fi
fi
echo "parts since ${since:-the beginning}: ${parts:-the least}. The same files have passed in: ${run:-no run}" >&2
echo "parts=,$parts,"
echo "run=$run"
