// Send exactly one ordinary Return to a selected stale reading. The independent
// search providers must already have finished; only the sealed Jev reply is late.
import assert from 'node:assert/strict';
import {rmSync,writeFileSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {claimOutput,validateOutputTarget,beginManagedTask,finalizeManagedTask,emptyOwnedCleanup} from '../artifact-lifecycle.ts';
import {OwnedEvaluationClient} from '../../devtools/lib/owned-evaluation.ts';
import {readArtifactReference} from '../../devtools/design.ts';
import {DriverLifecycleError} from '../../devtools/driver.ts';

const [ref,out]=Bun.argv.slice(2);
assert.ok(ref && out,'check-stale-return.ts <immutable-app-reference> <fresh-output>');
assert.equal(process.env.SCRIPT_KIT_NONINTERACTIVE,'1','owned hidden evaluator only');
const root=process.cwd(), reference=readArtifactReference(resolve(ref)), fixture='main.launcher-reading';
const claim=claimOutput(validateOutputTarget({repoRoot:root,candidate:resolve(out),kind:'directory',probeId:'stale-reading-return'}));
const task=beginManagedTask(claim,'evidence-run',[reference]);
let client:OwnedEvaluationClient|undefined,cleanup=emptyOwnedCleanup(),failure:unknown;
const report:Record<string,unknown>={reference,phase:'launch',returnSent:false};
try {
  const c=client=await OwnedEvaluationClient.launch(root,reference,claim,[fixture],undefined,{nativeGlass:'disabled'});
  const w=await c.mount(fixture);await c.frame(w);
  type Frame=Awaited<ReturnType<typeof c.captureFrame>>;
  const summary=(f:Frame)=>({target:f.frame.target,words:f.state.inputValue,selected:f.state.oneWindow.enter,
    slot:f.state.oneWindow.jevRows[0],requests:f.state.oneWindow.jevRequestCount,answers:f.state.oneWindow.jevResponseCount,
    providers:f.state.searchObservation.providers,publication:f.state.searchObservation.publication,dispatch:f.state.searchObservation.dispatch});
  const until=async(phase:string,ok:(f:Frame)=>boolean)=>{
    report.phase=phase;const end=performance.now()+4500;
    do { const f=await c.captureFrame(w,false);report.lastObserved=summary(f);
      if(ok(f))return f;await Bun.sleep(15);
    }while(performance.now()<end);
    throw new Error(`state did not settle: ${phase}`);
  };
  const idleSearch=(f:Frame,words:string)=>{
    const s=f.state,obs=s.searchObservation,runs=obs.providers.runs;
    return s.oneWindow.view===null && s.inputValue===words && s.oneWindow.inputWords===words &&
      obs.pending===false && obs.providers.desired.length===0 && runs.every((r:any)=>r.terminal!=null) &&
      (!words || ['brain-semantic','files'].every(source=>runs.some((r:any)=>r.source===source &&
        r.consumer.revision===obs.query.revision && r.consumer.lifetime===obs.query.lifetime && r.consumer.scopeRevision===obs.query.scopeRevision)));
  };
  const words='what describes the lantern paradox',prefix=words.slice(0,-1);
  let f=await until('settle empty',f=>idleSearch(f,''));report.phase='type prefix';
  await c.act(w,{type:'setInput',text:prefix},f.frame.target);
  f=await until('settle prefix',f=>idleSearch(f,prefix) && f.state.oneWindow.jevSettled && f.state.oneWindow.jevRows[0]?.key==='down:model' && !f.state.oneWindow.jevRows[0].stale);
  const original=f.state,requests=original.oneWindow.jevRequestCount,answers=original.oneWindow.jevResponseCount;
  report.prefix=summary(f);report.phase='type final letter';
  await c.act(w,{type:'key',key:'x',text:'x'},f.frame.target);
  f=await until('observe one pending reading',f=>idleSearch(f,words) && f.state.oneWindow.jevRequestCount===requests+1 && f.state.oneWindow.jevResponseCount===answers && f.state.oneWindow.jevRows[0]?.key==='down:model' && f.state.oneWindow.jevRows[0].stale===true);
  const row=f.state.searchObservation.committedRows.find((r:any)=>r.stableKey==='jev/slot/0');
  assert.equal(row?.selectable,true);assert.equal(row.activatable,false);
  report.setup=summary(f);const arrows:unknown[]=[];report.arrows=arrows;
  // Semantic pick refuses this disabled row. Ordinary list navigation can
  // highlight it; highlight is not activation. Never resend a refused arrow.
  while(f.state.searchObservation.selectedSemanticId!==row.semanticId){
    report.phase='walk to the visible reading';const obs=f.state.searchObservation;
    const at=obs.committedRows.find((r:any)=>r.semanticId===obs.selectedSemanticId);
    const to=obs.committedRows.find((r:any)=>r.semanticId===row.semanticId);
    assert.ok(at && to && arrows.length<5);assert.equal(to.contentFingerprint,row.contentFingerprint);
    assert.equal(to.activatable,false);assert.equal(to.selectableOrdinal,row.selectableOrdinal);
    const key=at.selectableOrdinal<to.selectableOrdinal?'down':'up';arrows.push({key,from:at.semanticId,to:to.semanticId});
    await c.act(w,{type:'key',key},f.frame.target);f=await c.captureFrame(w,false);
    report.lastObserved=summary(f);assert.ok(idleSearch(f,words));assert.equal(f.state.oneWindow.jevResponseCount,answers);
    assert.deepEqual(f.state.searchObservation.dispatch,original.searchObservation.dispatch);
    const next=f.state.searchObservation.committedRows.find((r:any)=>r.semanticId===f.state.searchObservation.selectedSemanticId);
    assert.equal(next?.selectableOrdinal,at.selectableOrdinal+(key==='down'?1:-1));
  }
  const s=f.state;assert.equal(s.inputValue,words);assert.equal(s.oneWindow.view,null);
  assert.equal(s.searchObservation.selectedSemanticId,row.semanticId);assert.equal(s.oneWindow.enter.id,'slot0');
  assert.equal(s.oneWindow.jevRows[0].key,'down:model');assert.equal(s.oneWindow.jevRows[0].stale,true);
  assert.equal(s.oneWindow.enterArmed,false);assert.equal(s.oneWindow.enter.blocked,'staleReading');
  assert.equal(s.oneWindow.enter.label,`Ask the model: “${words}”`);
  const footer=s.activeFooter.buttons.find((x:any)=>x.action==='run'),elt=f.elements.elements.find((x:any)=>x.semanticId==='footer-action:run');
  assert.equal(footer.enabled,false);assert.equal(elt.selectable,false);assert.equal(footer.actionDisabled,elt.statusKind);
  report.phase='press Return';report.aim={target:f.frame.target,semanticId:row.semanticId,contentFingerprint:row.contentFingerprint,
    caption:footer.label,enabled:footer.enabled,selectable:elt.selectable,reason:footer.actionDisabled};
  report.returnSent=true;const key=await c.act(w,{type:'key',key:'enter'},f.frame.target);
  assert.equal(key.actionReceipt.dispatchCompleted,true);report.delivery=key.actionReceipt;
  // A refused dispatch is observable, but it must never become a completed or
  // pending dispatch, including once the *different* fresh answer is available.
  f=await until('observe the later answer',f=>{
    const state=f.state,dispatch=state.searchObservation.dispatch;
    assert.equal(state.inputValue,words);assert.equal(state.oneWindow.view,null);assert.deepEqual(state.oneWindow.lastRun,original.oneWindow.lastRun);
    assert.deepEqual(dispatch?.query,s.searchObservation.query);assert.equal(dispatch?.stableKey,row.stableKey);
    assert.equal(dispatch?.contentFingerprint,row.contentFingerprint);assert.equal(dispatch.status,'refused');assert.equal(dispatch.reason,'stale_reading');
    return state.oneWindow.jevResponseCount===answers+1 && state.oneWindow.jevRows[0]?.stale===false;
  });
  assert.equal(f.state.oneWindow.jevRows[0].title,'Ask about the lantern');
  report.afterAnswer=summary(f);report.phase='verified';
}catch(e){failure=e;report.error=String(e);if(e instanceof DriverLifecycleError)cleanup=e.cleanup;}
finally{
  if(client)cleanup=await client.close();cleanup=finalizeManagedTask(task,cleanup).cleanup;report.closed=cleanup.closed;
  if(cleanup.closed && client?.driver.sessionDir.startsWith(claim.root+'/'))rmSync(client.driver.sessionDir,{recursive:true,force:true});
  writeFileSync(join(claim.root,'return.json'),JSON.stringify(report,null,2),{flag:'wx'});
}
if(failure)throw failure;assert.ok(cleanup.closed);
