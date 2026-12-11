const { chromium } = require(process.env.PD_MAP_PLAYWRIGHT);
const fs = require('node:fs'), path=require('node:path'), http=require('node:http'), crypto=require('node:crypto');
const out=path.resolve(process.argv[2] || __dirname), seq=path.resolve(process.argv[3] || path.join(out,'input.jsonl'));
fs.mkdirSync(out,{recursive:true});
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
const checksum=b=>crypto.createHash('sha256').update(b).digest('hex');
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
 const browser=await chromium.launch({channel:'chrome',headless:true,args:['--enable-unsafe-swiftshader','--use-angle=swiftshader']});
 const page=await browser.newPage({viewport:{width:1280,height:720}}), origin='http://127.0.0.1:'+server.address().port;
 const log=s=>{fs.appendFileSync(path.join(out,'observations.jsonl'),JSON.stringify(s)+'\n')};
 const ready=async()=>{await page.waitForFunction(()=>document.querySelector('#pd-canvas')?.width===1280&&!!document.querySelector('#pd-canvas').getContext('webgl2'),null,{timeout:15000});await sleep(1100)};
 page.on('console', msg=>{if(msg.type()==='error')log({browser:msg.text()})});
 const errors=[];
 page.on('pageerror',e=>{errors.push(e.message);log({pageerror:e.message})});
 let allowLeave=true;
 page.on('dialog',async d=>{log({dialog:d.type(),accepted:allowLeave});if(allowLeave)await d.accept();else await d.dismiss()});
 await page.goto(origin);await sleep(650);await page.screenshot({path:path.join(out,'boot.png')});log({boot:await page.locator('body').innerText()});await ready();
 log({origin,wasm:checksum(fs.readFileSync('web/dist/pkg_app/sim_app_bg.wasm')),gl:await page.evaluate(()=>document.querySelector('#pd-canvas').getContext('webgl2').getParameter(0x1f02))});
 fs.writeFileSync(path.join(out,'bad.labcosm'),'{not valid json');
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
   if(action==='click')await page.mouse.click(a[0],a[1],{button:a[2]||'left'});
   if(action==='key')await page.keyboard.press(a[0]);
   if(action==='text')await page.keyboard.type(a[0]);
   if(action==='wait')await sleep(a[0]);
   if(action==='frame')await frame(a[0]);
   if(action==='reload'){allowLeave=a[0]!==false;try{await page.reload({waitUntil:'load',timeout:4500})}catch(e){if(allowLeave)throw e}if(allowLeave)await ready();allowLeave=true}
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
   if(action==='download'){const dl=page.waitForEvent('download',{timeout:5000});await click(a[0],a[1]);const file=await dl; await file.saveAs(path.join(out,a[2]));info={file:file.suggestedFilename()};}
   if(action==='upload'){const choose=page.waitForEvent('filechooser',{timeout:5000});await click(a[0],a[1]);const file=await choose;await file.setFiles(a[2]?path.join(out,a[2]):[]);}
   if(action==='edit-file'){const data=JSON.parse(fs.readFileSync(path.join(out,a[0]),'utf8'));data[a[2]]=a[3];fs.writeFileSync(path.join(out,a[1]),JSON.stringify(data));}
   await sleep(320);log({finished:index,info})
 }}
 finally{await browser.close();server.close();}
}
main().catch(e=>{fs.writeFileSync(path.join(out,'error.txt'),e.stack);process.exitCode=1;process.exit(1)});
