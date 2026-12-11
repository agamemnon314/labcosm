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
 const scale=Number(process.argv[4]||1);
 const browser=await chromium.launch({channel:'chrome',headless:true,args:['--enable-unsafe-swiftshader','--use-angle=swiftshader','--force-device-scale-factor='+scale]});
 const page=await browser.newPage({viewport:{width:1280,height:720},deviceScaleFactor:scale}), origin='http://127.0.0.1:'+server.address().port;
 const log=s=>{fs.appendFileSync(path.join(out,'observations.jsonl'),JSON.stringify(s)+'\n')};
 const ready=async()=>{await page.waitForFunction(()=>document.querySelector('#pd-canvas')?.width>=1280&&!!document.querySelector('#pd-canvas').getContext('webgl2'),null,{timeout:15000});await sleep(1100)};
 page.on('console', msg=>{if(msg.type()==='error')log({browser:msg.text()})});
 const errors=[];
 page.on('pageerror',e=>{errors.push(e.message);log({pageerror:e.message})});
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
   if(action==='click')await page.mouse.click(a[0],a[1],{button:a[2]||'left'});
   if(action==='key')await page.keyboard.press(a[0]);
   if(action==='text')await page.keyboard.type(a[0]);
   if(action==='wait')await sleep(a[0]);
   if(action==='frame')await frame(a[0]);
   if(action==='move')await page.mouse.move(a[0],a[1]);
   if(action==='wheel')await page.mouse.wheel(a[0],a[1]);
   if(action==='down')await page.mouse.down({button:a[0]||'left'});
   if(action==='up')await page.mouse.up({button:a[0]||'left'});
   if(action==='size')await page.setViewportSize({width:a[0],height:a[1]});
   await sleep(320);log({finished:index,info})
 }}
 finally{await browser.close();server.close();}
}
main().catch(e=>{fs.writeFileSync(path.join(out,'error.txt'),e.stack);process.exitCode=1;process.exit(1)});
