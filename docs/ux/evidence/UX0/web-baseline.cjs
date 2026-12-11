const { chromium } = require(process.env.PD_MAP_PLAYWRIGHT);
const path=require("node:path"), fs=require("node:fs"), http=require("node:http");
(async()=>{
const base=path.resolve("web/dist");
const server = http.createServer((req,res)=>{
 const p=path.resolve(base, "."+(req.url==="/" ? "/index.html":req.url.split("?")[0]));
 if(!p.startsWith(base+path.sep) || !fs.existsSync(p)){res.writeHead(404);res.end();return;}
 res.setHeader("Content-Type",({".wasm":"application/wasm",".js":"application/javascript",".html":"text/html",".css":"text/css",".ttf":"font/ttf"})[path.extname(p)]||"application/octet-stream");
 fs.createReadStream(p).pipe(res);
});
await new Promise(r=>server.listen(0,"127.0.0.1",r));
let browser;
try{
 browser=await chromium.launch({channel:"chrome",headless:true,args:["--enable-unsafe-swiftshader","--use-angle=swiftshader"]});
 const page=await browser.newPage({viewport:{width:1440,height:900}});
 const errors=[];page.on("pageerror",e=>errors.push(e.message));
 await page.goto("http://127.0.0.1:"+server.address().port+"/");
 await page.waitForFunction(()=>document.getElementById("pd-canvas").width>1000);
 await page.waitForTimeout(1350);
 const report=await page.evaluate(()=>{const c=document.getElementById("pd-canvas"), g=c.getContext("webgl2");return {gl:g&&g.getParameter(g.VERSION),w:c.width,h:c.height,failed:!document.getElementById("wasm-fatal-overlay").classList.contains("hidden")};});
 console.log(report);
 if(report.failed || !report.gl)throw new Error("WebGL2 did not start");
 const output=path.join("docs","ux","evidence","UX0");
 await page.screenshot({path:path.join(output,"before.png")});
 await page.mouse.click(780,854); // Materials dock at 1440 x 900, on the unmodified S16 screen.
 await page.waitForTimeout(550);
 await page.screenshot({path:path.join(output,"materials.png")});
 if(errors.length)throw new Error(errors.join(" / "));
}finally{await browser?.close();server.close();}
})().catch(e=>{console.error(e);process.exitCode=1});