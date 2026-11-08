#!/usr/bin/env python3
"""check-frames.py <frames dir> [--json out.json]

Grades every step a one-window-frames.ts run wrote against the one-window targets and prints a
markdown table. Exit 1 when any hard target fails.

Hard targets per step: the input never moves (inputDy 0), the 38 pt strip stays below the
input and meets the header's bottom edge. Exactly one painted tab is selected. A body-owned
editor still needs the strip. The main list always leads with a 28 pt header (a card drawn in
its place fails) and one of its rows is highlighted, rows are 44 pt,
every row draws words right of its tile (an empty place in the list fails), the selected row has no fill (its color is the backdrop's, read from the strip above it), no left bar, no row keycaps, the focused tile is 24 pt, no popup
window opened, and the input draws all of its text (ink reaches at least 4.5 pt per character, up to
the input's width). The ↵ label sequence is flagged when it returns to an earlier label while the text
only grew (A → B → A).

--expect FILE holds what each step showed when its frames were last reviewed: the first header, the ↵
label and the open view. A step that shows something else fails as changed, so a chapter that takes a
different path (a row that stopped leading, a view that didn't open) fails even when every pixel
target holds. --bless FILE writes this run's values as the new expectations.
"""
import json, os, sys

TILE = (251, 191, 36)
TILE_ALPHA = 0.95
# A view's own content (a form field, an answer, a chat turn) is not a list: no header leads it and
# nothing in it is the selected row. Views that are lists (history, learned, shortcuts) keep the list rules.
VIEW_CONTENT = ("answer:", "form-field:", "note-line:", "chat:", "chat-next:", "step:", "connect:",
                "connect-can:", "agent:", "word:")


# Glyphs a few points wide at most, so a line of them reaches less than 4.5 pt per character.
NARROW_GLYPHS = set(".,;:|!'`ilIj ")

def in_view_content(m):
    return str((m.get("firstRow") or {}).get("semanticId") or "").startswith(VIEW_CONTENT)


def tile_target(backdrop):
    """The tile's color as read back: #FBBF24 at 95% over what the window draws behind the list.
    With native glass the backdrop reads clear and the tile reads as #FBBF24 itself."""
    if not backdrop or backdrop[3] == 0:
        return TILE
    return tuple(round(t * TILE_ALPHA + b * (1 - TILE_ALPHA)) for t, b in zip(TILE, backdrop[:3]))


def near_tile(rgba, backdrop=None):
    return bool(rgba) and all(abs(a - b) <= 12 for a, b in zip(rgba[:3], tile_target(backdrop)))


def rgba_image(d, m):
    path = os.path.join(d, m.get("_file", "")[:-5] + ".rgba.png")
    if not os.path.exists(path):
        return None
    try:
        from PIL import Image
    except ImportError:
        return None
    return Image.open(path).convert("RGBA")


def modal(pixels):
    """Mean of the pixels in the most common 8-level bucket: the bucket picks the color, the mean
    keeps its value unbiased."""
    buckets = {}
    for c in pixels:
        buckets.setdefault(tuple(v // 8 for v in c), []).append(c)
    if not buckets:
        return None
    top = max(buckets.values(), key=len)
    return [round(sum(c[i] for c in top) / len(top)) for i in range(len(top[0]))]


def row_band(im, m, y0, y1):
    """The common color of a horizontal strip across the right half of the list, where rows draw
    no text: a row's fill, or the backdrop."""
    k = m.get("scale") or 1
    w = m.get("windowWidth") or im.size[0] / k
    return modal([im.getpixel((int(x * k), int(y * k)))
                  for y in range(int(y0), int(y1)) for x in range(int(w * 0.55), int(w * 0.95), 3)])


def row_fill(im, m):
    """(selected row, backdrop) colors: the selected row's strip and the strip just above it, which
    is the header or another row. The selected row's fill is its strip differing from its backdrop."""
    row = m.get("selectedRow")
    if not im or not row:
        return None, None
    return (row_band(im, m, row["y"] + 8, row["y"] + row["h"] - 8),
            row_band(im, m, row["y"] - 14, row["y"] - 4))


def tile_band(im, m):
    """The common color in a 2 pt band just inside the tile's edge; the glyph owns the center."""
    icon = m.get("selectedIcon")
    if not icon or not im:
        return icon and icon.get("centerRgba")
    k = m.get("scale") or 1
    x, y, w, h = icon["x"], icon["y"], icon["w"], icon["h"]
    pixels = []
    for t in range(int(w)):
        for px, py in ((x + t, y + 3), (x + t, y + h - 3), (x + 3, y + t), (x + w - 3, y + t)):
            if x + 6 <= px <= x + w - 6 or y + 6 <= py <= y + h - 6:
                pixels.append(im.getpixel((int(px * k), int(py * k)))[:3])
    return modal(pixels) or icon.get("centerRgba")


def input_reach(d, m):
    """How far right the input's text is drawn, in pt from where text starts; None without pixels."""
    i = m.get("input")
    path = os.path.join(d, m.get("_file", "")[:-5] + ".png")
    if not i or not os.path.exists(path):
        return None
    try:
        from PIL import Image
    except ImportError:
        return None
    im = Image.open(path).convert("RGB")
    k = m.get("scale") or 1
    x0, y0 = int(i["x"] * k), int(i["y"] * k)
    x1, y1 = int((i["x"] + i["w"]) * k), int((i["y"] + i["h"]) * k)
    bg = im.getpixel((x1 - 4, (y0 + y1) // 2))
    first = last = None
    for x in range(x0, x1):
        if any(sum(abs(a - b) for a, b in zip(im.getpixel((x, y)), bg)) > 90 for y in range(y0, y1)):
            first = x if first is None else first
            last = x
    return None if first is None else (last - first) / k


def on_main_list(m):
    """The launcher's list is showing: the main surface with no view over it."""
    variant = (((m.get("frame") or {}).get("target")) or {}).get("appViewVariant")
    return variant == "ScriptList" and view_name(m) is None


def view_name(m):
    """The view on top, from the host's own report; None on the list."""
    path = os.path.join(m.get("_dir", ""), m.get("_file", "")[:-5] + ".capture.json")
    if not os.path.exists(path):
        return None
    return ((json.load(open(path)).get("state") or {}).get("oneWindow") or {}).get("view")


def slot_words(m):
    """What the line above the input says, "LABEL · title", from the host's slot-line element."""
    path = os.path.join(m.get("_dir", ""), m.get("_file", "")[:-5] + ".capture.json")
    if not os.path.exists(path):
        return None
    elements = ((json.load(open(path)).get("elements") or {}).get("elements")) or []
    el = next((e for e in elements if e.get("semanticId") == "main-view-slot-line"), None)
    if not el:
        return None
    words = " · ".join(w for w in (el.get("value"), el.get("text")) if w)
    return words or None


def layout_slot(m):
    """The line above from the host's layout, for a view that draws no main input (a terminal, an
    output panel): the line keeps its place whether or not the input is under it."""
    path = os.path.join(m.get("_dir", ""), m.get("_file", "")[:-5] + ".capture.json")
    if not os.path.exists(path):
        return None
    components = ((json.load(open(path)).get("layout") or {}).get("components")) or []
    c = next((c for c in components if c.get("name") == "main-view-slot-line"), None)
    b = c and c.get("bounds")
    return b and {"name": "main-view-slot-line", "y": b["y"], "h": b["height"]}


def drawn_rows(m):
    """The main list's rows as laid out: (y, h) for each, top to bottom."""
    path = os.path.join(m.get("_dir", ""), m.get("_file", "")[:-5] + ".capture.json")
    if not os.path.exists(path):
        return []
    components = ((json.load(open(path)).get("layout") or {}).get("components")) or []
    return sorted((c["bounds"]["y"], c["bounds"]["height"]) for c in components
                  if str(c.get("name", "")).startswith("list-row:") and c.get("bounds"))


def wordless_rows(im, m, rows):
    """Rows whose title area, right of the 24 pt tile, draws nothing over the row's own color:
    a place in the list that shows no words."""
    if not im:
        return []
    k = m.get("scale") or 1
    w = m.get("windowWidth") or im.size[0] / k
    bottom = im.size[1] / k
    out = []
    for y, h in rows:
        if y + h > bottom:
            continue
        back = row_band(im, m, y + 8, y + h - 8)
        if not back:
            continue
        # All four channels: the readback isn't composited, so white words over the focused row's
        # white fill differ from it only in alpha.
        inked = any(sum(abs(a - b) for a, b in zip(im.getpixel((int(x * k), int(yy * k))), back)) > 90
                    for yy in range(int(y + 10), int(y + h - 10), 2)
                    for x in range(56, int(min(w * 0.5, 360)), 2))
        if not inked:
            out.append(y)
    return out


def enter_label(m):
    for s in m.get("footerSemantics") or []:
        if s.startswith("footer-action:run="):
            return s.split("=", 1)[1]
    return None


def main():
    d = sys.argv[1]
    out_json = sys.argv[sys.argv.index("--json") + 1] if "--json" in sys.argv else None
    # --known NAME: an element another lane retires; reported, not failed (never used on a final run)
    known = {sys.argv[i + 1] for i, a in enumerate(sys.argv) if a == "--known" and i + 1 < len(sys.argv)}
    expect_path = sys.argv[sys.argv.index("--expect") + 1] if "--expect" in sys.argv else None
    bless_path = sys.argv[sys.argv.index("--bless") + 1] if "--bless" in sys.argv else None
    expected = json.load(open(expect_path)) if expect_path else {}
    shown = {}
    steps = []
    for f in sorted(os.listdir(d)):
        if f.endswith(".json") and f[:2].isdigit() and f.count(".") == 1:
            m = json.load(open(os.path.join(d, f)))
            m["_file"] = f
            m["_dir"] = d
            steps.append(m)
    if not steps:
        print("no steps in", d)
        sys.exit(1)
    anchored = [m for m in steps if m.get("input")]
    y0 = anchored[0]["input"]["y"] if anchored else None
    strip_geometry = None
    launcher_height = None
    rows, hard = [], 0
    from trajectory import load_histories, reversals
    histories = load_histories(d, steps)
    temporal_failures = reversals(histories)
    for m in steps:
        name = m["step"]["name"]
        fails, notes = [], []
        if m.get("input"):
            dy = round(m["input"]["y"] - y0, 2)
            if dy != 0:
                fails.append(f"inputDy {dy}")
            above = m.get("aboveInputAll") or []
            slot = next((a for a in above if a["name"] == "main-view-slot-line"), None)
            others = [a["name"] for a in above if not a["name"].startswith("main-view-slot-line")]
            # While recording, the route-switch button wraps the existing line. It is not
            # a second band: require BOTH an active take and the same painted y/height.
            toggle = next((a for a in above if a["name"] == "dictation-toggle-kit"), None)
            if slot and toggle and toggle["y"] == slot["y"] and toggle["h"] == slot["h"]:
                with open(os.path.join(d, m["_file"][:-5] + ".capture.json")) as capture:
                    voice = json.load(capture)["state"]["oneWindow"].get("cursorDictation") or {}
                if voice.get("active"):
                    others.remove("dictation-toggle-kit")
        else:
            dy, slot, others = None, layout_slot(m), []
            notes.append("no main input")
        capture_path = os.path.join(d, m['_file'][:-5] + '.capture.json')
        with open(capture_path) as f:
            capture = json.load(f)
        painted = {c['name']: c['bounds'] for c in capture['layout']['components']
                   if c.get('measurementProvenance') == 'paint-time'
                   and (c.get('visibleBounds') or {}).get('height', 0) > 0}
        strip = painted.get('subject-tab-bar')
        shell = painted.get('main-view-input-shell')
        head = painted.get('main-view-header')
        if not strip:
            fails.append('no painted tab strip')
        else:
            here = (strip['y'], strip['height'])
            strip_geometry = here if strip_geometry is None else strip_geometry
            if here != strip_geometry or strip['height'] != 38:
                fails.append(f'tab strip moved or resized: {here} (origin {strip_geometry})')
            if not head or abs(strip['y'] + strip['height'] - head['y'] - head['height']) > 0.5:
                fails.append('tab strip detached from header edge')
            if shell and shell['y'] + shell['height'] > strip['y'] + 0.5:
                fails.append('input is not above tab strip')
            tabs = [e for e in capture['elements']['elements'] if e.get('role') == 'tab']
            if len([tab for tab in tabs if tab.get('selected')]) != 1:
                fails.append('expected exactly one selected tab')
            if any(tab['semanticId'] not in painted for tab in tabs):
                fails.append('tab semantics without a painted control')
        # SDK prompts may size once on open. Built-in lists in the same window do not.
        if capture['state']['targetIdentity']['appViewVariant'] in ('ScriptList','ClipboardHistoryView','FileSearchView'):
            height = m.get('windowHeight')
            if height is None or height <= 0:
                fails.append('no measured window height')
            elif launcher_height is None:
                launcher_height = height
            elif height != launcher_height:
                fails.append(f'list window resized: {launcher_height} → {height}')
        known_above = [n for n in others if n in known]
        others = [n for n in others if n not in known]
        if others:
            fails.append("above input: " + ",".join(others))
        if known_above:
            notes.append("known above input: " + ",".join(known_above))
        fh, fr = m.get("firstHeader"), m.get("firstRow")
        view = in_view_content(m)
        if view:
            notes.append("view " + str(fr.get("semanticId")).split(":")[0])
        if fr and not view and (not fh or fh["y"] > fr["y"]):
            fails.append("rows without a leading header")
        if not fh and not fr and on_main_list(m):
            fails.append("list without a header")
        if fr and not view and not m.get("selectedRow"):
            obs = capture['state'].get('searchObservation') or {}
            # An empty source selector intentionally offers no implicit choice.
            # Only accept it with an explicit per-step no-authority expectation
            # and agreement from both the committed row and semantic collector.
            expected_unarmed = (expected.get(name) or {}).get('selectionArmed') is False
            committed = obs.get('committedRows') or []
            no_choices = (committed and fr['semanticId'] in {r['semanticId'] for r in committed}
                          and all(r.get('selectable') is False and r.get('activatable') is False for r in committed))
            unselected = obs.get('selectedSemanticId') is None and capture['elements'].get('selectedSemanticId') is None
            if not (unselected and (no_choices or (expected_unarmed and obs.get('selectionArmed') is False))):
                fails.append("rows with none highlighted")
        if fh and abs(fh["h"] - 28) > 0.5:
            fails.append(f"header {fh['h']}")
        if fr and abs(fr["h"] - 44) > 0.5:
            fails.append(f"row {fr['h']}")
        im = rgba_image(d, m)
        selected_band, backdrop = row_fill(im, m)
        if selected_band and backdrop:
            fill = selected_band[3] if len(selected_band) > 3 else None
            if max(abs(a - b) for a, b in zip(selected_band, backdrop)) <= 3:
                fails.append(f"no fill: {selected_band} over backdrop {backdrop}")
        else:
            fill = ((m.get("selectedRowFill") or {}).get("rgba") or [None] * 4)[3]
            if fill == 0:
                fails.append("no fill: a=0")
        list_rows = drawn_rows(m) if on_main_list(m) and not view else []
        blank = wordless_rows(im, m, list_rows)
        if blank:
            fails.append("rows without words at y " + ",".join(f"{y:g}" for y in blank))
        wh = m.get("windowHeight")
        tail = round(wh - max(y + h for y, h in list_rows), 1) if list_rows and wh else None
        if m.get("leftEdgeBar"):
            fails.append("left bar")
        if m.get("rowKeycaps"):
            fails.append(f"keycaps {m['rowKeycaps']}")
        icon = m.get("selectedIcon")
        band = tile_band(im, m) if icon else None
        if m.get("selectedRow") and icon and not near_tile(band, backdrop):
            fails.append(f"tile color {band}, want {list(tile_target(backdrop))}")
        if m.get("selectedRow") and icon and (abs(icon["w"] - 24) > 0.5 or abs(icon["h"] - 24) > 0.5):
            fails.append(f"tile {icon['w']}x{icon['h']}")
        popups = m.get("popups") or []
        known_popups = [p for p in popups if str(p.get("target", "")).split(":")[0] in known]
        if len(popups) > len(known_popups):
            fails.append(f"popups {len(popups) - len(known_popups)}")
        if known_popups:
            notes.append("known popup: " + ",".join(str(p.get("target")) for p in known_popups))
        issues = [i for i in m.get("issues") or []
                  if not (view and i == "selected_row_not_painted")
                  and not (dy is None and i == "input_paint_bounds_missing")]
        if issues:
            fails.append("issues: " + ";".join(map(str, issues))[:80])
        text = m.get("inputValue") or ""
        reach = input_reach(d, m) if text.strip() and m.get("input") else None
        want = reach is not None and min(sum(1.5 if c in NARROW_GLYPHS else 4.5 for c in text),
                                         m["input"]["w"] - 40)
        if reach is not None and reach < want:
            fails.append(f"input text cut at {reach:.0f} pt of {len(text)} chars")
        label = enter_label(m)
        line = slot_words(m)
        current = capture['state']['oneWindow']
        active_tab = next((e.get('text') for e in capture['elements']['elements'] if e.get('role') == 'tab' and e.get('selected')), None)
        now = {"header": fh and fh.get("text"), "enter": label, "view": view_name(m),
               "activeTab": active_tab, "surface": capture['state']['targetIdentity']['appViewVariant'],
               "parts": current.get('chatStagedPartCount') or 0, "enterId": (current.get('enter') or {}).get('id'),
               "selectionArmed": (capture['state'].get('searchObservation') or {}).get('selectionArmed')}
        if any(k in (expected.get(name) or {}) for k in ("returnBlock", "footerRunEnabled", "semanticRunEnabled", "runCaption")):
            # Require the actual capsule and its projected control, not just a reducer label.
            footer = next((b for b in capture['state']['activeFooter']['buttons'] if b.get('action') == 'run'), None)
            element = next((e for e in capture['elements']['elements'] if e.get('semanticId') == 'footer-action:run'), None)
            if footer is None or element is None or not current.get('enter'):
                fails.append('missing Return target, footer button or projected control')
            else:
                now.update(returnBlock=current['enter'].get('blocked'), runCaption=footer.get('label'), footerRunEnabled=footer.get('enabled'),
                           semanticRunEnabled=element.get('selectable'))
                if footer.get('actionDisabled') != element.get('statusKind'):
                    fails.append('Return disabled reason differs between capsule and projection')
        if "firstReading" in (expected.get(name) or {}):
            first = (current.get("jevRows") or [{}])[0]
            now["firstReading"] = ("stale" if first["stale"] else "fresh") if first.get("key") else "empty"
        if "lastRunKey" in (expected.get(name) or {}):
            now["lastRunKey"] = (current["lastRun"] or {}).get("key")
        if "input" in (expected.get(name) or {}):
            now["input"] = text
        if "lineTitle" in (expected.get(name) or {}):
            capture = json.load(open(os.path.join(d, m["_file"][:-5] + ".capture.json")))
            now["lineTitle"] = ((capture["state"].get("oneWindow") or {}).get("line") or {}).get("title")
        shown[name] = now
        for k, want in (expected.get(name) or {}).items():
            if now.get(k) != want:
                fails.append(f"changed {k}: “{want}” → “{now.get(k)}”")
        if expect_path and name not in expected:
            notes.append("no expectation")
        # A later pixel chunk can replay a different provider schedule. Fail any
        # reversal in an observed lifetime, including in its non-image prefix.
        fails.extend(reason for index, reason in temporal_failures if index == m['index'])
        hard += bool(fails)
        rows.append({
            "step": name, "text": text, "inputY": (m.get("input") or {}).get("y"), "inputDy": dy,
            "slot": slot and slot["h"], "tabStrip": strip and strip["height"], "header": fh and fh["h"], "headerText": fh and fh.get("text"),
            "row": fr and fr["h"], "fill": fill, "bar": bool(m.get("leftEdgeBar")),
            "keycaps": m.get("rowKeycaps"), "tile": icon and f"{icon['w']:g}", "tileRgb": band,
            "tileYellow": bool(icon and near_tile(band, backdrop)), "backdrop": backdrop, "enter": label,
            "windowH": m.get("windowHeight"), "popups": len(m.get("popups") or []), "fails": fails,
            "notes": notes, "line": line, "tail": tail,
        })
    print("| step | text | inputDy | tabs | notice | header | row | fill α | bar | keycaps | tile | ↵ | window h | under rows | result |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for r in rows:
        tile = f"{r['tile']} {'yellow' if r['tileYellow'] else r['tileRgb']}" if r["tile"] else "—"
        head = f"{r['header']:g} {r['headerText'] or ''}".strip() if r["header"] else "—"
        print(f"| {r['step']} | {r['text'][:28]} | {'—' if r['inputDy'] is None else format(r['inputDy'], 'g')} | {r['tabStrip'] or '—'} | {(r['line'] or '—')[:32]} | {head[:34]} | {r['row'] or '—'} | "
              f"{r['fill'] if r['fill'] is not None else '—'} | {'yes' if r['bar'] else 'no'} | {r['keycaps']} | {tile} | "
              f"{(r['enter'] or '—')[:40]} | {r['windowH']} | {'—' if r['tail'] is None else format(r['tail'], 'g')} | {'PASS' if not r['fails'] else 'FAIL: ' + '; '.join(r['fails'])}{' (' + '; '.join(r['notes']) + ')' if r['notes'] else ''} |")
    print(f"\n{len(rows) - hard} of {len(rows)} steps meet every target")
    if out_json:
        json.dump({"steps": rows, "pass": hard == 0}, open(out_json, "w"), indent=1, ensure_ascii=False)
    if bless_path:
        json.dump(shown, open(bless_path, "w"), indent=1, ensure_ascii=False)
        print(f"blessed {len(shown)} steps into {bless_path}")
    sys.exit(1 if hard else 0)


if __name__ == "__main__":
    main()
