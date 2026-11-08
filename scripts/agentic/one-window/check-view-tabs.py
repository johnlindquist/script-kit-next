#!/usr/bin/env python3
"""Grade the launcher → Clipboard History → staged clip → back journey from owned paint and semantics."""
import json
import sys
from pathlib import Path
from PIL import Image


def grade(directory):
    root = Path(directory)
    receipt = json.loads((root / 'receipt.json').read_text())
    assert receipt['classification'] == 'ok' and receipt['cleanup']['closed'], 'capture did not finish'
    expected = {'launcher': ('ScriptList', None), 'history-command': ('ScriptList', None),
                'history': ('ClipboardHistoryView', 'Clipboard History'),
                'history-actions': ('ClipboardHistoryView', 'Clip actions'),
                'history-unstaged': ('ClipboardHistoryView', 'Clipboard History'),
                'back-to-launcher': ('ScriptList', None)}
    records = []
    for f in sorted(root.glob('*.capture.json')):
        label = f.name.split('-', 1)[1].removesuffix('.capture.json')
        variant, selected_title = expected[label]
        d = json.loads(f.read_text())
        assert d['state']['targetIdentity']['appViewVariant'] == variant, (label, 'wrong view')
        painted = {c['name']: c['bounds'] for c in d['layout']['components']
                   if c.get('measurementProvenance') == 'paint-time' and (c.get('visibleBounds') or {}).get('height', 0) > 0}
        def bounds(name):
            assert name in painted, (label, name, 'not painted')
            return painted[name]
        shell, band, header = [bounds(n) for n in ('main-view-input-shell', 'subject-tab-bar', 'main-view-header')]
        tabs = [r for r in d['elements']['elements'] if r.get('role') == 'tab']
        selected = [t for t in tabs if t.get('selected')]
        assert len(selected) == 1, (label, 'selected tab', selected)
        assert all(t['semanticId'] in painted for t in tabs), (label, 'unpainted tab')
        # In this fixed, glass-disabled fixture the bottom of the active tab
        # must meet the same wash immediately below. Geometry alone can't spot a dark seam.
        tile = bounds(selected[0]['semanticId'])
        image = Image.open(f.with_name(f.name.replace('.capture.json','.png'))).convert('RGB')
        scale = image.width / d['layout']['windowWidth']
        x = round((tile['x'] + 6) * scale); edge = round((band['y'] + band['height']) * scale)
        above, below = image.getpixel((x,edge-3)), image.getpixel((x,edge+3))
        assert max(abs(a-b) for a,b in zip(above,below)) <= 2, (label, 'different panel wash', above, below)
        if selected_title:
            assert selected[0]['text'] == selected_title, (label, selected[0]['text'])
            assert len(tabs) >= 2, (label, 'no action context')
        assert shell['y'] + shell['height'] <= band['y'] and band['height'] == 38, (label, shell, band)
        assert band['y'] + band['height'] == header['y'] + header['height'], (label, 'detached strip')
        actions = [r for r in d['elements']['elements'] if r['semanticId'].startswith('staged-action:clip:')]
        assert bool(actions) == (label == 'history-actions'), (label, 'wrong panel')
        geometry = (shell['y'], shell['height'], band['y'], band['height'])
        assert not records or records[0]['geometry'] == geometry, (label, 'moved', records[0], geometry)
        records.append(dict(step=label, geometry=geometry, active=selected[0]['text']))
    assert [r['step'] for r in records] == list(expected), 'incomplete journey'
    return records

if __name__ == '__main__':
    print(json.dumps(grade(sys.argv[1]), indent=2))
