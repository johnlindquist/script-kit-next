import assert from 'node:assert/strict';
import {mkdtempSync, writeFileSync, rmSync} from 'node:fs';
import {join} from 'node:path';
import { DriverCommandRefused } from '../../devtools/driver.ts';
import type { OwnedEvaluationClient, OwnedFrameCapture } from '../../devtools/lib/owned-evaluation.ts';

const cases = [
  ['prompt.arg','ArgPrompt','Choices','Choice actions','down'],
  ['prompt.select','SelectPrompt','Selection','Marked choices','space'],
  ['prompt.path','PathPrompt','Paths','Path actions','down'],
] as const;
export const sdkTabFixtures = [...cases.map(([id])=>id),'main.file-search-full'];

function tab(f: OwnedFrameCapture, label: string) {
  const matches=f.elements.elements.filter((e:any)=>e.role==='tab' && e.text===label);
  assert.equal(matches.length,1,`expected exactly one ${label} tab`);
  return matches[0];
}

/** Change the concrete choice/marks/path, refuse its old control even with a
 * fresh window revision, then stage the new one. No script callback or native
 * file action is executed. Esc must restore that same subject in the prompt. */
export async function checkSdkTabs(client: OwnedEvaluationClient, evidence: any) {
  evidence.sdk=[];
  for(const [fixture,variant,browse,actions,key] of cases) {
    evidence.phase=`${fixture}:mount`;
    const w=await client.mount(fixture);await client.frame(w);
    const before=await client.captureFrame(w,false);
    assert.equal(before.state.targetIdentity.appViewVariant,variant);
    assert.equal(tab(before,browse).selected,true);
    const old=tab(before,actions).semanticId;
    const keyResult=await client.act(w,{type:'key',key},before.frame.target);
    assert.notEqual(keyResult.actionReceipt?.effect?.kind,'submissionDelivered');
    const changed=await client.captureFrame(w,false);
    const fresh=tab(changed,actions).semanticId;
    assert.notEqual(fresh,old,`subject did not change on ${key} in ${fixture}`);
    const pick=async(id:string)=>client.act(w,{type:'select',semanticId:id,submit:false},(await client.inspect(w)).targetIdentity);
    evidence.phase=`${fixture}:old-pick`;
    let refusal:string|undefined;
    try {await pick(old);} catch(e) {if(!(e instanceof DriverCommandRefused))throw e;refusal=e.code;}
    assert.ok(refusal && ['selection_not_found','view_tab_stale_or_unavailable'].includes(refusal),`stale tab not refused: ${refusal}`);
    const refused=await client.captureFrame(w,false);assert.equal(tab(refused,browse).selected,true);
    const picked=await pick(fresh);assert.notEqual(picked.actionReceipt?.effect?.kind,'submissionDelivered');
    evidence.phase=`${fixture}:panel`;
    const panel=await client.captureFrame(w,false);
    assert.equal(panel.state.targetIdentity.appViewVariant,variant);assert.equal(tab(panel,actions).selected,true);
    const controls=panel.elements.elements.filter((e:any)=>e.role==='row' && e.semanticId.startsWith('staged-action:'));
    assert.ok(controls.length>0,`no staged actions for ${fixture}`);
    assert.equal(panel.state.oneWindow.chatStagedPartCount??0,0);
    await client.act(w,{type:'key',key:'escape'},panel.frame.target);
    const back=await client.captureFrame(w,false);
    assert.equal(back.state.targetIdentity.appViewVariant,variant);assert.equal(tab(back,browse).selected,true);
    assert.equal(tab(back,actions).semanticId,fresh,'Back changed the bound prompt subject');
    if(fixture==='prompt.arg') {
      await pick(tab(back,'This script').semanticId);const script=await client.captureFrame(w,false);
      assert.equal(tab(script,'This script').selected,true);assert.equal(script.state.targetIdentity.appViewVariant,variant);
      assert.ok(script.elements.elements.some((e:any)=>e.role==='row' && e.text==='Show script location'));
      assert.equal(script.state.oneWindow.chatStagedPartCount??0,0);evidence.scriptContextOffered=true;
    }
    evidence.sdk.push({fixture,variant,refusal,actions:controls.length,browseRestored:true,submission:false});
    await client.unmount(w);
  }
  evidence.phase='browsed-directory';
  const dir=mkdtempSync(join(client.driver.sessionDir,'folder-context-')); // never a user's Finder directory
  try {
    writeFileSync(join(dir,'only-here.txt'),'owned directory fixture\n');
    const w=await client.mount('main.file-search-full');await client.frame(w);
    const act=async(a:any)=>client.act(w,a,(await client.inspect(w)).targetIdentity);
    await act({type:'setInput',text:dir+'/'}); const browse=await client.captureFrame(w,false);
    const bound=tab(browse,'Folder');
    const expected=browse.elements.elements.find((e:any)=>e.semanticId==='input:file-search-input')?.content?.value;
    assert.equal(browse.state.inputValue,dir+'/');assert.ok(expected?.fingerprint);
    await act({type:'select',semanticId:bound.semanticId,submit:false});const panel=await client.captureFrame(w,false);
    assert.equal(tab(panel,'Folder').selected,true);assert.equal(panel.state.targetIdentity.appViewVariant,'FileSearchView');
    const show=panel.elements.elements.find((e:any)=>e.text==='Show folder path' && e.role==='row');assert.ok(show);
    await act({type:'select',semanticId:show.semanticId,submit:false});await act({type:'key',key:'enter'});
    const result=await client.captureFrame(w,false);assert.equal(result.state.oneWindow.view,'answer');
    const card=result.elements.elements.find((e:any)=>e.semanticId==='answer:card');assert.ok(card,'folder did not produce a one-line answer card');assert.equal(card.content?.text?.fingerprint,expected.fingerprint);
    evidence.browsedFolderMatched=true;await client.unmount(w);
  } finally {rmSync(dir,{recursive:true,force:true});}
}
