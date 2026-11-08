// Withdraw one history row while a real Clip actions panel is still open. The
// eight-second hold, selection refresh, Pin action and Return are production
// routes. SQL only observes pin bits in the disposable, three-entry fixture.
import assert from 'node:assert/strict';
import { mkdirSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve, sep } from 'node:path';
import { Database } from 'bun:sqlite';
import { beginManagedTask, claimOutput, emptyOwnedCleanup, finalizeManagedTask, validateOutputTarget } from '../artifact-lifecycle.ts';
import { readArtifactReference } from '../../devtools/design.ts';
import { OwnedEvaluationClient, type OwnedAction } from '../../devtools/lib/owned-evaluation.ts';
import { DriverLifecycleError } from '../../devtools/driver.ts';

const [artifact, out, scenario = 'withdraw'] = Bun.argv.slice(2);
assert.ok(artifact && out && ['withdraw','move'].includes(scenario), '<app reference> <absent output> [withdraw|move]');
assert.equal(process.env.SCRIPT_KIT_NONINTERACTIVE, '1');
const root = process.cwd(), reference = readArtifactReference(resolve(artifact)), fixture = 'main.clipboard-history';
const claim = claimOutput(validateOutputTarget({ repoRoot:root, candidate:resolve(out), kind:'directory', probeId:'staged-clip-withdrawal' }));
const task = beginManagedTask(claim, 'evidence-run', [reference]);
const ev:any = { fixture, reference, scenario, phase:'launch', samples:[] };
let client:OwnedEvaluationClient|undefined, db:Database|undefined, failure:unknown, cleanup=emptyOwnedCleanup();
try {
  const c = client = await OwnedEvaluationClient.launch(root, reference, claim, [fixture], undefined, {nativeGlass:'disabled'});
  const w = await c.mount(fixture); await c.frame(w);
  const session = realpathSync(c.driver.sessionDir);
  assert.ok(session.startsWith(realpathSync(claim.root) + sep));
  const file = join(session, 'clipboard/db/clipboard-history.sqlite');
  assert.equal(realpathSync(file), file);
  db = new Database(file, {readonly:true});
  const names = ['Launch checklist: review, build, release','Omega release notes','https://example.invalid/launch'];
  const terms = ['checklist','omega','invalid'];
  const pins = ():Record<number,number|null> => Object.fromEntries(names.map((name,i) => {
    const matches = db!.query('SELECT pinned FROM history WHERE content = ?').all(name) as {pinned:number}[];
    assert.ok(matches.length <= 1);
    return [i,matches.length ? matches[0].pinned : null];
  }));
  assert.equal((db.query('SELECT COUNT(*) AS n FROM history').get() as {n:number}).n, 3, 'unexpected fixture data; no deletion allowed');
  assert.deepEqual(pins(), {0:0,1:0,2:0});

  const frame = (image=false) => c.captureFrame(w,image);
  const act = async (a:OwnedAction) => c.act(w,a,(await c.inspect(w)).targetIdentity);
  const key = (key:string) => act({type:'key',key});
  const typeWords = async (text:string) => { for (const ch of text) await act({type:'key',key:ch,text:ch}); };
  const clearWords = async (text:string) => { for (const _ of text) await key('backspace'); };
  const rows = (f:any):any[] => f.elements.elements;
  const find = (f:any, test:(r:any)=>boolean, why:string) => {
    const a=rows(f).filter(test); assert.equal(a.length,1,why); return a[0];
  };
  const tab = (f:any,name:string) => find(f,r=>r.role==='tab' && r.text===name,`missing tab: ${name}`);
  const choice = (r:any) => r.semanticId.startsWith('choice:');
  const selected = (f:any) => find(f,r=>choice(r) && r.selected,'missing selected history entry');
  const textId = (r:any):string => {
    assert.equal(r.content?.text?.rawContentReturned,false); assert.ok(r.content.text.fingerprint);
    return r.content.text.fingerprint;
  };
  const when = async (test:(f:any)=>boolean, why:string) => {
    let f=await frame(); const end=performance.now()+2200;
    while (!test(f) && performance.now()<end) f=await frame();
    if (!test(f)) ev.unmet={why,variant:f.state.targetIdentity.appViewVariant,selected:rows(f).filter(r=>r.selected).map(r=>r.semanticId),elements:rows(f).slice(0,30).map(r=>r.semanticId)};
    assert.ok(test(f),why); return f;
  };
  const count = (n:number) => when(f=>rows(f).filter(choice).length===n,`expected ${n} history choices`);
  const sample = async (name:string) => {
    const f=await frame(true), i=ev.samples.length;
    writeFileSync(join(claim.root,'frames',`${String(i).padStart(2,'0')}.png`),Buffer.from(f.snapshot.capture!.pngBase64,'base64'),{flag:'wx'});
    ev.samples.push({name,pins:pins(),active:rows(f).filter(r=>r.role==='tab'&&r.selected).map(r=>r.text),selected:rows(f).filter(r=>r.selected).map(r=>r.semanticId)});
    return f;
  };
  const select = async (f:any,id:string) => c.act(w,{type:'select',semanticId:id,submit:false},f.frame.target);
  const stage = async (f:any) => {
    await select(f,tab(f,'Clip actions').semanticId);
    return when(f=>rows(f).some(r=>r.semanticId==='staged-action:clip:clipboard_pin'),'clip not staged or already pinned');
  };
  const choose = async (f:any,verb:string) => {
    const id=`staged-action:clip:${verb}`;
    assert.ok(!find(f,r=>r.semanticId===id,`missing ${verb}`).actionDisabled);
    await select(f,id);
    return when(f=>rows(f).some(r=>r.semanticId===id && r.selected),'action not selected');
  };
  mkdirSync(join(claim.root,'frames'));

  let victim=1, aimed=1;
  const fingerprints=new Map<number,string>();
  if (scenario==='move') {
    // Identify the first two *actual* rows, without depending on seed timestamps.
    for (let i=0;i<terms.length;i++) {
      await typeWords(terms[i]); fingerprints.set(i,textId(selected(await count(1))));
      await clearWords(terms[i]); await count(3);
    }
    const ordered=rows(await frame()).filter(choice).sort((a,b)=>a.index-b.index);
    const byFingerprint=new Map([...fingerprints].map(([i,fp])=>[fp,i]));
    assert.equal(byFingerprint.size,3);
    victim=byFingerprint.get(textId(ordered[0]))!; aimed=byFingerprint.get(textId(ordered[1]))!;
    assert.ok(typeof victim==='number' && typeof aimed==='number' && victim!==aimed);
  }
  ev.victim=victim; ev.aimed=aimed;
  ev.phase='filtered-original'; await typeWords(terms[victim]);
  let f=await count(1); fingerprints.set(victim,textId(selected(f)));
  const fp=fingerprints.get(aimed)!; assert.ok(fp);
  await sample('Clip to be removed, isolated by its exact fixture filter');
  ev.phase='schedule'; await choose(await stage(f),'clipboard_delete_multiple'); await key('enter');

  // The real hold captured the one filtered ID. Aim at a concrete clip in the
  // unfiltered list while its siblings are visible, before the hold runs out.
  ev.phase='aim'; await clearWords(terms[victim]); f=await count(3);
  const old=find(f,r=>choice(r)&&textId(r)===fp,'aimed clip not uniquely visible');
  for (let i=0;i<3 && textId(selected(f))!==fp;i++) {
    const from=selected(f).index, to=old.index;
    assert.ok(Number.isInteger(from)&&Number.isInteger(to));
    await key(to>from?'down':'up'); f=await frame();
  }
  assert.equal(textId(selected(f)),fp);
  await choose(await stage(f),'clipboard_pin'); await sample('Pin offered for the aimed clip');
  assert.deepEqual(pins(),{0:0,1:0,2:0},'hold expired before the original aim');

  ev.phase='withdrawal'; const deadline=performance.now()+11500;
  while (pins()[victim]!==null && performance.now()<deadline) await Bun.sleep(50);
  const expected:Record<number,number|null>={0:0,1:0,2:0}; expected[victim]=null;
  assert.deepEqual(pins(),expected,'only the filtered clip may have been removed');
  f=await sample(scenario==='move'?'Earlier row removed; the aimed clip moved':'Original removed while Pin is staged');
  const aimedPin=find(f,r=>r.semanticId==='staged-action:clip:clipboard_pin','missing original action');
  assert.ok(aimedPin.selected,'the original action is no longer selected; do not send Return to another route');
  assert.equal(Boolean(aimedPin.actionDisabled),scenario==='withdraw','availability must follow the original ID, not its position');
  ev.phase='bound-return'; await key('enter'); await c.frame(w); f=await sample('Return on the staged action');
  if (scenario==='move') expected[aimed]=1;
  assert.deepEqual(pins(),expected,scenario==='move'?'Pin must follow the surviving subject ID, not its row number':'a sibling inherited the withdrawn clip’s Pin action');

  if (scenario==='withdraw') {
    const inert=find(f,r=>r.semanticId==='staged-action:clip:clipboard_pin','the unarmed panel must stay in place');
    assert.ok(inert.selected && inert.actionDisabled && tab(f,'Clip actions').selected);
    await key('enter'); await c.frame(w); assert.deepEqual(pins(),expected,'a second Return must not transfer to the browse row');
    ev.phase='fresh-positive'; f=await frame(); await select(f,tab(f,'Clipboard History').semanticId);
    await count(2); await typeWords(terms[0]); f=await count(1);
    assert.notEqual(textId(selected(f)),fp);
    await choose(await stage(f),'clipboard_pin'); await key('enter'); await c.frame(w);
    expected[0]=1; assert.deepEqual(pins(),expected,'fresh action must pin exactly the chosen survivor');
    await sample('Freshly chosen survivor was pinned');
  }
  ev.phase='passed'; await c.unmount(w);
} catch(e) {
  failure=e; if (e instanceof DriverLifecycleError) cleanup=e.cleanup;
} finally {
  try { db?.close(); } finally {
    if (client) cleanup=await client.close();
    cleanup=finalizeManagedTask(task,cleanup).cleanup;
    if (client && cleanup.closed && client.driver.sessionDir.startsWith(claim.root+sep)) rmSync(client.driver.sessionDir,{recursive:true,force:true});
    writeFileSync(join(claim.root,'receipt.json'),JSON.stringify({...ev,closed:cleanup.closed,error:failure?String(failure):null},null,2),{flag:'wx'});
  }
}
if (failure) throw failure;
assert.ok(cleanup.closed);
