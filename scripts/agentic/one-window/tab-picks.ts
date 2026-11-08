// Check that view-scoped tab ids switch actual panels without submitting a
// choice, and that a pick from an earlier presentation cannot bind to its replacement.
import assert from 'node:assert/strict';
import {writeFileSync, rmSync} from 'node:fs';
import {resolve, join} from 'node:path';
import {claimOutput, validateOutputTarget, beginManagedTask, finalizeManagedTask, emptyOwnedCleanup} from '../artifact-lifecycle.ts';
import {readArtifactReference} from '../../devtools/design.ts';
import {OwnedEvaluationClient, type OwnedAction} from '../../devtools/lib/owned-evaluation.ts';
import {DriverCommandRefused, DriverLifecycleError} from '../../devtools/driver.ts';
import {checkMountedChrome,chromeFixtures} from './check-mounted-chrome.ts';
import {verifyNoteContext} from './check-note-context.ts';
import {checkSdkTabs,sdkTabFixtures} from './check-sdk-tabs.ts';

const [artifact, out] = Bun.argv.slice(2);
assert.ok(artifact && out, 'tab-picks.ts <owned app reference> <fresh output>');
assert.equal(process.env.SCRIPT_KIT_NONINTERACTIVE,'1');
const root=process.cwd(), ref=readArtifactReference(resolve(artifact)), fixture='main.launcher-text-samples';
const claim=claimOutput(validateOutputTarget({repoRoot:root,candidate:resolve(out),kind:'directory',probeId:'view-tab-picks'}));
const task=beginManagedTask(claim,'evidence-run',[ref]);
let client:OwnedEvaluationClient|undefined, cleanup=emptyOwnedCleanup(), failure:unknown;
const evidence:any={fixture,reference:ref,panels:[]};
try {
  const c=client=await OwnedEvaluationClient.launch(root,ref,claim,[...new Set([fixture,...sdkTabFixtures,...chromeFixtures])],undefined,{nativeGlass:'disabled'});
  evidence.phase='first-rendered-subject';
  const first=await c.mount(fixture);await c.frame(first);
  const frameWhen=async(test:(state:any)=>boolean,why:string)=>{const end=performance.now()+2000;let f=await c.captureFrame(first,false);
    while(!test(f.state)&&performance.now()<end)f=await c.captureFrame(first,false);assert.ok(test(f.state),why);return f;};
  const offered=await frameWhen(s=>!s.oneWindow.enterArmed && s.oneWindow.enter.id==='subject/selection-3/ask','first tab did not offer its own action');
  assert.equal(offered.state.oneWindow.chatStagedPartCount??0,0);
  await c.act(first,{type:'key',key:'enter'},offered.frame.target);
  const asked=await frameWhen(s=>s.oneWindow.view==='chat','Return did not open the offered chat');
  assert.equal(asked.state.oneWindow.chatStagedPartCount,1);evidence.homeTabReturnOpenedIntendedChat=true;
  await c.act(first,{type:'key',key:'escape'},asked.frame.target);
  await frameWhen(s=>!s.oneWindow.view,'Esc did not leave the first chat');
  await c.unmount(first);
  const w=await c.mount(fixture); await c.frame(w);
  const act=async(a:OwnedAction, observed?:Parameters<typeof c.act>[2])=>{
    const expected=observed??(await c.inspect(w)).targetIdentity;
    evidence.lastAction={phase:evidence.phase,type:a.type,key:a.type==='key'?a.key:undefined,
      id:a.type==='select'?a.semanticId:undefined,submit:a.type==='select'?a.submit:undefined,expected};
    try{return await c.act(w,a,expected);}catch(e){
      if(e instanceof DriverCommandRefused){
        const now=await c.inspect(w);
        (evidence.refusals??=[]).push({...evidence.lastAction,code:e.code,requestId:e.requestId,
          observed:now.targetIdentity,publication:now.searchObservation?.publication});
      }
      throw e; // Do not reissue a selection, Return or submit.
    }
  };
  const key=(key:string)=>act({type:'key',key});
  // Obtain independent same-process fingerprints from the known fixture input.
  // Answer rows must stay redacted; char counts alone do not prove the contents.
  const expectedLines=['Cedar','Apple','Cedar','(blank line)','Launch checklist: review, build, release'];
  const fingerprints=new Map<string,string>();
  for(const line of new Set(expectedLines)) {
    await act({type:'setInput',text:line});const f=await c.captureFrame(w,false);
    const value=f.elements.elements.find((e:any)=>e.semanticId==='input:filter')?.content?.value;
    assert.equal(value?.rawContentReturned,false);assert.equal(value?.charLength,[...line].length);
    fingerprints.set(line,value.fingerprint);
  }
  const openHistory=async()=>{
    await act({type:'setInput',text:'Clipboard History'});
    let before=await c.captureFrame(w,false);const readyBy=performance.now()+2000;
    while(before.state.oneWindow.enterArmed && performance.now()<readyBy)before=await c.captureFrame(w,false);
    assert.ok(!before.state.oneWindow.enterArmed);assert.equal(before.state.oneWindow.enter.id,'builtin/clipboard-history');
    await key('enter'); // one dispatch only; an asynchronously opened view may paint on a later frame
    const end=performance.now()+1800;let f=await c.captureFrame(w,false);
    while(f.state.targetIdentity.appViewVariant!=='ClipboardHistoryView' && performance.now()<end) f=await c.captureFrame(w,false);
    evidence.entry={variant:f.state.targetIdentity.appViewVariant,enter:f.state.oneWindow.enter?.id,dispatch:f.state.searchObservation?.dispatch};
    assert.equal(f.state.targetIdentity.appViewVariant,'ClipboardHistoryView');return f;
  };
  const tab=(f:any,label:string)=>{
    const rows=f.elements.elements.filter((r:any)=>r.role==='tab'&&r.text===label);assert.equal(rows.length,1);return rows[0].semanticId;
  };
  const active=(f:any)=>f.elements.elements.filter((r:any)=>r.role==='tab'&&r.selected).map((r:any)=>r.text);
  const pick=(id:string)=>act({type:'select',semanticId:id,submit:false});
  let frame=await openHistory();const old=tab(frame,'Copied text'),firstGeneration=frame.state.targetIdentity.surfaceGeneration;
  for(const label of ['Selected text','Copied text','Fixture Editor','Clipboard History']) {
    const priorCopy=frame.state.copySink??null, priorRun=frame.state.oneWindow.lastRun?.key??null;
    await pick(tab(frame,label));frame=await c.captureFrame(w,false);
    assert.deepEqual(frame.state.copySink??null,priorCopy,'switching a context wrote the owned clipboard');
    assert.equal(frame.state.oneWindow.lastRun?.key??null,priorRun,'switching a context ran an action');
    assert.deepEqual(active(frame),[label]);assert.equal(frame.state.targetIdentity.appViewVariant,'ClipboardHistoryView');
    assert.equal(frame.state.oneWindow.chatStagedPartCount??0,0);
    const actions=frame.elements.elements.filter((r:any)=>r.semanticId.startsWith('staged-action:')).map((r:any)=>r.semanticId);
    if(label!=='Clipboard History') assert.ok(actions.length>0);
    if(label==='Fixture Editor'){
      evidence.phase='front-window-panel';const rows=frame.elements.elements.filter((e:any)=>e.role==='row');
      evidence.windowRows=rows.map((r:any)=>({id:r.semanticId,label:r.text,unavailable:!!r.actionDisabled}));
      const moves=rows.filter((e:any)=>e.text==='Move it to the left half' || e.text==='Move it to the right half');
      assert.equal(moves.length,2);assert.ok(moves.every((e:any)=>e.actionDisabled));evidence.unverifiedWindowActionsDisabled=true;
    }
    evidence.panels.push({label,actions:actions.length,generation:frame.state.targetIdentity.surfaceGeneration});
  }
  await key('escape');frame=await openHistory();assert.notEqual(frame.state.targetIdentity.surfaceGeneration,firstGeneration);
  assert.notEqual(tab(frame,'Copied text'),old);
  try {await pick(old);assert.fail('a stale tab pick was accepted');}
  catch(e){if(!(e instanceof DriverCommandRefused))throw e; evidence.staleRefusal=e.code;assert.ok(['selection_not_found','view_tab_stale_or_unavailable'].includes(e.code),`unexpected refusal ${e.code}`);}
  const after=await c.captureFrame(w,false);assert.deepEqual(active(after),['Clipboard History']);
  assert.equal(after.state.oneWindow.chatStagedPartCount??0,0);assert.equal(after.state.oneWindow.staged,null);
  await pick(tab(after,'Copied text'));
  assert.deepEqual(active(await c.captureFrame(w,false)),['Copied text']);
  evidence.currentCounterpartAccepted=true;
  const copyPanel=await c.captureFrame(w,false);
  evidence.phase='select-combine-context';
  await pick(tab(copyPanel,'Selected text'));
  const choice=await c.captureFrame(w,false);
  const combined=choice.elements.elements.filter((e:any)=>e.role==='row' && e.text==='Combine the selection and this clip');
  assert.equal(combined.length,1,'the selected text and concrete history entry must both be available');
  evidence.phase='activate-combine'; evidence.combineControl=combined[0].semanticId;
  // Staged actions use the normal two-step contract: pick, read back, Return.
  // This path must not opt the action into the guarded single-call submit list.
  await act({type:'select',semanticId:combined[0].semanticId,submit:false});
  const ready=await c.captureFrame(w,false);
  assert.ok(ready.elements.elements.find((e:any)=>e.semanticId===combined[0].semanticId)?.selected);
  await key('enter');
  const answer=await c.captureFrame(w,true);
  assert.equal(answer.state.oneWindow.view,'answer');
  writeFileSync(join(claim.root,'combined.png'),Buffer.from(answer.snapshot.capture!.pngBase64,'base64'),{flag:'wx'});
  evidence.answerRows=answer.elements.elements.map((e:any)=>({id:e.semanticId,role:e.role,text:e.text??null,chars:e.content?.text?.charLength}));
  const lines=answer.elements.elements.filter((e:any)=>e.semanticId.startsWith('answer:line:'));
  assert.ok(lines.every((e:any)=>e.content?.text?.rawContentReturned===false));
  assert.deepEqual(lines.map((e:any)=>e.content.text.fingerprint),expectedLines.map(line=>fingerprints.get(line)),'wrong ordered combination');
  evidence.combinedFixtureContents=true;

  // Notes: compare a tab action to opening the same selected document the
  // ordinary way. Never read note content; the editor supplies an identity digest.
  const until=async(test:(f:any)=>boolean, reason:string)=>{
    const deadline=performance.now()+2000; let f=await c.captureFrame(w,false);
    while(!test(f)&&performance.now()<deadline) f=await c.captureFrame(w,false);
    assert.ok(test(f),reason);return f;
  };
  evidence.phase='notes-entry';
  await key('escape');await until(f=>f.state.targetIdentity.appViewVariant==='ClipboardHistoryView','combined preview did not return to history');
  await key('escape');
  const homeForNotes=await until(f=>f.state.targetIdentity.appViewVariant==='ScriptList'&&!f.state.oneWindow.view,'history did not return to the launcher');
  await act({type:'setInput',text:'note'},homeForNotes.frame.target);
  // Opening the Notes fixture is setup, not the delayed-publication timing test.
  // Observe its settled offer and use that frame once; never retry a submit.
  evidence.phase='notes-launcher-pick';
  const rootFrame=await until(f=>f.state.inputValue==='note' && f.state.oneWindow.jevRows.every((v:any)=>!v?.stale) &&
    f.state.searchObservation?.committedRows.some((r:any)=>r.stableKey==='builtin/open-notes'&&r.activatable),'no settled Open Notes offer');
  const openNotes=rootFrame.state.searchObservation.committedRows.find((r:any)=>r.stableKey==='builtin/open-notes');
  await act({type:'select',semanticId:openNotes.semanticId,submit:true},rootFrame.frame.target);
  const notesForFilter=await until(f=>f.state.oneWindow.view==='notes','Open Notes did not open the notes list');
  evidence.phase='notes-document';
  const noteQuery='Fixture Alpha';await act({type:'setInput',text:noteQuery},notesForFilter.frame.target);
  const listing=await until(f=>f.state.oneWindow.enter?.id===`notes:open:${noteQuery}`&&!f.state.oneWindow.enterArmed,'fixture note did not become the selected document');
  const heldHeight=listing.layout.windowHeight;
  await act({type:'key',key:'enter'},listing.frame.target);const ordinary=await until(f=>f.state.targetIdentity.appViewVariant==='DayPage','ordinary note did not open');
  const identity=ordinary.state.dayPage?.documentIdentityFingerprint;assert.ok(identity,'no document identity');
  await key('escape');const returned=await until(f=>f.state.targetIdentity.appViewVariant==='ScriptList'&&f.state.oneWindow.view==='notes','editor did not return to list');
  evidence.notesBack={wordsRestored:returned.state.oneWindow.inputWords===noteQuery,heightRestored:returned.layout.windowHeight===heldHeight};
  assert.deepEqual(evidence.notesBack,{wordsRestored:true,heightRestored:true});
  await pick(tab(returned,'Highlighted note'));const panel=await c.captureFrame(w,false);
  assert.deepEqual(active(panel),['Highlighted note']);assert.equal(panel.state.oneWindow.view,'notes');
  const command=panel.elements.elements.find((r:any)=>r.role==='row'&&r.text==='Open the highlighted note');assert.ok(command);
  await pick(command.semanticId);await key('enter');
  const viaTab=await until(f=>f.state.targetIdentity.appViewVariant==='DayPage','note tab action did not open editor');
  assert.equal(viaTab.state.dayPage?.documentIdentityFingerprint,identity); evidence.notesSameDocument=true;
  evidence.phase='today-and-selection';await verifyNoteContext({root:c.driver.sessionDir,noteQuery,key,pick,tab,until});evidence.daySelectionAppendedOnce=true;
  await c.unmount(w); await checkSdkTabs(c,evidence); await checkMountedChrome(c,evidence,claim.root);
  evidence.phase='alternate-home';
  // Exercise the real workspace-local personalization action in the owned
  // sandbox; neither an unregistered fixture nor a configuration override.
  const home=await c.mount(fixture);await c.frame(home);
  const homeFrame=async(test:(f:any)=>boolean)=>{let f=await c.captureFrame(home,false);const end=performance.now()+3500;
    while(!test(f)&&performance.now()<end)f=await c.captureFrame(home,false);assert.ok(test(f),'alternate home did not reach the requested state');return f;};
  for(const [text,mode] of [['use a minimal launcher','minimal'],['restore the standard launcher','standard']]){
    await c.act(home,{type:'setInput',text},(await c.inspect(home)).targetIdentity);
    const offered=await homeFrame(f=>f.state.oneWindow.enter?.id?.startsWith('personal/launcher/') && !f.state.oneWindow.enterArmed);
    await c.act(home,{type:'key',key:'enter'},offered.frame.target);
    await homeFrame(f=>f.state.oneWindow.personalization?.effective?.homeMode===mode);
    await c.act(home,{type:'setInput',text:''},(await c.inspect(home)).targetIdentity);
    const shown=await homeFrame(f=>f.state.inputValue==='' && f.state.oneWindow.personalization.effective.homeMode===mode);
    const bound=(id:string)=>shown.layout.components.find((r:any)=>r.name===id&&r.measurementProvenance==='paint-time')?.visibleBounds;
    const input=bound('main-view-input-shell'),band=bound('subject-tab-bar');assert.ok(input&&band);
    assert.deepEqual([input.y,input.height,band.y,band.height],evidence.mountedChrome[0].geometry);
    assert.equal(active(shown).length,1);(evidence.homeModes??=[]).push({mode,active:active(shown)[0]});
  }
  await c.unmount(home);
} catch(e){failure=e;if(e instanceof DriverLifecycleError)cleanup=e.cleanup;}
finally {
  if(client)cleanup=await client.close();cleanup=finalizeManagedTask(task,cleanup).cleanup;
  if(cleanup.closed && client && client.driver.sessionDir.startsWith(claim.root+'/'))rmSync(client.driver.sessionDir,{recursive:true,force:true});
  writeFileSync(join(claim.root,'tabs.json'),JSON.stringify({...evidence,closed:cleanup.closed,error:failure?String(failure):null},null,2),{flag:'wx'});
}
if(failure)throw failure;assert.ok(cleanup.closed);
