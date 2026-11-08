// An owned completed frame contains both production getElements and getState.
// Compare commitments, not merely the words we sent to the input. Query bytes
// and private result keys are never needed in a report from this grader.
import assert from 'node:assert/strict';

export function checkPaintedQuery(frame: { state: any; elements: any }) {
  const state = frame.state;
  assert.equal(state.targetIdentity.appViewVariant, 'ScriptList');
  const elements = frame.elements.elements as any[];
  const input = elements.find(e => e.semanticId === 'input:filter');
  const list = elements.find(e => e.semanticId === 'list:results');
  const words = state.inputValue;
  const editable=state.oneWindow?.inputWords, chips=(state.oneWindow?.context??[]).map((c:any)=>c.token);
  assert.equal(typeof editable,'string','missing editable input readback');
  const suffix=chips.map((s:string)=>s+' ').join('');
  assert.equal(editable+(suffix && editable && !/\s$/.test(editable)?' ':'')+suffix,words,'painted input/chips differ from committed words');
  const observed = list?.content?.listFrame;
  assert.ok(observed, 'no committed-list receipt');
  assert.equal(observed.stale, false, 'visible query is stale');
  assert.equal(observed.revision, state.searchObservation.resultRevision);
  // These are process-private fingerprints. Do not reconstruct them from public text.
  const inputWords = input?.content?.value;
  assert.match(inputWords?.fingerprint ?? '', /^sha256:[0-9a-f]{64}$/);
  assert.equal(inputWords.byteLength, Buffer.byteLength(words));
  assert.equal(observed.words.fingerprint, inputWords.fingerprint, 'list built for different words');
  assert.equal(observed.words.rawContentReturned, false);
  const rows = elements.filter(e => e.role === 'row');
  assert.equal(new Set(rows.map(e => e.semanticId)).size, rows.length, 'duplicate row');
  const selected = rows.filter(e => e.selected);
  assert.ok(selected.length <= 1, 'two highlighted row owners');
  assert.equal(selected[0]?.semanticId ?? null, observed.selectedKey);
  for (const row of rows) {
    const canonical=state.searchObservation.committedRows.find((candidate:any)=>candidate.semanticId===row.semanticId);
    assert.ok(['inputTurn','cachedOrLate','reservedReading'].includes(canonical?.sourceTiming),'source did not declare its timing');
    assert.equal(row.content?.sourceTiming,canonical.sourceTiming,'agent timing differs from the committed row');
    assert.ok(['current', 'stale'].includes(row.statusKind));
    // A stale explanation can retain its ordinal (and highlight) so it does
    // not renumber the layout. Its action must be disabled by the producer.
    if (row.statusKind === 'stale') assert.ok(row.actionDisabled);
  }
  return {revision: observed.revision, selected: observed.selectedKey, rows: rows.map(e=>e.semanticId)};
}

/** Check the target painted under a stationary pointer, not just its rank. A new
 * section header can change that target even when the ordered IDs are identical. */
interface ReservedRow {
  stableKey:string; semanticId:string; sourceTiming?:string; groupedIndex:number; selectableOrdinal:number|null;
}
interface ReadingBinding { key?:string|null; title?:string|null; stale?:boolean }

// S2 permits a genuinely empty reserved place to acquire contents. It is not a
// previously offered command. Position, slot identity and the actual aim remain
// protected; a stale/known reading is not evidence of an empty reservation.
export function blankReadingMayFill(before:ReservedRow, after:ReservedRow, oldSlots:readonly (ReadingBinding|null)[],
  newSlots:readonly (ReadingBinding|null)[], aimedId:string):boolean {
  const slot=/^jev\/slot\/([0-2])$/.exec(before.stableKey);
  if(!slot || before.sourceTiming!=='reservedReading' || after.sourceTiming!==before.sourceTiming ||
    before.semanticId===aimedId || after.semanticId!==before.semanticId || after.stableKey!==before.stableKey ||
    after.groupedIndex!==before.groupedIndex || after.selectableOrdinal!==before.selectableOrdinal)return false;
  const i=Number(slot[1]), old=oldSlots[i], next=newSlots[i];
  if(!old || old.stale!==false || old.key!==null || old.title!==null || !next || next.stale!==false)return false;
  return (next.key===null && next.title===null) ||
    (typeof next.key==='string' && next.key.length>0 && typeof next.title==='string' && next.title.length>0);
}

export function checkUnmovedPlaces(before: any, after: any) {
  const places = (frame: any) => new Map<string, number[]>(frame.layout.components.flatMap((c: any) =>
    c.measurementProvenance === 'paint-time' && c.name.startsWith('list-row:') && c.visibleBounds?.height > 0
      ? [[c.name, [c.bounds.x, c.bounds.y, c.bounds.width, c.bounds.height]]] : []));
  const old = places(before), next = places(after);
  assert.ok(old.size, 'no painted row positions observed');
  for (const [id, rect] of old) assert.deepEqual(next.get(id), rect, 'painted row moved or disappeared: '+id);
  const readings = before.state.oneWindow.jevRows;
  for (let i=0; i<readings.length; i++) {
    const reading=readings[i];
    if (!reading?.key || reading.stale) continue; // a reserved empty/stale place can fill
    const landed=after.state.oneWindow.jevRows[i];
    assert.equal(landed?.key, reading.key, 'a painted Jev shortcut changed its target');
    assert.equal(landed?.title, reading.title, 'a painted Jev shortcut changed its label');
  }
  return old.size;
}
