#!/usr/bin/env python3
"""Grade completed-frame samples of each real window: anchor, header, row, height, Return and zero layout shift.

Pixel chunks may come from different runtimes. Every runtime reports its complete observed prefix, so the
last includes every step in order. Shift is the maximum of the per-lifetime shift scores, not the sum of
imaginary movements between different windows. --json writes the individual scores and the visual samples.
"""
import json
import sys
from pathlib import Path
from trajectory import content_anchor, footer_label, load_histories, reversals


def load(d):
    steps = []
    for f in sorted(Path(d).glob('[0-9][0-9]*.json')):
        if f.name.count('.') != 1:
            continue
        m = json.loads(f.read_text())
        cap = json.loads(f.with_suffix('.capture.json').read_text())
        m['_ow'] = cap['state']['oneWindow']
        steps.append(m)
    return steps


def grade(histories, steps):
    fails = [reason for _, reason in reversals(histories)]
    unprompted, shifts = [], []
    for ri, history in enumerate(histories):
        head0 = row0 = prev = previous_anchor = None
        shift = 0.0
        for s in history:
            st = steps[s['index']]['step']; name = f'window {ri + 1}, {s["name"]}'
            iy, row, head, h, placed = (s[k] for k in ('inputY', 'rowY', 'headerY', 'height', 'keptHeight'))
            try:
                anchor = content_anchor(s)
            except ValueError as exc:
                fails.append(f'{name}: {exc}'); anchor = row
            if iy is None or not h:
                fails.append(f'{name}: missing input anchor or window height'); continue
            if iy != history[0]['inputY']:
                fails.append(f'{name}: input moved')
            if row is not None and (head is None or head > row):
                fails.append(f'{name}: rows without a header')
            if anchor is not None and head is not None:
                if head0 is None:
                    head0, row0 = head, anchor
                if head != head0:
                    fails.append(f'{name}: header moved {head - head0:+g}')
                if anchor != row0:
                    fails.append(f'{name}: first content moved {anchor - row0:+g}')
            if placed is not None and abs(h - placed) > 1:
                fails.append(f'{name}: window {h} px but the host keeps {placed:g}')
            if prev is not None:
                if h != prev['height']:
                    fails.append(f'{name}: window height changed {prev["height"]}→{h}')
                shift += (abs(iy - prev['inputY']) + (abs(anchor - previous_anchor) if anchor is not None and previous_anchor is not None else 0)) / h
                if not any(k in st for k in ('type','append','key','click','control')) and s['label'] != prev['label']:
                    unprompted.append(f'{name}: “{prev["label"]}” → “{s["label"]}”')
            prev, previous_anchor = s, anchor
        shifts.append(shift)
        if shift > 0:
            fails.append(f'window {ri + 1}: layout shift {shift:.4f}')
    return fails, unprompted, shifts


def main():
    d = sys.argv[1]
    out_json = sys.argv[sys.argv.index('--json') + 1] if '--json' in sys.argv else None
    steps = load(d)
    histories = load_histories(d, steps)
    fails, unprompted, shifts = grade(histories, steps)
    # The visual contract also expects these absolute positions to agree across
    # independently captured samples, irrespective of their provider schedules.
    anchors = []
    for h in histories:
        for s in h:
            if s['pixels'] and s['rowY'] is not None and s['headerY'] is not None:
                try: anchors.append(content_anchor(s))
                except ValueError: pass  # already failed with the window and step in grade()
    for label, values in [('input', [m['input']['y'] for m in steps]),
                          ('header', [m['firstHeader']['y'] for m in steps if m.get('firstRow') and m.get('firstHeader')]),
                          ('first content', anchors),
                          ('window height', [m['windowHeight'] for m in steps])]:
        if len(set(values)) > 1:
            fails.append(f'{label} differs across visual samples: {sorted(set(values))}')
    table = []
    print('| window | step | text | ↵ | window h | kept | header | first row y |\n|---|---|---|---|---|---|---|---|')
    for m in steps:
        fr, fh = m.get('firstRow'), m.get('firstHeader')
        slot = next((a for a in m.get('aboveInputAll') or [] if a['name'].startswith('main-view-slot-line')), None)
        r = dict(runtime=m['runtime'], step=m['step']['name'], text=m.get('inputValue') or '', enter=footer_label(m),
                 windowH=m['windowHeight'], placed=m['_ow'].get('heightPx'), slot=slot and slot.get('text'),
                 header=fh and fh.get('text'), firstRowY=fr and fr['y'])
        table.append(r)
        print(f"| {r['runtime']+1} | {r['step']} | {r['text'][:36]} | {(r['enter'] or '—')[:36]} | {r['windowH']} | {r['placed']} | {(r['header'] or '—')[:28]} | {r['firstRowY']} |")
    print(f"\nanchor · first row · header · steady · fidelity · rug · shift: {'PASS' if not fails else 'FAIL'}")
    for f in fails: print('  FAIL', f)
    for u in unprompted: print('  note: ↵ changed with no key,', u)
    if out_json:
        Path(out_json).write_text(json.dumps({'pass': not fails, 'fails': fails, 'shift': max(shifts), 'shiftByRuntime': shifts,
            'completeHistoryLength': len(histories[-1]), 'unprompted': unprompted, 'steps': table}, indent=1, ensure_ascii=False))
    sys.exit(1 if fails else 0)


if __name__ == '__main__':
    main()
