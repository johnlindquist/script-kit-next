// Verify a painted target through a controlled real catalogue publication, then
// the ordinary dispatch path. Never send native input or launch the selected app.
import assert from 'node:assert/strict';
import {rmSync, writeFileSync} from 'node:fs';
import {join, resolve} from 'node:path';
import {claimOutput, validateOutputTarget, beginManagedTask, finalizeManagedTask, emptyOwnedCleanup} from '../artifact-lifecycle.ts';
import {readArtifactReference} from '../../devtools/design.ts';
import {OwnedEvaluationClient, type OwnedAction} from '../../devtools/lib/owned-evaluation.ts';
import {DriverCommandRefused, DriverLifecycleError} from '../../devtools/driver.ts';
import {paintNodes} from '../one-window-frames.ts';
import {blankReadingMayFill, checkPaintedQuery, checkUnmovedPlaces} from './check-painted-query.ts';

const [artifact, destination, route, paceText, input='chat', mode='sampled-video', releaseSchedule='immediate'] = Bun.argv.slice(2);
assert.ok(mode==='timed'||mode==='sampled-video','unknown observation mode');
const unpacedKeys=releaseSchedule==='empty-place-jev';
assert.ok(releaseSchedule==='immediate' || ((releaseSchedule==='after-jev'||unpacedKeys) && mode==='sampled-video' && route==='enter'),
  'intervening Jev schedules are sampled Enter proofs, never timing samples');
const timed=mode==='timed', pace=unpacedKeys?0:Number(paceText);
assert.ok(artifact && destination && ['enter','down','pointer','agent','digit'].includes(route) && (unpacedKeys?paceText==='burst':[30,60,120].includes(pace)),
  'aim.ts <app.reference.json> <fresh-output> <enter|down|pointer|agent|digit> <30|60|120> [query]');
assert.equal(process.env.SCRIPT_KIT_NONINTERACTIVE,'1','owned hidden evaluator only');
const root=process.cwd(), reference=readArtifactReference(resolve(artifact)), fixture='main.launcher-cold';
const claim=claimOutput(validateOutputTarget({repoRoot:root,candidate:resolve(destination),kind:'directory',probeId:'one-window-aim'}));
const task=beginManagedTask(claim,'evidence-run',[reference]);
let client:OwnedEvaluationClient|undefined, cleanup=emptyOwnedCleanup(), failure:unknown;
const pacedChat=timed && input==='chat';
const report:Record<string,unknown>={route,pace:unpacedKeys?null:pace,inputMethod:pacedChat?'guarded-paced-gpui-keys':unpacedKeys?'unpaced-keystrokes':'keystrokes',input,mode,fixture,reference,releaseSchedule};
try {
  const c=client=await OwnedEvaluationClient.launch(root,reference,claim,[fixture],undefined,{nativeGlass:'disabled'});
  let target=await c.mount(fixture); await c.frame(target);
  const act=async(a:OwnedAction, onDispatch?:()=>void, notBefore=0)=>{
    const before=await c.inspect(target);
    // Only a refused printable keystroke can be reissued. No submit or click retry.
    for(let attempt=0;;attempt++) {
      const now=attempt?await c.inspect(target):before;
      assert.equal(now.inputValue,before.inputValue);
      for(const key of ['surfaceGeneration','windowGeneration','targetGeneration','appViewVariant']) assert.equal(now.targetIdentity[key],before.targetIdentity[key]);
      if (performance.now()<notBefore) await Bun.sleep(notBefore-performance.now());
      try{onDispatch?.();return await c.act(target,a,now.targetIdentity);}catch(e){
        if(!(e instanceof DriverCommandRefused)||e.code!=='stale_target_identity'||a.type!=='key'||!a.text||attempt>=3)throw e;
        await c.frame(target);
      }
    }
  };
  let gaps:number[]=[],deliveryGaps:number[]=[];const typingTrials:any[]=[];report.typingTrials=typingTrials;
  let queryCommitFrame:Awaited<ReturnType<typeof c.captureFrame>>|undefined;
  for(let trial=0;trial<3;trial++) {
  report.phase='type-before-aim';
  gaps=[];deliveryGaps=[];let t=0, typed='';const keyRequests:Record<string,unknown>[]=[];
  const initialState=await c.inspect(target);assert.equal(initialState.inputValue,typed);
  let expected=initialState.targetIdentity;
  // The extra empty-place proof uses actual printable keys with no pacing
  // delay. Its measured gaps are disclosed but never qualify a timed cell.
  if(pacedChat){
    // Only literal c/h/a/t keys are permitted. Actual monotonic delivery is
    // sampled after final identity/focus/prefix validation, immediately before
    // GPUI handles each key. The outer protocol round trip is not a keystroke.
    const result=await c.design({operation:'fixtureControl',target,expected,
      control:{family:'oneWindow',operation:'typeChatAtCadence',intervalMs:pace as 30|60|120}});
    assert.ok(result.operation==='fixtureControl' && result.ok && result.actionReceipt.dispatchCompleted);
    const obs=result.observation as {kind:string;clock:string;intervalMs:number;deliveries:{index:number;length:number;scheduledUs:number;sentUs:number;deliveredUs:number;confirmedUs:number;refusedBeforeDelivery:number}[]};
    assert.equal(obs.kind,'ownedPacedChat');assert.equal(obs.clock,'monotonic-before-gpui-delivery');
    assert.equal(obs.intervalMs,pace);assert.equal(obs.deliveries.length,4);
    for(const [i,k] of obs.deliveries.entries()){
      assert.equal(k.index,i);assert.equal(k.length,i+1);
      for(const us of [k.scheduledUs,k.sentUs,k.deliveredUs,k.confirmedUs])assert.ok(Number.isSafeInteger(us)&&us>=0);
      assert.equal(k.scheduledUs,obs.deliveries[0].sentUs+i*pace*1000);
      assert.ok(k.scheduledUs<=k.sentUs && k.sentUs<=k.deliveredUs && k.deliveredUs<=k.confirmedUs);
      assert.ok(Number.isInteger(k.refusedBeforeDelivery) && k.refusedBeforeDelivery>=0 && k.refusedBeforeDelivery<=2);
      if(i){const prev=obs.deliveries[i-1];assert.ok(k.sentUs>=prev.confirmedUs);
        gaps.push((k.sentUs-prev.sentUs)/1000);deliveryGaps.push((k.deliveredUs-prev.deliveredUs)/1000);}
      keyRequests.push({...k});
    }
    typed=input;
  } else for (const ch of input) {
    const deadline=t?t+pace:0;
    for(let attempt=0;;attempt++) {
      if(performance.now()<deadline) await Bun.sleep(deadline-performance.now());
      const sent=performance.now();
      try {
        // Chain each successful production action's post-state into the next
        // key. Do not put a full state read in the 30ms inter-key critical path.
        const response=await c.act(target,{type:'key',key:ch,text:ch},expected);
        keyRequests.push({index:typed.length,roundTripMs:performance.now()-sent,refused:false});
        expected=response.actionReceipt?.after; assert.ok(expected,'missing key post-state');
        if(t)gaps.push(sent-t);t=sent;typed+=ch;break;
      } catch(e) {
        if(!(e instanceof DriverCommandRefused)||e.code!=='stale_target_identity'||attempt>=3)throw e;
        keyRequests.push({index:typed.length,roundTripMs:performance.now()-sent,refused:true});
        const current=await c.inspect(target);assert.equal(current.inputValue,typed);
        for(const key of ['surfaceGeneration','windowGeneration','targetGeneration','appViewVariant']) assert.equal(current.targetIdentity[key],expected[key]);
        expected=current.targetIdentity;
      }
    }
  }
  if(unpacedKeys)queryCommitFrame=await c.captureFrame(target,true);
  const typedState=queryCommitFrame?.state??await c.inspect(target);
  assert.equal(typedState.inputValue,input);assert.equal(typedState.oneWindow.inputWords,input);
  assert.equal(typedState.oneWindow.view,null);assert.deepEqual(typedState.searchObservation.dispatch,initialState.searchObservation.dispatch);
  const inBounds=(gap:number)=>Math.abs(gap-pace)<=Math.max(10,pace*.2);
  const valid=gaps.every(inBounds) && (!pacedChat || (deliveryGaps.length===3&&deliveryGaps.every(inBounds)));
  typingTrials.push({query:typedState.searchObservation.query,observedKeyGapsMs:[...gaps],deliveredKeyGapsMs:pacedChat?[...deliveryGaps]:null,keyRequests,withinCadence:unpacedKeys?null:valid});
  // Qualify the input schedule BEFORE recording aim or releasing a source.
  // A missed cadence on the serialized transport is an unused preparation,
  // expressly retained above. A fresh mount on the warmed transport may try
  // again. Once aim is taken, no dispatch, timing or product failure is retried.
  if(valid || mode==='sampled-video')break;
  assert.ok(trial<2,`could not realize ${pace}ms key spacing on three independent preparations`);
  // Retire *only* this unused input preparation, before aim. A pending Jev
  // answer can advance the presentation revision between getState and unmount.
  // Observe the answer rather than guessing a newer identity or retrying close.
  report.phase='retire-unused-typing';
  let unused=await c.captureFrame(target,false);const settleBy=performance.now()+2500;
  while(unused.state.oneWindow.jevRows.some((slot:any)=>slot?.stale)) {
    assert.ok(performance.now()<settleBy,'discarded preparation never settled');
    unused=await c.captureFrame(target,false);
  }
  assert.equal(unused.state.inputValue,input);
  assert.deepEqual(unused.state.searchObservation.query,typedState.searchObservation.query);
  assert.deepEqual(unused.state.searchObservation.dispatch,initialState.searchObservation.dispatch);
  for(const key of ['windowId','windowGeneration','appViewVariant','targetGeneration','surfaceGeneration','themeRevision'] as const)
    assert.equal(unused.frame.target[key],typedState.targetIdentity[key]);
  typingTrials[trial].retiredAfterPublication=unused.state.searchObservation.publication;
  await c.unmount(target,unused.frame.target);
  target=await c.mount(fixture);await c.frame(target);
  }
  report.observedKeyGapsMs=gaps;report.deliveredKeyGapsMs=pacedChat?deliveryGaps:null;
  const capture=async(name:string,pixels=true,observed?:Awaited<ReturnType<typeof c.captureFrame>>)=>{
    const f=observed??await c.captureFrame(target,pixels);
    if (pixels) {
      assert.ok(f.snapshot.capture?.pngBase64);
      writeFileSync(join(claim.root,name+'.png'),Buffer.from(f.snapshot.capture.pngBase64,'base64'),{flag:'wx'});
    }
    // Fixture-owned readback paired with those exact pixels. Keep the row bindings
    // even on a red run so a missing row can be distinguished from a truncated query.
    const observation=f.state.searchObservation;
    writeFileSync(join(claim.root,name+'.json'), JSON.stringify({frame:f.frame,view:f.state.targetIdentity.appViewVariant,
      input:f.state.inputValue,publication:observation?.publication,revision:observation?.resultRevision,
      rows:observation?.committedRows,observed:f.elements.elements.filter((e:any)=>e.role==='row').map((e:any)=>({id:e.semanticId,status:e.statusKind,selected:e.selected})),
      total:f.elements.totalCount,truncated:f.elements.truncated,enter:f.state.oneWindow.enter,jev:f.state.oneWindow.jevRows,
      dispatch:observation?.dispatch},null,2),{flag:'wx'});
    return f;
  };
  // An intentional ⌘3 aim starts when its action is fresh and actually on
  // screen. The typed-before-settle case is a separate refusal, not success.
  if(route==='digit') {
    const end=performance.now()+2500;
    for(;;) {
      const s=await c.inspect(target), v=s.oneWindow.jevRows[2];
      assert.equal(s.inputValue,input);
      if(v?.key && !v.stale)break;
      assert.ok(performance.now()<end,'no fresh third shortcut');
      await c.frame(target);
    }
    // Numbered actions can append below the fold. Use normal keyboard reveal
    // BEFORE aim and leave a DIFFERENT row highlighted: a mistaken dispatch
    // of ordinary Enter must not be able to satisfy the shortcut proof.
    let moves=0;let keyAtStart:string|undefined;
    for(;;) {
      const f=await c.captureFrame(target,false), obs=f.state.searchObservation;
      const third=obs.committedRows.find((r:any)=>r.stableKey==='jev/slot/2');
      const slot=f.state.oneWindow.jevRows[2];
      assert.equal(f.state.inputValue,input);assert.ok(third?.activatable && slot?.key && !slot.stale);
      keyAtStart??=slot.key;assert.equal(slot.key,keyAtStart,'numbered binding changed during reveal');
      const visible=(paintNodes(f.layout).find(n=>n.name==='list-row:'+third.semanticId)?.visible?.h??0)>=10;
      if(visible && obs.selectedSemanticId!==third.semanticId)break;
      assert.ok(moves<=obs.committedRows.length,'numbered action did not become visible');
      const direction=obs.selectedOrdinal<third.selectableOrdinal?1:-1;
      await c.act(target,{type:'key',key:direction===1?'down':'up'},f.frame.target);
      const moved=await c.inspect(target);
      assert.equal(moved.searchObservation.selectedOrdinal,obs.selectedOrdinal+direction,'counted reveal moved to another row');
      moves++;
    }
    report.navigationBeforeNumberedAim=moves;
  }
  report.phase='capture-aim';
  const seen=await capture('01-aim',!timed,queryCommitFrame);
  const discoveredAt=performance.now(); let aimedAt=discoveredAt;
  const baseline=checkPaintedQuery(seen);
  assert.equal(seen.state.inputValue,input);
  const rows=seen.state.searchObservation.committedRows.filter((r:any)=>r.selectable);
  const initial=rows.findIndex((r:any)=>r.semanticId===baseline.selected);
  assert.ok(initial>=0);
  const row=route==='digit' ? rows.find((r:any)=>r.stableKey==='jev/slot/2') : rows[initial+(route==='enter'?0:1)];
  assert.ok(row?.activatable,'fixture needs an activatable row at the counted position');
  const box=paintNodes(seen.layout).find(n=>n.name==='list-row:'+row.semanticId)?.visible;
  assert.ok(box && box.h>=10,'aimed row must be visibly painted');
  report.aim=route==='digit'?{shortcut:3,jev:seen.state.oneWindow.jevRows[2]}:{semanticId:row.semanticId,stableKey:row.stableKey,box};
  if(route==='down') await act({type:'key',key:'down'});
  if(route==='pointer') {
    report.phase='move-pointer';
    for(let attempt=0;;attempt++) {
      const f=await c.captureFrame(target,false);
      assert.equal(f.state.inputValue,input);
      const same=f.state.searchObservation.committedRows.find((r:any)=>r.semanticId===row.semanticId);
      assert.equal(same?.contentFingerprint,row.contentFingerprint);
      assert.deepEqual(paintNodes(f.layout).find(n=>n.name==='list-row:'+row.semanticId)?.visible,box);
      try {
        await c.act(target,{type:'gpuiEvent',frame:f.frame,event:{type:'mouseMove',x:box.x+box.w/2,y:box.y+box.h/2}},f.frame.target); break;
      } catch(e) {
        // Only a pre-dispatch refusal of a mouse *move* is re-observed. Never retry a click.
        if(!(e instanceof DriverCommandRefused)||e.code!=='stale_target_identity'||attempt>=2)throw e;
      }
    }
  }
  report.phase='catalogue-completion';
  const preRelease = route==='down' || route==='pointer' ? await c.captureFrame(target,false) : seen;
  const pre=checkPaintedQuery(preRelease);
  if(route==='pointer') {
    // Hover first, then aim from the frame that actually painted the resting
    // pointer. Still dispatch at the ORIGINAL coordinate, not a fresh lookup.
    assert.deepEqual(paintNodes(preRelease.layout).find(n=>n.name==='list-row:'+row.semanticId)?.visible,box);
    aimedAt=performance.now();
  }
  const before=preRelease.state.searchObservation.publication;
  // Release the fixture against the observed, painted target. A second getState
  // is not the frame the user aimed at, and adds a race with live publication.
  const releaseTarget=preRelease.frame.target;
  const assertOriginalAim=(frame:typeof preRelease)=>{
    const obs=frame.state.searchObservation, offered=obs.committedRows.find((r:any)=>r.semanticId===row.semanticId);
    assert.equal(frame.state.inputValue,input); assert.deepEqual(obs.query,preRelease.state.searchObservation.query);
    assert.ok(offered?.activatable); assert.equal(offered.stableKey,row.stableKey);
    assert.equal(offered.contentFingerprint,row.contentFingerprint);
    assert.deepEqual(paintNodes(frame.layout).find(n=>n.name==='list-row:'+row.semanticId)?.visible,box);
  };
  assertOriginalAim(preRelease);
  let releaseSequence=before.sequence;
  const finish=(frame:typeof preRelease)=>c.design({operation:'fixtureControl',target,expected:frame.frame.target,
    control:{family:'oneWindow',operation:'finishAppIndex'}});
  report.releaseTarget=releaseTarget;
  if(releaseSchedule!=='immediate') {
    if(unpacedKeys)assert.ok(preRelease.state.oneWindow.jevRows.length>0 &&
      preRelease.state.oneWindow.jevRows.every((r:any)=>r?.key===null && r.title===null && r.stale===false),
      'the original sampled places must be genuinely empty');
    else assert.ok(preRelease.state.oneWindow.jevRows.some((r:any)=>r?.stale),'the initial frame must precede the Jev answer');
    const deadline=performance.now()+2500;
    let current=await c.captureFrame(target,false);
    while(current.state.searchObservation.publication.sequence===before.sequence && performance.now()<deadline)
      current=await c.captureFrame(target,false);
    assert.equal(current.state.searchObservation.publication.reason,'jev_answer','the scheduled interleaving was not observed');
    assert.equal(current.state.searchObservation.publication.sequence,before.sequence+1);
    // Intentionally submit the PRE-publication *fixture-control* identity once:
    // the host must refuse it. Never submit a stale user action for this proof.
  }
  try {
    assert.ok((await finish(preRelease)).ok,'catalogue completion refused');
  } catch(e) {
    // validate_expected runs before begin_action and before any fixture effect.
    // The one permitted recovery is a single independently observed Jev answer
    // that won this race. No unknown outcome, actual release, click, activation,
    // changed aim or timing failure is retried. The original deadline still runs.
    if(!(e instanceof DriverCommandRefused)||e.code!=='stale_target_identity') throw e;
    const current=await c.captureFrame(target,false), obs=current.state.searchObservation;
    report.releaseRefusal={code:e.code,requestId:e.requestId,expected:releaseTarget,observed:current.frame.target,
      query:obs.query,publication:obs.publication,selected:obs.selectedSemanticId,reissued:false};
    assert.equal(obs.publication.reason,'jev_answer','unaccounted publication before catalogue release');
    assert.equal(obs.publication.sequence,before.sequence+1,'not exactly one intervening publication');
    for(const key of ['windowId','windowGeneration','appViewVariant','targetGeneration','surfaceGeneration','themeRevision'] as const)
      assert.equal(current.frame.target[key],releaseTarget[key],`different ${key} before catalogue release`);
    assertOriginalAim(current); const checked=checkPaintedQuery(current);
    assert.deepEqual(checked.rows.slice(0,pre.rows.length),pre.rows); assert.equal(checked.selected,pre.selected);
    checkUnmovedPlaces(preRelease,current);
    assert.deepEqual(obs.dispatch,preRelease.state.searchObservation.dispatch,'an action already ran');
    const reservedFills:string[]=[];
    for(const old of preRelease.state.searchObservation.committedRows.filter((r:any)=>r.activatable)) {
      const same=obs.committedRows.find((r:any)=>r.semanticId===old.semanticId);
      assert.ok(same?.activatable); assert.equal(same.stableKey,old.stableKey);
      if(same.contentFingerprint!==old.contentFingerprint) {
        assert.ok(blankReadingMayFill(old,same,preRelease.state.oneWindow.jevRows,current.state.oneWindow.jevRows,row.semanticId),
          `a previously offered action changed before release: ${old.stableKey}`);
        reservedFills.push(old.stableKey);
      }
    }
    report.witnessedReservedFills=reservedFills;
    if(route==='pointer')assert.equal(obs.scroll?.hoveredSemanticId??null,preRelease.state.searchObservation.scroll?.hoveredSemanticId??null);
    if(route==='digit')assert.deepEqual(current.state.oneWindow.jevRows[2],seen.state.oneWindow.jevRows[2]);
    releaseSequence=obs.publication.sequence;
    (report.releaseRefusal as {reissued:boolean}).reissued=true;
    assert.ok((await finish(current)).ok,'freshly witnessed catalogue completion refused');
  }
  if(releaseSchedule!=='immediate')assert.equal((report.releaseRefusal as {reissued?:boolean}|undefined)?.reissued,true,
    'the host did not enforce and revalidate the witnessed stale fixture-control expectation');
  if(unpacedKeys)assert.ok((report.witnessedReservedFills as string[]).length>0,'no initially empty reservation actually acquired content');
  report.releaseAcceptedMs=performance.now()-aimedAt;
  // Readback can consume much of the reaction window. Observe immediately;
  // when a frame arrives early, schedule the next one using its measured cost.
  // Grade every frame. No release or input is repeated to hit the deadline.
  const violations:string[]=[];report.violations=violations;
  const recordCheck=(fn:()=>void)=>{try{fn();}catch(e){violations.push(e instanceof Error?e.message.split('\n')[0]:String(e));}};
  const checkQuotes=(f:typeof seen)=>{for(const reading of f.state.oneWindow.jevRows)if(reading?.key==='down:model'){
    const chars=Array.from(input.trim());const quoted=chars.length>44?chars.slice(0,43).join('')+'…':chars.join('');
    recordCheck(()=>assert.equal(reading.title,'Ask the model: “'+quoted+'”','old words in Ask the model'));
  }};
  const deliveryFrames:Record<string,unknown>[]=[];report.deliveryFrames=deliveryFrames;
  let settled:typeof seen, filmed:typeof seen|undefined, takeStill=false;checkQuotes(seen);
  for(;;){
    // In the explicitly unpaced empty-place replay the PNG itself can take
    // longer to return than a provider takes to publish. Observe *each* frame
    // while the independent sources settle, then join one still to one final
    // lightweight observation. There is still exactly one user activation.
    const pixels=!timed && (!unpacedKeys || takeStill);
    const started=performance.now();settled=await c.captureFrame(target,pixels);
    const cost=performance.now()-started, observation=settled.state.searchObservation;
    const after=checkPaintedQuery(settled);
    assert.ok(observation.publication.sequence>releaseSequence,'no publication after accepted catalogue release');
    recordCheck(()=>assert.deepEqual(after.rows.slice(0,baseline.rows.length),baseline.rows,'changed an already painted row'));
    recordCheck(()=>{report.unchangedPaintedTargets=checkUnmovedPlaces(preRelease,settled);});
    checkQuotes(settled); assertOriginalAim(settled);
    assert.equal(after.selected,pre.selected,'arrival retargeted the highlight');
    if(route==='pointer'){
      const beforeHover=preRelease.state.searchObservation.scroll?.hoveredSemanticId??null;
      const afterHover=observation.scroll?.hoveredSemanticId??null;
      assert.ok(afterHover===null || afterHover===beforeHover,'publication retargeted hover without pointer movement');
      report.stationaryPointer={beforeHover,afterHover,selectionUnchanged:true};
    }
    if(route==='down')assert.equal(after.selected,row.semanticId,'Down did not land on the counted row');
    if(route==='digit'){
      const slot=seen.state.oneWindow.jevRows[2];assert.ok(slot?.key && !slot.stale,'stale shortcut must not be activated');
      assert.deepEqual(settled.state.oneWindow.jevRows[2],slot,'shortcut target changed');
    }
    const elapsed=performance.now()-aimedAt;
    deliveryFrames.push({frame:settled.frame.target.frameGeneration,costMs:cost,elapsedMs:elapsed,sequence:observation.publication.sequence});
    if(unpacedKeys){
      const ow=settled.state.oneWindow, providers=observation.providers;
      const idle=ow.jevSettled===true && ow.enterArmed===false && observation.pending===false &&
        providers.desired.length===0 && providers.runs.length>0 && providers.runs.every((r:any)=>r.terminal!=null);
      Object.assign(deliveryFrames[deliveryFrames.length-1],{pixels,idle,armed:ow.enterArmed,providerStates:providers.runs.map((r:any)=>[r.source,r.terminal])});
      assert.ok(elapsed<4500 && deliveryFrames.length<100,'supplemental sampled offer did not settle');
      if(filmed){
        assert.ok(idle,'the filmed offer is no longer settled');
        const old=filmed.frame.target, current=settled.frame.target;
        report.filmedAndFinal={filmed:old,final:current};
        for(const k of ['windowId','windowGeneration','appViewVariant','targetGeneration','surfaceGeneration','dataGeneration','presentationRevision','themeRevision'] as const)
          assert.equal(current[k],old[k],`filmed offer changed before Return: ${k}`);
        assert.deepEqual(observation.committedRows,filmed.state.searchObservation.committedRows);
        assert.deepEqual(observation.dispatch,preRelease.state.searchObservation.dispatch);
        checkUnmovedPlaces(filmed,settled);
        assert.deepEqual(violations,[],'changed offer before sampled Return');
        break;
      }
      if(pixels){assert.ok(idle);filmed=settled;takeStill=false;await capture('02-after-publication',true,filmed);}
      else if(idle)takeStill=true;else await Bun.sleep(15);
      continue;
    }
    if(!timed || elapsed>=150)break;
    assert.ok(deliveryFrames.length<12,'no timely completed observation');
    await Bun.sleep(Math.max(0,150-elapsed-cost));
  }
  if(!unpacedKeys)await capture('02-after-publication',!timed,settled);
  report.publication=settled.state.searchObservation.publication;report.postPublicationFrameMs=performance.now()-aimedAt;
  // Send against the frame just graded. A later UI change must refuse rather
  // than replacing its identity with a newly inspected action target.
  const markReaction=()=>{const at=performance.now(); report.reactionMs=at-aimedAt; report.discoveryToDispatchMs=at-discoveredAt;
    if(timed)assert.ok(at-aimedAt>=150 && at-aimedAt<=250,`invalid reaction schedule before dispatch (${(at-aimedAt).toFixed(1)}ms)`);};
  report.phase='activate';
  if(route==='pointer') {
    // Aim at the OLD painted point, not a newly located element's centre. A second
    // ordinary click activates the selected row. Never retry an unknown submit.
    const pointerEvents:Record<string,unknown>[]=[];report.pointerEvents=pointerEvents;
    for(let i=0;i<2;i++) {
      const f=i===0?settled:await c.captureFrame(target,false);
      assertOriginalAim(f);
      const attempt:Record<string,unknown>={click:i+1,expected:f.frame.target,frameId:f.frame.frameId};pointerEvents.push(attempt);
      if(i===0)markReaction();
      try {
        const result=await c.act(target,{type:'gpuiEvent',frame:f.frame,event:{type:'mouseClick',button:'left',x:box.x+box.w/2,y:box.y+box.h/2}},f.frame.target);
        attempt.completed=result.actionReceipt.dispatchCompleted;attempt.after=result.actionReceipt.after;
      } catch(e) {
        // Keep a refusal attributable to the first or second click. Read only:
        // never try another click based on an ambiguous or refused outcome.
        if(e instanceof DriverCommandRefused){
          const now=await c.inspect(target);attempt.code=e.code;attempt.requestId=e.requestId;
          attempt.observed=now.targetIdentity;attempt.publication=now.searchObservation.publication;
          attempt.currentDispatch=now.searchObservation.dispatch;
        }
        throw e;
      }
      if(i===0)assert.equal((await c.inspect(target)).searchObservation.selectedSemanticId,row.semanticId);
    }
  } else {
    const action:OwnedAction=route==='agent'?{type:'select',semanticId:row.semanticId,submit:true}:
      {type:'key',key:route==='digit'?'3':'enter',...(route==='digit'?{modifiers:['cmd']}:{})};
    markReaction();await c.act(target,action,settled.frame.target);
  }
  const ran=await capture('03-dispatched',!timed);
  if(route==='digit') {
    const slot=seen.state.oneWindow.jevRows[2]; assert.ok(slot?.key);
    assert.equal(ran.state.oneWindow.lastRun?.key,slot.key);
    assert.equal(ran.state.targetIdentity.appViewVariant,'DayPage','offline ⌘3 must actually open the note');
  } else {
    const dispatch=ran.state.searchObservation.dispatch;
    report.dispatch=dispatch;assert.equal(dispatch?.stableKey,row.stableKey,'wrong or absent dispatch');
    assert.equal(dispatch.contentFingerprint,row.contentFingerprint,'changed dispatch payload');
    assert.equal(dispatch.status,'completed','a matched request or refusal is not completed activation');
  }
  report.activationVerified=true;
  report.phase='grade-all-invariants';
  assert.deepEqual(violations,[],'list stability violations during the verified activation');
  if(timed) {
    report.phase='grade-timing';
    const reaction=Number(report.reactionMs);
    assert.ok(gaps.every(gap=>Math.abs(gap-pace)<=Math.max(10,pace*.2)),`invalid typing schedule (${gaps.map(gap=>gap.toFixed(1))}ms; requested ${pace})`);
    if(pacedChat)assert.ok(deliveryGaps.length===3 && deliveryGaps.every(gap=>Math.abs(gap-pace)<=Math.max(10,pace*.2)),`invalid GPUI delivery schedule (${deliveryGaps.join(',')}ms)`);
    assert.ok(reaction>=150 && reaction<=250,`invalid reaction schedule (${reaction.toFixed(1)}ms)`);
  }
} catch(e) {failure=e;if(e instanceof DriverLifecycleError)cleanup=e.cleanup;}
finally {
  if(client)cleanup=await client.close();cleanup=finalizeManagedTask(task,cleanup).cleanup;
  if(cleanup.closed && client && client.driver.sessionDir.startsWith(claim.root+'/'))rmSync(client.driver.sessionDir,{recursive:true,force:true});
  writeFileSync(join(claim.root,'aim.json'),JSON.stringify({...report,closed:cleanup.closed,error:failure?String(failure):null},null,2),{flag:'wx'});
}
if(failure)throw failure;assert.ok(cleanup.closed);
