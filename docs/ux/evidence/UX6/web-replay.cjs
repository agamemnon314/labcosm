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
 const browser=await chromium.launch({channel:'chrome',headless:true,args:['--enable-unsafe-swiftshader','--use-angle=swiftshader','--force-device-scale-factor='+scale]});
 const page=await browser.newPage({viewport:{width:1280,height:720},deviceScaleFactor:scale}), origin='http://127.0.0.1:'+server.address().port;
 const log=s=>{fs.appendFileSync(path.join(out,'observations.jsonl'),JSON.stringify(s)+'\n')};
 const ready=async()=>{await page.waitForFunction(()=>document.querySelector('#pd-canvas')?.width>=1280&&!!document.querySelector('#pd-canvas').getContext('webgl2'),null,{timeout:15000});await sleep(1100)};
 page.on('console', msg=>{if(msg.type()==='error')log({browser:msg.text()})});
 const errors=[];
 page.on('pageerror',e=>{errors.push(e.message);log({pageerror:e.message})});
 await page.context().grantPermissions(['clipboard-read','clipboard-write'],{origin});
 let allowLeave=true;
 page.on('dialog',async d=>{log({dialog:d.type(),accepted:allowLeave});if(allowLeave)await d.accept();else await d.dismiss()});
 await page.goto(origin);await sleep(650);await page.screenshot({path:path.join(out,'boot.png')});log({boot:await page.locator('body').innerText()});await ready();
 log({origin,scale,wasm:checksum(fs.readFileSync('web/dist/pkg_app/sim_app_bg.wasm')),gl:await page.evaluate(()=>document.querySelector('#pd-canvas').getContext('webgl2').getParameter(0x1f02))});

 const click=async(x,y)=>page.mouse.click(x,y),frame=async(name)=>page.screenshot({path:path.join(out,name+'.png')});
 await frame('00-main');let index=0;
 try {while(true){
   if(!fs.existsSync(seq)){await sleep(70);continue}
   const lines=fs.readFileSync(seq,'utf8').trim().split(/\r?\n/).filter(Boolean);
   if(index>=lines.length){await sleep(70);continue}
   const [action,...a]=JSON.parse(lines[index++]);log({index,action,args:a});let info;
   if(action==='end'){
    const fatal=await page.locator('#wasm-fatal-overlay').isVisible();
    log({finished:index,fatal,pageErrors:errors});
    if(fatal||errors.length)throw new Error('Runtime signalled a fatal error');
    break;
   }
   if(action==='click'){ await page.mouse.move(a[0],a[1]);await sleep(130);await page.mouse.click(a[0],a[1],{button:(typeof a[2]==='string'?a[2]:a[2]?.button)||'left'});}
   if(action==='hold')await page.keyboard.down(a[0]);
   if(action==='release')await page.keyboard.up(a[0]);
   if(action==='layout-reject-write')await page.evaluate(()=>{const orig=Storage.prototype.setItem; Storage.prototype.setItem=function(k,v){if(k==='pd-world.facility-map.v1'){Storage.prototype.setItem=orig;throw new DOMException('simulated quota','QuotaExceededError')}return orig.call(this,k,v)}});
   if(action==='world-reject-write')await page.evaluate(()=>{const o=IDBObjectStore.prototype.put;IDBObjectStore.prototype.put=function(...args){const req=o.apply(this,args);if(this.name==='slots'){IDBObjectStore.prototype.put=o;const tx=this.transaction;req.addEventListener('success',()=>tx.abort(),{once:true})}return req}});
   if(action==='layout-read'){const val=await page.evaluate(()=>localStorage.getItem('pd-world.facility-map.v1'));if(val==null)info={present:false};else {fs.writeFileSync(path.join(out,a[0]),val);info={bytes:Buffer.byteLength(val),digest:checksum(val)};}}
   if(action==='copy-file'){const txt=await page.evaluate(()=>navigator.clipboard.readText());fs.writeFileSync(path.join(out,a[0]),txt);info={bytes:Buffer.byteLength(txt),digest:checksum(txt)};}
   if(action==='paste-file'){const txt=fs.readFileSync(path.join(out,a[0]),'utf8');await page.evaluate(t=>navigator.clipboard.writeText(t),txt);await page.keyboard.press('Control+v')}
   if(action==='download'){const dl=page.waitForEvent('download',{timeout:3500});await click(a[0],a[1]);const file=await dl;await file.saveAs(path.join(out,a[2]));info={name:file.suggestedFilename()};}
   if(action==='upload'){const op=page.waitForEvent('filechooser',{timeout:3500});await click(a[0],a[1]);await(await op).setFiles(path.join(out,a[2]));}
   if(action==='paste-text'){await page.evaluate(t=>navigator.clipboard.writeText(t),a[0]);await page.keyboard.press('Control+v')}
   if(action==='compare-world'){const a1=JSON.parse(fs.readFileSync(path.join(out,a[0]))),a2=JSON.parse(fs.readFileSync(path.join(out,a[1])));delete a1.slot;delete a2.slot;info={same:JSON.stringify(a1)===JSON.stringify(a2)};if(!info.same)throw new Error('World changed');}
   if(action==='compare-files'){const fst=JSON.parse(fs.readFileSync(path.join(out,a[0]))),snd=JSON.parse(fs.readFileSync(path.join(out,a[1])));info={same:JSON.stringify(fst)===JSON.stringify(snd)};if(!info.same)throw new Error('JSON records differ');}

   if(action==='key')await page.keyboard.press(a[0]);
   if(action==='text')await page.keyboard.type(a[0]);
   if(action==='wait')await sleep(a[0]);
   if(action==='reload-cancel'){allowLeave=false;try{await page.reload({waitUntil:'load',timeout:2200})}catch{}allowLeave=true;await ready();}
   if(action==='reload'){await page.reload();await ready()}
   if(action==='until-tick'){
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
