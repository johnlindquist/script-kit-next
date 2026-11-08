import assert from 'node:assert/strict';
import {readFileSync,writeFileSync} from 'node:fs';
import {join} from 'node:path';
import type {OwnedEvaluationClient} from '../../devtools/lib/owned-evaluation.ts';

// Only owned local main-view fixtures. Opening an item, changing a permission,
// starting a migration or launching an external app is not part of this check.
const mounts = ['script-list','about','clipboard-history','app-launcher','window-switcher','browser-tabs','file-search-mini','file-search-full','profile-search','theme-chooser','emoji-picker','script-issues','sdk-reference','tips','script-template-catalog','browse-kits','installed-kits','process-manager','search-ai-presets','settings','permissions-wizard','favorites-browse','current-app-commands','browser-history','notes-browse'];
const scriptPrompts=['arg','mini','micro','div','form','editor','select','path','env','drop','template','chat','term','naming','webcam'].map(k=>`prompt.${k}`);
export const chromeFixtures=[...mounts.map(name=>`main.${name}`),'main.migrate-v1','prompt.scratch-pad','prompt.quick-terminal','prompt.create-preset','prompt.creation-feedback','flow.desk.flash','flow.desk.dispatch','flow.desk.lens','flow.session','day-page.today',...scriptPrompts];
export async function checkMountedChrome(c:OwnedEvaluationClient,out:any,proofDir:string){
  out.mountedChrome=[];let baseline:number[]|undefined;
  for(const fixture of chromeFixtures){
    out.phase=`chrome:${fixture}`;const w=await c.mount(fixture);await c.frame(w);
    const f=await c.captureFrame(w,false);const seen=f.layout.components.filter((n:any)=>n.measurementProvenance==='paint-time' && n.visibleBounds?.height>0);
    const bounds=(id:string)=>seen.find((n:any)=>n.name===id)?.bounds;
    const shell=bounds('main-view-input-shell')??bounds('main-view-slot-line');const band=bounds('subject-tab-bar'),head=bounds('main-view-header');
    assert.ok(shell&&band&&head,`missing painted top zone on ${fixture}`);
    const geometry=[shell.y,shell.height,band.y,band.height];
    out.mountedChrome.push({fixture,variant:f.state.targetIdentity.appViewVariant,geometry,height:f.layout.windowHeight,declaredHeight:f.state.oneWindow.heightPx});
    if(!baseline)baseline=geometry;else assert.deepEqual(geometry,baseline,`context/input moved in ${fixture}`);
    assert.equal(band.height,38);assert.ok(shell.y+shell.height<=band.y);assert.equal(band.y+band.height,head.y+head.height);
    if(!scriptPrompts.includes(fixture)) assert.equal(f.layout.windowHeight,f.state.oneWindow.heightPx,`height not settled on ${fixture}`);
    const tabs=f.elements.elements.filter((e:any)=>e.role==='tab');assert.equal(tabs.filter((e:any)=>e.selected).length,1,fixture);
    assert.ok(tabs.every((e:any)=>!!bounds(e.semanticId)),`unpainted semantic tab in ${fixture}`);
    const tile=bounds(tabs.find((e:any)=>e.selected).semanticId),scale=f.snapshot.capture!.width/f.layout.windowWidth;
    const edge=Math.round((band.y+band.height)*scale),xs=[tile.x+6,tile.x+tile.width/2,tile.x+tile.width-6];
    const probes=xs.flatMap(x=>[{x:Math.round(x*scale),y:edge-3},{x:Math.round(x*scale),y:edge+3}]);
    const sampled=await c.probePixels(w,f.frame.target,probes);
    const points=sampled.pixelProbes!;const seams=xs.map((_,i)=>Math.max(...(['r','g','b'] as const).map(ch=>Math.abs(points[2*i][ch]-points[2*i+1][ch]))));
    const alpha=xs.map((_,i)=>Math.abs(points[2*i].a-points[2*i+1].a));
    Object.assign(out.mountedChrome[out.mountedChrome.length-1],{panelEdgeRgbDelta:seams,panelEdgeMaxDelta:Math.max(...seams,...alpha),panelEdgeSamples:points,tabBounds:tile});
    if(['main.about','prompt.arg','prompt.path','prompt.select'].includes(fixture)){const frame=await c.captureFrame(w,true);
      writeFileSync(join(proofDir,`edge-${fixture}.png`),Buffer.from(frame.snapshot.capture!.pngBase64,'base64'),{flag:'wx'});
    }
    if(fixture==='main.emoji-picker') {
      // Category changes are actions on the grid. Never press Return on an emoji.
      out.phase='emoji-category';
      const flags=new Set(readFileSync('src/emoji/emoji_data.tsv','utf8').split('\n')
        .map(line=>line.split('\t')).filter(cols=>cols[2]==='Flags').map(cols=>cols[1]));
      const grid=(fr:any)=>{
        const els=fr.elements.elements, list=els.find((e:any)=>e.semanticId==='list:emoji-results');
        const m=/^(\d+) items$/.exec(list?.text??''); assert.ok(m,'missing emoji grid');
        const names=els.filter((e:any)=>e.semanticId.startsWith('choice:')).map((e:any)=>e.text);
        assert.ok(names.length>0); return {count:Number(m[1]),names};
      };
      // This census also measures 49 other fixtures. Do not spend its retained
      // image allowance on the category test: the dispatch is graded from actual rows.
      const revealed:{name:string;y:number;height:number}[]=[];
      const pick=async(name:string)=>{
        await c.act(w,{type:'key',key:'k',modifiers:['cmd']},(await c.inspect(w)).targetIdentity);
        const offered=await c.captureFrame(w,false), id=`staged-action:emoji:emoji_browse_category:${name}`;
        assert.ok(offered.elements.elements.some((e:any)=>e.semanticId===id&&!e.actionDisabled),`category not offered: ${name}`);
        await c.act(w,{type:'select',semanticId:id,submit:false},offered.frame.target);
        const aimed=await c.captureFrame(w,false);
        assert.ok(aimed.elements.elements.some((e:any)=>e.semanticId===id&&e.selected&&!e.actionDisabled));
        const painted=aimed.layout.components.find((n:any)=>n.name===`list-row:${id}` && n.measurementProvenance==='paint-time');
        assert.ok(painted?.visibleBounds?.width>0 && painted.bounds.height>0 &&
          painted.visibleBounds.y===painted.bounds.y && painted.visibleBounds.height===painted.bounds.height,
          `the selected ${name} action must actually be visible before Return`);
        revealed.push({name,y:painted.visibleBounds.y,height:painted.visibleBounds.height});
        await c.act(w,{type:'key',key:'enter'},aimed.frame.target);
        return grid(await c.captureFrame(w,false));
      };
      const all=grid(f), limited=await pick('Flags');
      assert.ok(limited.count<all.count && limited.names.every((n:string)=>flags.has(n)),'Flags must show actual flag entries only');
      const restored=await pick('all'); assert.deepEqual(restored,all,'All must restore the original grid');
      out.emojiCategory={before:all.count,flags:limited.count,observedFlags:limited.names.length,restored:restored.count,revealed};
    }
    await c.unmount(w);
  }
  const detached=out.mountedChrome.filter((r:any)=>r.panelEdgeMaxDelta>2).map((r:any)=>r.fixture);
  assert.deepEqual(detached,[],'active tab does not join its panel at the measured edge');
}
