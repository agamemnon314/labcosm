// Offline concept checks only. No game client or save access.
const { chromium } = require('playwright')
const path=require('node:path'),fs=require('node:fs'),assert=require('node:assert/strict')
const url=require('node:url').pathToFileURL(path.join(__dirname,'index.html')).href
async function verify(browser) {
  const p=await browser.newPage({viewport:{width:1600,height:1000}})
  const errors=[]
  p.on('pageerror',e=>errors.push(e.message))
  p.on('request',r=>{if(!r.url().startsWith('file:'))errors.push(r.url())})
  const click=a=>p.locator('main [data-a="'+a+'"]').first().click({timeout:3000})
  const dir=path.join(__dirname,'screens')
  fs.mkdirSync(dir,{recursive:true})
  for(let i=1;i<=13;i++){
    await p.goto(url+'?shot#'+i)
    await p.evaluate(n=>go(n),i)
    await p.evaluate(async()=>{
      await document.fonts.ready
      await Promise.all(['A-kit','A-cast'].map(n=>{let i=new Image();i.src='plates/'+n+'.png';return i.decode()}))
      await Promise.all([...document.images].map(im=>im.decode()))
    })
    assert.ok(await p.locator('main > *').count(),JSON.stringify(errors))
    if(i<=9||i===13){
      if(process.argv.includes('--export')) await p.screenshot({path:path.join(dir,String(i).padStart(2,'0')+'.jpg'),quality:94})
      const boxes=await p.locator('main .box,main .bar,main button').evaluateAll(els=>els.map(e=>e.getBoundingClientRect().toJSON()))
      assert.ok(boxes.every(b=>b.left>=0&&b.top>=0&&b.right<=1601&&b.bottom<=1001),'outside canvas '+i)
    }
    if(i===7){
      assert.equal(await p.locator('.zone').count(),4)
      assert.equal(await p.locator('.inspector').count(),0)
    }
    if(i===9){
      await click('plantLayer')
      assert.match(await p.locator('main').innerText(),/17 \/ 17/)
      await click('plantLayer')
      assert.equal(await p.locator('[data-id]').count(),26)
      await click('labels')
      assert.equal(await p.locator('#plant text').count(),0)
      await p.locator('[data-id="1"]').click({force:true})
      await click('zoom');await click('zoom')
      assert.match(await p.locator('#plant').getAttribute('viewBox'),/290 250$/)
      await click('labels')
    }
    if(i===8||i===13){
      for(let n=0;n<5;n++){
        await click('tick'+n)
        assert.ok((await p.locator('h2').first().innerText()).includes(String(n+48)))
        const inChamber=n===1||n===2,count=i===8?1:3
        assert.equal(await p.locator('.large [data-tray]').count(),inChamber?0:count)
        assert.equal(await p.locator('.large [data-chamber]').count(),inChamber?count:0)
      }
      await click('labels')
      assert.equal(await p.locator('.large text').count(),0)
      if(i===8&&process.argv.includes('--export')){
        for(let n=0;n<5;n++){
          await click('tick'+n)
          await p.locator('.large').screenshot({path:path.join(dir,'t'+(48+n)+'.jpg'),quality:94})
        }
      }
      await click('labels');await click('tick0')
    }
  }
  await p.evaluate(()=>go(1))
  await click('2');await click('3')
  assert.equal(await p.locator('.wall').getAttribute('src'),'plates/blank.png')
  await click('divide');await click('block');await click('place')
  assert.equal(await p.locator('#note').count(),1)
  await click('dismiss');await click('block');await click('place')
  await p.evaluate(()=>go(4))
  await p.locator('.target').click()
  await click('7');await click('6')
  assert.equal(await p.locator('.inspector').count(),1)
  await click('5');await click('4')
  await p.evaluate(()=>act('full'))
  for(const width of [1280,1920]){
    await p.setViewportSize({width,height:width*9/16})
    for(const n of [10,11,12]) for(const style of ['A','B','C']){
      await p.evaluate(i=>go(i),n);await p.keyboard.press(style)
      await p.locator('main img').evaluate(im=>im.decode())
      const box=await p.locator('main').boundingBox()
      assert.ok(box.y>=47&&box.x>=-1)
    }
  }
  await p.goto(url.replace('index.html','compare.html'))
  await p.setViewportSize({width:1920,height:1100})
  await p.evaluate(()=>Promise.all([...document.images].map(im=>im.decode())))
  assert.equal(await p.locator('img').count(),9)
  if(process.argv.includes('--export'))await p.screenshot({path:path.join(dir,'comparison.jpg'),fullPage:true,quality:94})
  assert.deepEqual(errors,[])
  console.log('13 views, 9 plates, 5 transfer ticks, 2 viewports, 3 plant scales and interaction paths checked.')
}
;(async()=>{
  const browser=await chromium.launch({channel:process.env.CHROME_CHANNEL||'chrome'})
  try{await verify(browser)}finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
