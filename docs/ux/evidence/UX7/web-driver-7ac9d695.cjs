const { chromium } = require(process.env.PD_MAP_PLAYWRIGHT);
const fs = require('node:fs'), path=require('node:path'), http=require('node:http'), crypto=require('node:crypto');
const out=path.resolve(process.argv[2] || __dirname), seq=path.resolve(process.argv[3] || path.join(out,'input.jsonl'));
fs.mkdirSync(out,{recursive:true});
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const checksum=b=>crypto.createHash('sha256').update(b).digest('hex');
// Compare only the rendered tick digit with known reference glyphs at 1280x720.
const tickGlyphs = ["0e7918427ac382819b96fababf40a3e97c5c22191484f3d94d8098ceb2e0e7d1", "c6f6671b1d608a2e2dc75075cb3a7b827c02dea0b553c27d91abcbb6c336dad5", "5d5f5fccd0c393cf3160c6d204ffbba67d0ec497db37ce4e0b56b25b7eb162fa", "72b4ad11c1fecfe95374801a274fc07fd595dcfca250c66d4162fbedb24fc65b", "3a7a8550e5d73ceb49beb9502f5da1408d265cfa8b7fa354f8d0f7d26ec66cf6"];
const {PNG} = require(path.resolve(process.env.PD_MAP_PLAYWRIGHT,'../playwright-core/lib/utilsBundle.js'));
async function main(){
 const candidate=process.env.PD_UX7_C;
 if(!candidate||!/^([0-9a-f]{40})$/.test(candidate))throw new Error('Supply the complete UX7 candidate in PD_UX7_C');
 const ci=JSON.parse(fs.readFileSync(path.join('artifacts','ux-ci','UX7',candidate,'results.json'),'utf8'));
 if(!['wasm-build','web-build'].every(name=>ci.some(row=>row.name===name&&row.exit===0)))throw new Error('UX7 candidate build pending');
 if(fs.existsSync(path.join(out,'observations.jsonl')))throw new Error('Use a fresh output directory');
 const wasm=checksum(fs.readFileSync('web/dist/pkg_app/sim_app_bg.wasm'));
 if(candidate!=='faacaaa9033752f60af2dfc07019be746e32e6a0'||wasm!=='0a09642c08c5b718c21bff4ee85ba24af1e6d2feb95a8bc16e1008704e89bb12')throw Error('Candidate binding mismatch');
 const revision=require('node:child_process').execFileSync('git',['rev-parse','HEAD'],{encoding:'utf8'}).trim();
 const trackedDiff=require('node:child_process').execFileSync('git',['diff','--name-only',candidate,'--','crates','web','Cargo.lock','Cargo.toml','assets'],{encoding:'utf8'}).trim();
 if(trackedDiff)throw new Error('Candidate source mismatch '+trackedDiff);
 const platform=require('node:os');
 const server=http.createServer((req,res)=>{
  const root=path.resolve('web/dist'), name=new URL(req.url,'http://localhost').pathname;
  if(name==='/favicon.ico'){res.writeHead(204).end();return}
  const f=path.resolve(root,'.'+(name==='/'?'/index.html':name));
  if(!f.startsWith(root+path.sep)||!fs.statSync(f,{throwIfNoEntry:false})?.isFile()){res.writeHead(404).end();return}
  res.setHeader('Content-Type',({'.js':'text/javascript','.wasm':'application/wasm','.html':'text/html','.ttf':'font/ttf','.css':'text/css'})[path.extname(f)]||'application/octet-stream');
  fs.createReadStream(f).pipe(res);
 });
 await new Promise(r=>server.listen(0,'127.0.0.1',r));
 const scale=Number(process.argv[4]||1);
 const browser=await chromium.launch({channel:'chrome',headless:process.env.PD_UX7_HEADED!=='1',args:['--enable-unsafe-swiftshader','--use-angle=swiftshader','--force-device-scale-factor='+scale]});
 const ctx=await browser.newContext({viewport:{width:1280,height:720},deviceScaleFactor:scale});
 const page=await ctx.newPage(), origin='http://127.0.0.1:'+server.address().port;
 const log=s=>{fs.appendFileSync(path.join(out,'observations.jsonl'),JSON.stringify(s)+'\n')};
 log({candidate,checkout:revision,wasm,headed:process.env.PD_UX7_HEADED==='1',browser:browser.version(),os:platform.platform()+' '+platform.release(),cpu:platform.cpus()[0]?.model});
 await page.addInitScript(()=>{
  window.addEventListener('visibilitychange',()=>console.info('UX7_VISIBILITY '+document.visibilityState));
 });
 page.on('console',m=>{if(m.text().startsWith('UX7_VISIBILITY '))log({visibility:m.text().slice(15)})});
 const ready=async()=>{await page.waitForFunction(()=>document.querySelector('#pd-canvas')?.width>=1280&&!!document.querySelector('#pd-canvas').getContext('webgl2'),null,{timeout:15000});await sleep(1100)};
 page.on('console', msg=>{if(msg.type()==='error')log({browser:msg.text()})});
 const errors=[];
 page.on('pageerror',e=>{errors.push(e.message);log({pageerror:e.message})});
 await page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin});
 let allowLeave=true;
 page.on('dialog',async d=>{log({dialog:d.type(),accepted:allowLeave});if(allowLeave)await d.accept();else await d.dismiss()});
 await page.goto(origin);await sleep(650);await page.screenshot({path:path.join(out,'boot.png')});log({boot:await page.locator('body').innerText()});await ready();
 log({origin,scale,wasm:checksum(fs.readFileSync('web/dist/pkg_app/sim_app_bg.wasm')),gl:await page.evaluate(()=>document.querySelector('#pd-canvas').getContext('webgl2').getParameter(0x1f02))});

 fs.writeFileSync(path.join(out,'bad.labcosm'),'{not valid json');
 const click=async(x,y)=>{await page.mouse.move(x,y);await sleep(180);await page.mouse.down();await sleep(95);await page.mouse.up()},frame=async(name)=>page.screenshot({path:path.join(out,name+'.png')});
 await frame('00-main');let index=0;
 try {while(true){
   if(!fs.existsSync(seq)){await sleep(70);continue}
   const lines=fs.readFileSync(seq,'utf8').trim().split(/\r?\n/).filter(Boolean);
   if(index>=lines.length){await sleep(70);continue}
   const [action,...a]=JSON.parse(lines[index++]);log({index,action,args:a});let info;
   if(!["end", "click", "hold", "release", "read", "abort-overwrite", "inspect-saved-worker", "delay-read", "block-open", "edit-file", "layout-reject-write", "world-reject-write", "layout-read", "copy-file", "paste-file", "download", "upload", "paste-text", "compare-world", "compare-files", "key", "text", "wait", "reload-cancel", "reload", "until-tick", "background", "performance", "frame", "move", "wheel", "down", "up", "size"].includes(action))throw new Error('Unknown action '+action);
   if(action==='end'){
    const fatal=await page.locator('#wasm-fatal-overlay').isVisible();
    if(wasm!==checksum(fs.readFileSync('web/dist/pkg_app/sim_app_bg.wasm')))throw new Error('Candidate bundle changed');
    log({finished:index,fatal,pageErrors:errors});
    if(fatal||errors.length)throw new Error('Runtime signalled a fatal error');
    break;
   }
   if(action==='click'){ await page.mouse.move(a[0],a[1]);await sleep(130);await page.mouse.click(a[0],a[1],{button:(typeof a[2]==='string'?a[2]:a[2]?.button)||'left'});}
   if(action==='hold')await page.keyboard.down(a[0]);
   if(action==='release')await page.keyboard.up(a[0]);
   if(action==='read'){
    const dbinfo=await page.evaluate(async()=>{const names=await indexedDB.databases();if(!names.length)return null;
      const db=await new Promise((r,x)=>{const q=indexedDB.open(names[0].name);q.onsuccess=()=>r(q.result);q.onerror=()=>x(q.error)});
      const result={};for(const store of Array.from(db.objectStoreNames)){result[store]=await new Promise((r,x)=>{const q=db.transaction([store],'readonly').objectStore(store).getAll();q.onsuccess=()=>r(q.result);q.onerror=()=>x(q.error)})};db.close();return result;});
    fs.writeFileSync(path.join(out,a[0]+'.json'),JSON.stringify(dbinfo,null,2));
    info={index:dbinfo?.index,hashes:dbinfo?.slots.map(x=>checksum(x))};
   }
   if(action==='abort-overwrite')await page.evaluate(()=>{const proto=IDBObjectStore.prototype, original=proto.put;proto.put=function(...a){const req=original.apply(this,a);if(this.name==='slots'){proto.put=original;const tx=this.transaction;req.addEventListener('success',()=>tx.abort(),{once:true})}return req}});
   if(action==='inspect-saved-worker'){
    const db=JSON.parse(fs.readFileSync(path.join(out,a[0]+'.json'),'utf8'));
    const slot=JSON.parse(db.slots[0]), pos=slot.snapshot.world.workers[0].pos;
    await click(Math.round(365+78.3*pos.x),Math.round(187+78.3*pos.y));
    info={pos,job:slot.snapshot.world.workers[0].cur_job.id};
   }
   if(action==='delay-read')await page.evaluate(ms=>{
    const proto=IDBDatabase.prototype, original=proto.transaction;
    proto.transaction=function(...args){
     const tx=original.apply(this,args);
     if(args[1]==='readonly'&&Array.from(tx.objectStoreNames).includes('slots')){
      proto.transaction=original;
      const desc=Object.getOwnPropertyDescriptor(IDBTransaction.prototype,'oncomplete');
      Object.defineProperty(tx,'oncomplete',{set(fn){desc.set.call(tx,ev=>setTimeout(()=>fn.call(tx,ev),ms))}});
     }
     return tx;
    };
   },a[0]);
   if(action==='block-open')await page.evaluate(()=>{const proto=IDBFactory.prototype, original=proto.open;proto.open=function(){proto.open=original;throw new DOMException('Review: storage unavailable','SecurityError')}});
   if(action==='edit-file'){const data=JSON.parse(fs.readFileSync(path.join(out,a[0]),'utf8'));data[a[2]]=a[3];fs.writeFileSync(path.join(out,a[1]),JSON.stringify(data));}
   if(action==='layout-reject-write')await page.evaluate(()=>{const orig=Storage.prototype.setItem; Storage.prototype.setItem=function(k,v){if(k==='pd-world.facility-map.v1'){Storage.prototype.setItem=orig;throw new DOMException('simulated quota','QuotaExceededError')}return orig.call(this,k,v)}});
   if(action==='world-reject-write')await page.evaluate(()=>{const o=IDBObjectStore.prototype.put;IDBObjectStore.prototype.put=function(...args){const req=o.apply(this,args);if(this.name==='slots'){IDBObjectStore.prototype.put=o;const tx=this.transaction;req.addEventListener('success',()=>tx.abort(),{once:true})}return req}});
   if(action==='layout-read'){const val=await page.evaluate(()=>localStorage.getItem('pd-world.facility-map.v1'));if(val==null)info={present:false};else {fs.writeFileSync(path.join(out,a[0]),val);info={bytes:Buffer.byteLength(val),digest:checksum(val)};}}
   if(action==='copy-file'){const txt=await page.evaluate(()=>navigator.clipboard.readText());fs.writeFileSync(path.join(out,a[0]),txt);info={bytes:Buffer.byteLength(txt),digest:checksum(txt)};}
   if(action==='paste-file'){const txt=fs.readFileSync(path.join(out,a[0]),'utf8');await page.evaluate(t=>navigator.clipboard.writeText(t),txt);await page.keyboard.press('Control+v')}
   if(action==='download'){const dl=page.waitForEvent('download',{timeout:6500});await click(a[0],a[1]);const file=await dl;await file.saveAs(path.join(out,a[2]));info={name:file.suggestedFilename()};}
   if(action==='upload'){await frame('chooser-before-'+index);const op=page.waitForEvent('filechooser',{timeout:4500}).catch(()=>null);await click(a[0],a[1]);const file=await op;if(!file){await frame('chooser-missed-'+index);throw new Error('Upload control failed to open real file chooser at '+a.slice(0,2))}await file.setFiles(a[2]?path.join(out,a[2]):[]);}
   if(action==='paste-text'){await page.evaluate(t=>navigator.clipboard.writeText(t),a[0]);await page.keyboard.press('Control+v')}
   if(action==='compare-world'){const a1=JSON.parse(fs.readFileSync(path.join(out,a[0]))),a2=JSON.parse(fs.readFileSync(path.join(out,a[1])));delete a1.slot;delete a2.slot;info={same:JSON.stringify(a1)===JSON.stringify(a2)};if(!info.same)throw new Error('World changed');}
   if(action==='compare-files'){const fst=JSON.parse(fs.readFileSync(path.join(out,a[0]))),snd=JSON.parse(fs.readFileSync(path.join(out,a[1])));info={same:JSON.stringify(fst)===JSON.stringify(snd)};if(!info.same)throw new Error('JSON records differ');}

   if(action==='key')await page.keyboard.press(a[0]);
   if(action==='text')await page.keyboard.type(a[0]);
   if(action==='wait')await sleep(a[0]);
   if(action==='reload-cancel'){allowLeave=false;try{await page.reload({waitUntil:'load',timeout:2200})}catch{}allowLeave=true;await ready();}
   if(action==='reload'){allowLeave=a[0]!==false;try{await page.reload({waitUntil:'load',timeout:4500})}catch(e){if(allowLeave)throw e}if(allowLeave)await ready();allowLeave=true}
   if(action==='until-tick'){
    if(scale!==1){
     const readGlyph=async()=>checksum(PNG.sync.read(await page.screenshot({clip:{x:152,y:4,width:12,height:14}})).data);
     const before=await readGlyph();await click(249,12);const deadline=Date.now()+14000;let next=before;
     while(next===before&&Date.now()<deadline){await sleep(45);next=await readGlyph()}
     if(next===before)throw new Error('No rendered tick transition at scale '+scale);
     await click(249,12);await sleep(160);const paused=await readGlyph();
     if(paused!==next)throw new Error('Rendered tick did not stay stable after pausing');
     info={expected_tick:a[0],before,paused,verification:'Review numeric glyph on the following screenshot'};
    }else{

    const read=async()=>tickGlyphs.indexOf(checksum(PNG.sync.read(await page.screenshot({clip:{x:152,y:4,width:12,height:14}})).data));
    const start=await read();
    if(start<0 || start>=a[0])throw new Error('Unexpected displayed starting tick '+start+' for '+a[0]);
    await page.mouse.click(249,12);
    const until=Date.now()+15000;
    let displayed;
    do {
     await sleep(70);
     displayed=await read();
     if(Date.now()>until)throw new Error('Displayed tick not reached: '+a[0]+' latest='+displayed);
    }while(displayed!==a[0]);
    await page.mouse.click(249,12);await sleep(180);
    const paused=await read();if(paused!==a[0])throw new Error('Stopped at unexpected tick '+paused);
    info={start,paused};
    }
   }
   if(action==='background'){
    await frame('visibility-before-'+index);const before=await page.evaluate(()=>document.visibilityState);
    const other=await page.context().newPage();await other.goto('about:blank');await other.bringToFront();
    await sleep(200);let hidden=await page.evaluate(()=>document.visibilityState),method='tab change';if(process.env.PD_UX7_HEADED==='1'&&hidden!=='hidden')throw new Error('Headed browser did not hide the tested document');
    const cdp=await page.context().newCDPSession(page);
    if(hidden!=='hidden'){
     // Headless tabs may all be "visible". Use Chrome's real lifecycle transition and record the method.
     method='Chrome frozen lifecycle';
     await cdp.send('Page.setWebLifecycleState',{state:'frozen'});
    }
    await sleep(a[0]);if(method==='Chrome frozen lifecycle')await cdp.send('Page.setWebLifecycleState',{state:'active'});
    await page.bringToFront();await other.close();await cdp.detach();await sleep(110);await frame('visibility-after-'+index);
    info={before,other_tab_visibility:hidden,method,after:await page.evaluate(()=>document.visibilityState),wait_ms:a[0]};
   }
   if(action==='performance'){
    info=await page.evaluate(async()=>{const intervals=[];let last;
     while(intervals.length<45){const t=await new Promise(r=>requestAnimationFrame(r));if(last!==undefined)intervals.push(t-last);last=t}
     const gl=document.querySelector('#pd-canvas').getContext('webgl2');
     return {frame_intervals_ms:intervals,hardware_threads:navigator.hardwareConcurrency,device_memory_gib:navigator.deviceMemory??null,renderer:gl.getParameter(gl.RENDERER)};
    });
   }
   if(action==='frame')await frame(a[0]);
   if(action==='move')await page.mouse.move(a[0],a[1],a[2]||{});
   if(action==='wheel')await page.mouse.wheel(a[0],a[1]);
   if(action==='down')await page.mouse.down({button:a[0]||'left'});
   if(action==='up')await page.mouse.up({button:a[0]||'left'});
   if(action==='size')await page.setViewportSize({width:a[0],height:a[1]});
   await sleep(320);log({finished:index,info})
 }}
 finally{await browser.close();server.close();}
}
main().catch(e=>{fs.writeFileSync(path.join(out,'error.txt'),e.stack);process.exitCode=1;process.exit(1)});
