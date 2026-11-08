"""Join pixel samples to real, complete per-window step histories. No cross-run transitions."""
import json
from pathlib import Path


def footer_label(m):
    for s in m.get('footerSemantics') or []:
        if s.startswith('footer-action:run='):
            return s.split('=', 1)[1]
    return None


def require(condition, message):
    if not condition:
        raise ValueError(message)


def frame_owner(frame):
    return dict(pid=frame['pid'], processInstanceId=frame['processInstanceId'], sessionGeneration=frame['sessionGeneration'],
                windowId=frame['target']['windowId'], windowGeneration=frame['target']['windowGeneration'],
                binarySha256=frame['binarySha256'], manifestSha256=frame['manifestSha256'])


def validated_histories(steps, runs):
    """Every visual sample belongs to one observed prefix, and the last goes all the way through."""
    require(steps and runs and [s['index'] for s in steps] == list(range(len(steps))), 'missing indexed pixel steps')
    require({m['runtime'] for m in steps} == set(range(len(runs))), 'window histories do not cover the pixel steps')
    owners, histories = set(), []
    for ri, run in enumerate(runs):
        pixels = [s for s in steps if s['runtime'] == ri]
        end = pixels[-1]['index'] + 1
        h = run.get('history')
        require(run['runtime'] == ri and run['cleanupClosed'] and isinstance(h, list) and len(h) == end,
                f'window {ri + 1}: full observed prefix required; segmented pictures alone cannot prove continuity')
        require(run['replayedSteps'] == pixels[0]['index'] and run['capturedSteps'] == [m['step']['name'] for m in pixels],
                f'window {ri + 1}: invalid capture plan')
        owner = frame_owner(pixels[0]['frame']); stamp = (owner['processInstanceId'], owner['sessionGeneration'])
        require(all(v is not None for v in owner.values()) and stamp not in owners, 'missing or reused window lifetime')
        owners.add(stamp); generation = -1
        for j, s in enumerate(h):
            m = steps[j]
            require(s['index'] == j and s['name'] == m['step']['name'] and s['owner'] == owner and
                    s['frameGeneration'] > generation and s['pixels'] is (m['runtime'] == ri),
                    f'window {ri + 1}: discontinuous observation at step {j}')
            require(isinstance(s['text'], str) and (s['label'] is None or isinstance(s['label'], str)), 'invalid observed input or caption')
            generation = s['frameGeneration']
            if s['pixels']:
                require(frame_owner(m['frame']) == owner and m['frame']['target']['frameGeneration'] == generation and
                        s['text'] == (m.get('inputValue') or '') and s['label'] == footer_label(m) and
                        s['firstRowId'] == (m.get('firstRow') or {}).get('semanticId'),
                        f'window {ri + 1}: pixel/semantic sample mismatch at {s["name"]}')
                for prop, value in [('inputY', (m.get('input') or {}).get('y')), ('headerY', (m.get('firstHeader') or {}).get('y')),
                                    ('rowY', (m.get('firstRow') or {}).get('y')), ('height', m.get('windowHeight'))]:
                    require(s[prop] == value, f'window {ri + 1}: pixel/trajectory {prop} mismatch at {s["name"]}')
        histories.append(h)
    require(len(histories[-1]) == len(steps), 'missing continuous start-to-finish history')
    return histories


def load_histories(d, steps):
    receipt = json.loads((Path(d) / 'receipt.json').read_text())
    require(receipt['classification'] == 'ok' and receipt['cleanup']['closed'], 'incomplete capture')
    return validated_histories(steps, receipt['runtimes'])


def content_anchor(s):
    """A chat reply is content before its follow-up action list, not a displaced launcher row."""
    row = s['rowY']
    if row is None or s.get('variant') != 'ScriptList' or s.get('view') != 'chat' or not (s.get('firstRowId') or '').startswith('chat-next:'):
        return row
    between = {p['id']: p for p in s['beforeFirstRow']}
    history, heading = between.get('chat-history'), between.get('oneWindowSectionHeader:1')
    require(history and heading and s['headerY'] is not None and s['headerHeight'] == 28 and history['h'] > 0 and heading['h'] == 28,
            'chat follow-up row without painted transcript and section heading')
    require(abs(history['y'] - (s['headerY'] + s['headerHeight'])) <= 0.5 and
            abs(heading['y'] - (history['y'] + history['h'])) <= 0.5 and abs(row - (heading['y'] + heading['h'])) <= 0.5,
            'chat transcript, follow-up heading or first action moved off its painted edge')
    return history['y']


def reversals(histories):
    failures = []
    for ri, history in enumerate(histories):
        previous, labels = '', []
        for s in history:
            text, label = s['text'], s['label']
            if previous and text.startswith(previous) and len(text) > len(previous):
                if labels and label != labels[-1] and label in labels[:-1]:
                    failures.append((s['index'], f'window {ri + 1}, {s["name"]}: ↵ returned to “{label}”'))
            elif not text.startswith(previous):
                labels.clear()
            if not labels or labels[-1] != label:
                labels.append(label)
            previous = text
    return failures
