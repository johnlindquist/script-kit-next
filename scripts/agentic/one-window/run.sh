#!/usr/bin/env bash
# One-window frames suite: one owned-evaluation build of the app, then every chapter in chapters/ and every
# stress run in stress/, each captured by scripts/agentic/one-window-frames.ts (hidden Metal windows, GPU
# readback, owned GPUI key events only) and graded:
#   check-frames.py   per frame: fixed input position, a selected tab in the fixed 38 pt band, a 28 pt header leads every
#                     list, 44 pt rows with the focused row's fill and no bar or keycaps, the 24 pt yellow tile, zero popups, and
#                     the ↵ label never returns to an earlier one while the text only grows
#   check-marks.py    per frame: every word mark the app handed the input is painted as a bar in its
#                     word's color under exactly its text, the text keeps its own color, and no other
#                     bar shows; chapters/<name>.marks.json is the spec for what each sentence is marked
#   stress-report.py  per run: anchor, first row, header, steady height, fidelity, rug, layout shift
#   marks-video.py    per run: <out>/<name>/run.mp4 and run.gif, every step in order (not a grade)
# chapters/<name>.args holds extra one-window-frames.ts options (e.g. --fixture prompt.arg);
# chapters/<name>.expect.json and stress/<name>.expect.json hold what each step showed when its frames were
# last reviewed (header, ↵, view): a step that shows something else fails. Every run writes
# <out>/<name>/shown.json; copy it over the expect file once its frames are reviewed.
#
# usage: scripts/agentic/one-window/run.sh [out-dir]    (default .test-output/one-window/<time>)
#   ARTIFACT=<app.reference.json>  reuse a build instead of building
#   CHAPTERS="m2 p2-b"  SUITES="typing"  limit the runs (SUITES="" skips stress)
# The aim suite retains timed receipts; clip checks and films withdrawn and moved clipboard targets.
# COMPACT_EVIDENCE=1: sequentially grade and decode one movie, keep its digest, 3-frame
# contact sheet and measurements, then discard only its freshly created pixel files.
# Stop at the first failure and keep its evidence. KEEP_VIDEOS="stable-clipboard ..." keeps named movies.
# Exit 1 when any capture or grade fails; <out>/summary.md has every table.
set -uo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
cd "$root" || exit 2
out="${1:-$root/.test-output/one-window/$(date +%Y%m%d-%H%M%S)}"
case "${COMPACT_EVIDENCE:-0}" in 0|1) ;; *) echo 'COMPACT_EVIDENCE must be 0 or 1' >&2; exit 2;; esac
for suite in ${SUITES-typing fast views aim clip}; do case "$suite" in typing|fast|views|aim|clip) ;; *) echo "unknown suite: $suite" >&2; exit 2;; esac; done
mkdir -p "$(dirname "$out")" && mkdir "$out" || { echo "fresh evidence directory required: $out" >&2; exit 2; }
out="$(cd "$out" && pwd)"
export SCRIPT_KIT_NONINTERACTIVE=1

ref="${ARTIFACT:-}"
if [ -z "$ref" ]; then
  ref="$out/app.reference.json"
  # Publish exactly one reviewed build. A stale source or resource refusal is
  # a failed gate, not permission to retry or choose an older binary.
  bun scripts/devtools/devtools.ts build-ops act app-build --features owned-ui-evaluation \
    --artifact-out "$ref" >"$out/build.json" 2>"$out/build.log" || exit $?
  [ -s "$ref" ] || { echo "missing verified application reference" >&2; exit 3; }
fi

status=0
{ echo "# One-window frames — $(git log --oneline -1)"; echo; } >"$out/summary.md"
# A filtered visual investigation is not a full gate. Full qualification
# requires the randomized reducer and golden traces as well as the live aim matrix.
if [ -z "${CHAPTERS:-}" ] && [ -z "${SUITES+x}" ]; then
  ./scripts/agentic/agent-cargo.sh test -p sk-one-window >"$out/reducer.log" 2>&1 || { echo 'reducer gate failed' >&2; exit 1; }
  echo 'Reducer, properties and golden traces: passed.' >>"$out/summary.md"
else
  printf 'Filtered scope: chapters=%s suites=%s\n' "${CHAPTERS:-all}" "${SUITES-default}" >>"$out/summary.md"
fi
capture() { # name steps extra-args-file -> frames in $out/name
  local name="$1" steps="$2" args="$3" dir="$out/$1" extra=()
  mkdir "$dir" || return 2
  [ -f "$args" ] && read -r -a extra <"$args"
  bun scripts/agentic/one-window-frames.ts run --artifact "$ref" --out "$dir/frames" --steps "$steps" \
    ${extra[@]+"${extra[@]}"} >"$dir/frames-run.log" 2>&1
  local code=$?
  [ "$code" = 0 ] || return "$code"
  python3 "$here/marks-video.py" "$dir/frames" "$dir/run" >"$dir/run-video.log" 2>&1 &&
    ffmpeg -nostdin -v error -xerror -i "$dir/run.mp4" -map 0:v:0 -f null - >>"$dir/run-video.log" 2>&1 || {
      echo "$1: missing or undecodable playback, see $dir/run-video.log" >&2; return 1;
    }
}
compact_pass() {
  [ "${COMPACT_EVIDENCE:-0}" = 1 ] || return 0
  local name="$1" dir="$out/$1" count file
  count="$(ffprobe -v error -select_streams v:0 -show_entries stream=nb_frames -of csv=p=0 "$dir/run.mp4")" || return 1
  [[ "$count" =~ ^[0-9]+$ ]] && [ "$count" -ge 3 ] || return 1
  ffmpeg -nostdin -loglevel error -xerror -i "$dir/run.mp4" -vf "select='eq(n,0)+eq(n,$((count/2)))+eq(n,$((count-1)))',scale=320:-2,tile=3x1" -frames:v 1 -n "$dir/review.jpg" || return 1
  shasum -a 256 "$dir/run.mp4" "$dir/review.jpg" >"$dir/media.sha256" || return 1
  # Both directories are new in this invocation. Consider only basenames recorded
  # by its successfully closed capture; never remove a path from an older run.
  jq -er '.classification=="ok" and .cleanup.closed' "$dir/frames/receipt.json" >/dev/null || return 1
  while IFS= read -r file; do
    [[ "$file" == */* || "$file" == .* ]] && return 1
    case "$file" in *.png|*.capture.json) rm -f -- "$dir/frames/$file" || return 1;; esac
  done < <(jq -r '.frames[].files[]' "$dir/frames/receipt.json")
  rm -f -- "$dir/run.gif" || return 1
  if [[ " ${KEEP_VIDEOS:-} " != *" $name "* ]]; then rm -f -- "$dir/run.mp4" || return 1; fi
}
# Run the measured input/reaction experiment before movie encoding and stress
# replays. This is the same real matrix with the same bounds; compact mode
# must not spend a full chapter run after its required timing stage fails.
for requested in ${SUITES-typing fast views aim clip}; do
  [ "$requested" = aim ] || continue
  acode=0
  for pace in 30 60 120; do
    for route in enter down pointer agent digit; do
      dest="$out/aim-$pace-$route"
      SCRIPT_KIT_NONINTERACTIVE=1 bun scripts/agentic/one-window/aim.ts "$ref" "$dest" "$route" "$pace" chat timed >"$dest.log" 2>&1 || { acode=1; break 2; }
    done
  done
  if [ "$acode" = 0 ]; then
    bun "$here/check-stale-return.ts" "$ref" "$out/stale-return" >"$out/stale-return.log" 2>&1 || acode=1
  fi
  if [ "$acode" = 0 ]; then
    bun scripts/agentic/one-window/tab-picks.ts "$ref" "$out/tab-binding" >"$out/tab-binding.log" 2>&1 || acode=1
  fi
  [ "$acode" = 0 ] || status=1
  echo "aim grade=$acode"
  echo "## Aim — three typing cadences, five activation paths: $acode" >>"$out/summary.md"
  if [ "$acode" != 0 ] && [ "${COMPACT_EVIDENCE:-0}" = 1 ]; then exit 1; fi
  break
done
for steps in "$here"/chapters/*.json; do
  case "$steps" in *.expect.json|*.marks.json) continue ;; esac
  name="$(basename "$steps" .json)"
  if [ -n "${CHAPTERS:-}" ] && [[ " $CHAPTERS " != *" $name "* ]]; then continue; fi
  capture "$name" "$steps" "${steps%.json}.args"; fcode=$?
  expect=(); [ -f "${steps%.json}.expect.json" ] && expect=(--expect "${steps%.json}.expect.json")
  python3 "$here/check-frames.py" "$out/$name/frames" --json "$out/$name/check.json" --bless "$out/$name/shown.json" \
    ${expect[@]+"${expect[@]}"} >"$out/$name/check.md" 2>&1; ccode=$?
  spec=(); [ -f "${steps%.json}.marks.json" ] && spec=(--expect "${steps%.json}.marks.json")
  evidence=(); [ "${COMPACT_EVIDENCE:-0}" = 1 ] || evidence=(--evidence "$out/$name/marks")
  python3 "$here/check-marks.py" "$out/$name/frames" --json "$out/$name/marks.json" ${evidence[@]+"${evidence[@]}"} \
    ${spec[@]+"${spec[@]}"} >"$out/$name/marks.md" 2>&1; mcode=$?
  if [ "$name" = stable-clipboard ]; then
    python3 "$here/check-view-tabs.py" "$out/$name/frames" >"$out/$name/tab-journey.json" || ccode=1
  fi
  if [ "$name" = p3-form-edit ]; then
    python3 "$here/check-form-edit.py" "$out/$name/frames" >"$out/$name/field-pixels.json" || ccode=1
  fi
  echo "$name capture=$fcode grade=$ccode marks=$mcode"
  { echo "## $name — capture $fcode, grade $ccode, marks $mcode"; echo; cat "$out/$name/check.md"; echo
    cat "$out/$name/marks.md"; echo; } >>"$out/summary.md"
  if [ "$fcode" = 0 ] && [ "$ccode" = 0 ] && [ "$mcode" = 0 ]; then compact_pass "$name" || exit 1; else status=1; [ "${COMPACT_EVIDENCE:-0}" = 1 ] && exit "$status"; fi
done
for n in ${SUITES-typing fast views aim clip}; do
  if [ "$n" = clip ]; then
    for mode in withdraw move; do
      dest="$out/staged-clip-$mode"; scode=0
      SCRIPT_KIT_NONINTERACTIVE=1 bun "$here/check-staged-clip.ts" "$ref" "$dest" "$mode" >"$dest.log" 2>&1 || scode=1
      if [ "$scode" = 0 ]; then
        ffmpeg -nostdin -v error -xerror -framerate 1 -i "$dest/frames/%02d.png" -vf 'fps=24,pad=ceil(iw/2)*2:ceil(ih/2)*2,format=yuv420p' \
          -c:v libx264 -movflags +faststart -n "$dest/run.mp4" >>"$dest.log" 2>&1 &&
          ffmpeg -nostdin -v error -xerror -i "$dest/run.mp4" -map 0:v:0 -f null - >>"$dest.log" 2>&1 || scode=1
      fi
      echo "staged-clip-$mode grade=$scode"
      echo "## Staged clip $mode — exact persisted Pin target and sampled playback: $scode" >>"$out/summary.md"
      if [ "$scode" != 0 ]; then status=1; break; fi
    done
    continue
  fi
  if [ "$n" = aim ]; then continue; fi
  name="stress-$n"
  capture "$name" "$here/stress/$n.json" ""; fcode=$?
  expect=(); [ -f "$here/stress/$n.expect.json" ] && expect=(--expect "$here/stress/$n.expect.json")
  python3 "$here/check-frames.py" "$out/$name/frames" --json "$out/$name/check.json" --bless "$out/$name/shown.json" \
    ${expect[@]+"${expect[@]}"} >"$out/$name/check.md" 2>&1; ccode=$?
  python3 "$here/stress-report.py" "$out/$name/frames" --json "$out/$name/stress.json" >"$out/$name/stress.md" 2>&1; scode=$?
  echo "$name capture=$fcode grade=$ccode stress=$scode"
  { echo "## $name — capture $fcode, grade $ccode, stress $scode"; echo; cat "$out/$name/check.md"; echo; cat "$out/$name/stress.md"; echo; } >>"$out/summary.md"
  if [ "$fcode" = 0 ] && [ "$ccode" = 0 ] && [ "$scode" = 0 ]; then compact_pass "$name" || exit 1; else status=1; [ "${COMPACT_EVIDENCE:-0}" = 1 ] && exit "$status"; fi
done
if [ -z "${CHAPTERS:-}" ] && [ -z "${SUITES+x}" ] && [ "$status" = 0 ]; then
  echo '## Bound provider schedules (named primaries, not the exhaustive inventory)' >>"$out/summary.md"
  bash "$here/provider-gate.sh" "$ref" "$out/providers" || status=1
  if [ -f "$out/providers/primaries.ndjson" ]; then cat "$out/providers/primaries.ndjson" >>"$out/summary.md"; fi
fi
echo "$out/summary.md"
exit "$status"
