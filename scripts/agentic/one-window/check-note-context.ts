import assert from 'node:assert/strict';
import {readFileSync,readdirSync} from 'node:fs';
import {join} from 'node:path';

// Read only a fixture-owned day. An absent day before the first append is normal.
function ownedDays(root:string):Map<string,string> {
  const found=new Map<string,string>();
  function visit(dir:string) {for(const e of readdirSync(dir,{withFileTypes:true})){
    const p=join(dir,e.name);if(e.isDirectory())visit(p); // symlinks are neither directories nor files here
    else if(e.isFile() && /\/brain\/days\/\d{4}-\d{2}-\d{2}\.md$/.test(p))found.set(p,readFileSync(p,'utf8'));
  }}
  visit(root);return found;
}
export async function verifyNoteContext(o:{root:string,noteQuery:string,
  key:(s:string)=>Promise<any>, pick:(id:string)=>Promise<any>, tab:(f:any,label:string)=>string,
  until:(test:(f:any)=>boolean,reason:string)=>Promise<any>}) {
  const {key,pick,tab,until}=o;
  const notes=()=>until(f=>f.state.targetIdentity.appViewVariant==='ScriptList' && f.state.oneWindow.view==='notes','editor did not return to Notes');
  async function runTab(f:any,label:string,command:string) {
    await pick(tab(f,label));
    const panel=await until(f=>f.elements.elements.some((e:any)=>e.role==='tab' && e.selected && e.text===label),`no ${label} panel`);
    assert.equal(panel.state.oneWindow.chatStagedPartCount??0,0);
    const row=panel.elements.elements.find((e:any)=>e.role==='row'&&e.text===command);assert.ok(row,command);
    await pick(row.semanticId);await key('enter');
  }
  await key('escape');await runTab(await notes(),'Today',"Open today's page");
  const day=await until(f=>f.state.targetIdentity.appViewVariant==='DayPage' && f.state.dayPage?.documentIdentityFingerprint,'no day document');
  const old=ownedDays(o.root);
  await key('escape');await runTab(await notes(),'Selected text','Add selection to today’s note');
  const added=await until(f=>f.state.targetIdentity.appViewVariant==='DayPage' && f.state.dayPage?.documentIdentityFingerprint,'selection did not open the chosen day');
  assert.equal(added.state.dayPage.documentIdentityFingerprint,day.state.dayPage.documentIdentityFingerprint);
  const sample=['Cedar','Apple','Cedar'].join('\n');
  const revised=[...ownedDays(o.root)].filter(([k,v])=>v!==(old.get(k)??''));assert.equal(revised.length,1,'expected one changed fixture day');
  const [k,v]=revised[0];assert.equal(v.split(sample).length,(old.get(k)??'').split(sample).length+1,'fixture selection not appended exactly once');
  await key('escape');assert.equal((await notes()).state.oneWindow.inputWords,o.noteQuery);
}
