#!/usr/bin/env bash
# Run the named primary schedules only, never claim the entire inventory.
# Output must be fresh. The caller may resume this stage independently of
# already graded chapters without changing any of their receipts.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../../.." || exit 2
ref="${1:?app reference required}"; out="${2:?fresh provider proof directory required}"
test -s "$ref" || exit 2
mkdir "$out" || exit 2
export SCRIPT_KIT_NONINTERACTIVE=1
status=0
  for id in raw-query-before-commit query-aba explicit-files-publish spine-file-handoff selected-row-removal metadata-same-identity stationary-point-replacement pointer-down-publication-up scroll-pending-refresh eligibility-calculator publisher-orders; do
    base="$out/$id"
    bun scripts/agentic/launcher-selection-stability-probe.ts run --artifact "$ref" --case "$id" --shard 0 --out "$base" >"$base.wire" 2>"$base.log"; rc=$?
    # Exit 3 reports the unexecuted rest of the inventory. It is not proof
    # that this schedule passed: resolve the authenticated receipt separately.
    if { [ "$rc" = 0 ] || [ "$rc" = 3 ]; } && bun "$here/check-provider.ts" "$ref" "$id" "$base/receipt.json" >>"$out/primaries.ndjson"; then
      if [ "$id" = stationary-point-replacement ]; then
        ffmpeg -nostdin -loglevel error -xerror -framerate 1 -i "$base/point-frames/%02d.png" -vf 'scale=750:-2:flags=lanczos,fps=24,format=yuv420p' -c:v libx264 -movflags +faststart -n "$base/point.mp4" || exit 1
        [ "$(ffprobe -v error -select_streams v:0 -show_entries stream=nb_frames -of csv=p=0 "$base/point.mp4")" = 96 ] || exit 1
        ffmpeg -nostdin -loglevel error -xerror -i "$base/point.mp4" -f null - || exit 1
      fi
      echo "$id primary=pass"
    else echo "$id primary=not-verified (command $rc)"; status=1; break; fi
  done
exit "$status"
