'use strict'
const $=s=>document.querySelector(s)
const paths={
  plus:'M12 4v16M4 12h16',load:'M2 6h7l3 3h10v11H2zM2 12h20',config:'M3 6h4m4 0h10M3 17h10m4 0h4 M7 4h4v4H7zM13 15h4v4h-4z',
  menu:'M3 5h18M3 12h18M3 19h18',back:'M10 5l-7 7 7 7M3 12h18',next:'M14 5l7 7-7 7M21 12H3',
  grid:'M3 3h18v18H3zM9 3v18M15 3v18M3 9h18M3 15h18',layers:'M2 8l10-5 10 5-10 5zM2 12l10 5 10-5M2 16l10 5 10-5',
  pause:'M8 5v14M16 5v14',play:'M7 4l12 8-12 8z',close:'M5 5l14 14M5 19L19 5',
  people:'M2 20q0-7 7-7t7 7M9 3a4 4 0 1 1-.01 0M16 4q6 4 0 7M17 14q5 0 5 6',
  tube:'M5 3h14M9 3v7L3 20h18l-6-10V3M7 14h10',cube:'M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 12v10',
  zoom:'M18 10a8 8 0 1 1-16 0 8 8 0 1 1 16 0M16 16l6 6M10 6v8M6 10h8',
  locate:'M20 12a8 8 0 1 1-16 0 8 8 0 1 1 16 0M12 1v6M12 17v6M1 12h6M17 12h6',
  check:'M3 13l6 6L21 5',save:'M3 3h14l4 4v14H3zM7 3v6h9V3M7 21v-7h10v7',
  tool:'M4 16L17 3l4 4L8 20l-5 1zM14 6l4 4M4 16l4 4',exit:'M9 3H3v18h6M8 12h14l-6-6M22 12l-6 6'
}
const icon=k=>k?'<svg class="i" viewBox="0 0 24 24" stroke="currentColor" fill="none" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.9"><path d="'+paths[k]+'"/></svg>':''
const logo='<svg class="mark" viewBox="0 0 56 56" fill="none" stroke="currentColor" stroke-width="3.6"><path d="M18 5h20M23 5v16L9 44q-3 6 5 6h28q8 0 5-6L33 21V5M17 32q5-4 11 0t11 0"/><ellipse cx="28" cy="30" rx="27" ry="8" transform="rotate(-32 28 30)" stroke="#97ead6" stroke-width="2.6"/><circle cx="10" cy="36" r="3" fill="#fff6e4" stroke="none"/></svg>'
const btn=(a,t,i='',c='')=>'<button data-a="'+a+'" class="'+c+'">'+icon(i)+t+'</button>'
const div=(c,s,b)=>'<div class="'+c+'" style="'+s+'">'+b+'</div>'
const bar=(s,b)=>div('bar',s,b),box=(s,b)=>div('box',s,b)
const wall=n=>'<img alt="'+n+'" class="wall" src="plates/'+n+'.png">'
const sep='<i class="sep"></i>',rule='<div class="rule"></div>',space='<span class="grow"></span>'
const face=(x=50)=>'<i class="face" style="background-position:'+x+'% 0"></i>'
const titles=['','主菜单','空白新建','设备布置','运行全景','近景','检视与命令','洁净度','交接逐拍','整厂','同镜头','研究员','设备与空间','缩放']
const sheets=['A','B','C'],names=['精绘微缩实验室','手绘科学插画','工业微缩模型']
const navOrder=[10,11,12,13,1,2,3,4,5,6,7,8,9]
let page=Number(location.hash.slice(1))||10,style=0,step=0,labels=true,zoom=0,timer,selected=1,room=1
let blank=false,layerOn=false,inspecting=false
let size=24,labName='晨光实验室',placed=false,blocked=false
function menu(){
  return wall('cover')+div('inline','inset:0;background:linear-gradient(90deg,#061e2fa6,transparent 50%)','')+
    div('menu','',logo+'<h1>Labcosm</h1><label>实 验 室 世 界</label><br>'+
    btn(2,'新建实验室'+space+icon('next'),'plus','hot')+'<br>'+btn('load','载入世界','load')+'<br>'+btn('config','设置','config'))+
    div('inline','left:112px;bottom:55px','<small>简体中文　 /　 本地工作区</small>')
}
function create(){
  return wall('blank')+div('grid','left:80px;top:140px;width:1441px;height:780px;background-size:'+(1440/size)+'px '+(1170/size)+'px','')+
    bar('left:28px;top:24px',btn(1,'返回','back')+sep+'<b>新建实验室</b>')+
    box('left:68px;top:249px;width:419px;padding:34px','<label>01　 /　 空间</label><h2 style="margin:14px 0 36px">从空白场地开始</h2><small>实验室名称</small><input id="lab" maxlength="14" class="field"><small>场地尺寸　·　格</small>'+
    div('row','margin:10px 0 24px',[18,24,30].map(x=>btn('size'+x,x+' × '+x*2/3,'',x===size?'on':'soft')).join(''))+
    '<p class="dim">空白地面，无设备和人员。<br>进入设计模式后可划分房间。</p>'+rule+
    btn(3,'进入布局设计'+space+icon('next'),'tool','hot wide'))+
    bar('right:40px;bottom:39px',icon('grid')+'<b>'+size+' × '+size*2/3+'　格</b>')
}
const kit=['反应罐组','冷冻离心机','层析系统','分析仪','冷藏柜','记录台']
function design(){
  if(blank)return wall('blank')+div('grid','left:80px;top:140px;width:1441px;height:780px;background-size:'+(1440/size)+'px '+(1170/size)+'px','')+
    bar('left:25px;top:24px',btn(2,'返回','back')+sep+'<b id="name"></b>'+sep+'<small>布局草稿　·　'+size+' × '+size*2/3+' 格</small>')+
    box('left:42px;top:295px;width:360px','<label>建筑　/　隔墙</label><h2 style="margin:14px 0">空白场地</h2><small>人员 0　·　设备 0　·　内墙 0</small>'+rule+
    '<p>加一组十字隔墙与玻璃门，保留四个分区。</p>'+rule+btn('divide','添加隔墙并布置设备','plus','primary wide'))
  const catalog=kit.map((t,i)=>btn('item'+i,div('pic','background-position:'+[-23,-159,-295][i%3]+'px '+(i>2?-97:0)+'px','')+t,'','tile '+(i===1?'on':''))).join('')
  const x=blocked?1040:860
  return wall('empty')+div('grid','left:680px;top:286px;width:840px;height:241px','')+
    bar('left:25px;top:24px',btn(2,'新建','back')+sep+'<b id="name"></b>'+sep+'<small>布局草稿　·　未保存</small>')+
    bar('right:25px;top:24px',btn('save','保存布局','save')+btn('run','用此布局新建世界','play','soft'))+
    box('left:26px;top:135px;width:386px','<div class="row"><h2>布置</h2>'+space+icon('tool')+'</div>'+rule+
    div('row','margin-bottom:21px',btn('floor','建筑')+btn('devices','设备','cube','on')+btn('floor','家具'))+
    div('tiles','',catalog)+rule+'<small>离心机　 /　 机身与操作位分开预览</small>')+
    div('footprint','top:406px;left:'+x+'px','')+div('ghost','left:'+(x+4)+'px;top:232px;opacity:'+(placed?1:.85),'')+
    div('port','left:'+(x+60)+'px;top:466px;'+(blocked?'background:#ef9874':''),blocked?'×':'↑')+
    div('badge','left:'+(x-43)+'px;top:159px',blocked?'门前须留出通道':placed?'已放入草稿':'冷冻离心机　·　可放置')+
    div('badge','left:'+(x+126)+'px;top:475px','操作位')+
    bar('bottom:35px;left:465px',btn('block',blocked?'移回空位':'检查门前位置','grid')+sep+btn('cancel','收起工具','close')+btn('place',placed?'撤销放置':'放入草稿','check',blocked?'soft':'primary'))
}
function topBar(plant=false){
  return bar('top:17px;left:20px',btn(1,'','menu')+sep+'<b>'+(plant?'中试厂':'晨光实验室')+'</b>'+sep+
    '<small>第 '+(plant?0:48)+' 拍</small>'+icon('pause')+'<strong>已暂停</strong>'+btn('time','1×','play'))+
    bar('top:17px;right:20px',btn(plant?'plantLayer':page===7?(inspecting?6:4):7,plant&&layerOn||page===7?'关闭洁净度':'观察图层','layers',plant&&layerOn||page===7?'on':'')+sep+btn('save','保存','save'))
}
function layer(){
  const pos=[[43,64,591,478,67,449],[674,64,879,478,816,451],[43,598,591,344,73,852],[674,598,879,344,707,624]]
  const surfaces=study.frames[0].zones.map((r,i)=>{
    const [x,y,w,h,a,b]=pos[i]
    return div('inline zone','left:'+x+'px;top:'+y+'px;width:'+w+'px;height:'+h+'px;--wash:'+'hsl('+(158+(r.clean-900)*.6)+' 51% 56%)',
      '')+div('bar inline','left:'+a+'px;top:'+b+'px;padding:10px 15px',
      '<small>'+r.name+'</small>'+sep+'<strong>'+r.clean+' ‰</strong><small> ≥ '+r.min+'</small>')
  }).join('')
  return surfaces+bar('left:253px;bottom:22px;padding:14px 22px','<b>房间洁净度</b>'+sep+'<small>0 ‰</small>'+
    div('','width:164px;height:17px;border-radius:4px;background:linear-gradient(90deg,#afbc9b,#6bc5ac,#37acd8)','')+
    '<small>1000 ‰</small>'+sep+'<strong>读数 ≥ 阈值</strong><span class="gold">／ 低于阈值</span><span class="dim">— 未知</span>'+btn(inspecting?6:4,'','close'))
}
function overview(){
  const d=page===5
  return wall(d?'detail':'A')+div('film','','')+(page===7?layer():'')+topBar()+
    (d?bar('left:25px;bottom:26px',btn(4,'返回全景','back')+sep+face()+'<b>林岚</b>'+icon('tube')+'<span class="gold">冷藏原液 S1</span>'+icon('next')+'<b>冷冻离心机 C</b>'+btn(6,'检视','locate','primary')):
    '<button aria-label="选择林岚" class="target" style="left:848px;top:181px;width:117px;height:214px" data-a="6"></button>'+
    (page===7?'':bar('bottom:24px;left:24px',logo+sep+btn(6,'人员　3','people',page===6?'on':'')+btn('mach','设备','cube')+btn('sample','样品','tube')+sep+btn(3,'布局设计','tool'))+
    bar('right:24px;bottom:24px',btn(5,'近看交接','zoom')+sep+'<b>100%</b>')))+(page===6||page===7&&inspecting?inspector():'')
}
function inspector(){
  if(page===7)return div('focus','left:861px;top:317px','')+div('badge','left:878px;top:132px','林岚')
  const f=study.frames[0],w=f.crew.find(w=>w.id===2)
  return div('focus','left:861px;top:317px','')+div('badge','left:878px;top:132px','林岚')+
    div('box inspector','top:113px;right:23px;width:432px',
      div('row','',face()+'<div><h2>林岚</h2><small>纯化专员</small></div>'+space+btn(4,'','close'))+rule+
      '<label>当前动作</label><h2 style="margin:10px 0 4px">正在装载样品</h2><p class="gold">冷藏原液 S1　→　冷冻离心机 C</p>'+rule+
      div('stats','','<span>持有</span><span>1 / '+(w.capacity)+'　份</span><span>穿着</span><span>无菌服 B</span><span>疲劳</span><span>'+w.fatigue+' ‰</span>')+
      rule+'<label>命令　 /　 执行人　林岚</label>'+
      div('row','margin:15px 0',btn('move','移动到…','locate','soft')+btn('act','选择设备…','cube','soft'))+
      '<small>选择目标后预览，确认前不执行。</small>'+rule+btn(5,'定位到交接处','zoom','primary wide'))
}

function render(){
  if(!navOrder.includes(page))page=10
  const sheet=page>=10&&page<=12
  $('nav').innerHTML='<a href="compare.html"><b>LABCOSM　/　三版并排 ↗</b></a>'+[10,11,12,13,1,8,9].map(p=>btn(p,p===1?'七张体验':titles[p],'',page===p||p===1&&page<=7?'on':'')).join('')+
    '<a href="README.md" target="_blank">手册 ↗</a>'+btn('full','全屏')
  $('footer').innerHTML=btn('prev','‹')+(sheet?sheets.map((s,i)=>btn('style'+i,s+'　'+names[i],'',style===i?'on':'')).join('')+
    '<a href="plates/'+sheets[style]+['','-cast','-kit'][page-10]+'.png" target="_blank">原图 ↗</a>':
    page<=7?[1,2,3,4,5,6,7].map(p=>btn(p,p+' '+titles[p],'',p===page?'on':'')).join(''):
    '<b>'+titles[page]+'</b>　'+(page===13?'同一交接关系　 /　 三档重绘':'只读采样　 /　 可切换标签与倍率'))+btn('next','›')
  $('main').innerHTML=sheet?wall(sheets[style]+['','-cast','-kit'][page-10]):
    page===1?menu():page===2?create():page===3?design():page<=7?overview():
    page===8||page===13?handoff():plantView()
  if($('#lab'))$('#lab').value=labName
  if($('#name'))$('#name').textContent=labName
  document.querySelectorAll('.wide').forEach(e=>e.style.width='100%')
  document.querySelectorAll('button:empty').forEach(e=>{if(!e.ariaLabel)e.ariaLabel='返回'})
}
function fit(){
  $('main').style.transform='translate(-50%,-50%) scale('+Math.min(innerWidth/1600,(innerHeight-(document.body.classList.contains('full')?0:96))/1000)+')'
}
function note(s){
  $('#note')?.remove()
  $('main').insertAdjacentHTML('beforeend','<div id="note" class="bar" style="bottom:120px;left:50%;transform:translateX(-50%);padding:18px 22px">'+s+btn('dismiss','','close')+'</div>')
}
function go(p){
  clearInterval(timer);timer=null
  if(p!==7&&p!==9)zoom=0
  if(p===7)inspecting=page===6
  if(p===3){blank=page===2;blocked=placed=false}
  if(p===9&&page!==9)layerOn=false
  page=p;history.replaceState(null,'','#'+page);render()
}
function act(a){
  if($('#lab'))labName=$('#lab').value.trim()
  if(a==='3'&&page===2&&!labName)return note('请填写实验室名称')
  if(Number(a)) return go(Number(a))
  if(a==='dismiss')return $('#note')?.remove()
  if(a==='full'){document.body.classList.toggle('full');fit();return}
  if(['prev','next'].includes(a))return go(navOrder[(navOrder.indexOf(page)+(a==='prev'?-1:1)+navOrder.length)%navOrder.length])
  if(a.startsWith('style'))style=+a.slice(-1)
  else if(a.startsWith('size'))size=+a.slice(4)
  else if(a==='resume')return render()
  else if(a==='divide')blank=false
  else if(a==='plantLayer')layerOn=!layerOn
  else if(a==='block'){blocked=!blocked;placed=false}
  else if(a==='place'){if(blocked)return note('操作位与门相邻，先移回空位');placed=!placed}
  else if(a==='cancel'){
    if(blank||!$('.tiles'))return go(2)
    $('main').innerHTML=wall('empty')+(placed?div('ghost','left:864px;top:232px;opacity:1',''):'')+bar('top:24px;left:25px',btn(2,'返回','back')+btn('resume','继续布置','tool','primary'))
    return
  }
  else if(a==='labels')labels=!labels
  else if(a==='zoom')zoom=(zoom+1)%3
  else if(a.startsWith('tick')){clearInterval(timer);timer=null;step=+a.slice(-1)}
  else if(a==='auto'){
    if(timer){clearInterval(timer);timer=null}
    else timer=setInterval(()=>{step=(step+1)%5;render()},1150)
  }
  else if(a==='move'||a==='act')return note('林岚　→　请选择'+(a==='move'?'目标格':'设备')+'　 ·　概念预览，未提交')
  else return note('概念稿只演示关键画面，此操作未接入客户端。')
  render()
}
document.addEventListener('click',e=>{
  const o=e.target.closest('[data-id]'),b=e.target.closest('[data-a]')
  if(o){selected=+o.dataset.id;room=0;render()}
  else if(b)act(b.dataset.a)
})
document.addEventListener('keydown',e=>{
  if(e.target.tagName==='INPUT')return
  if(e.key==='Escape'){
    if($('#note'))act('dismiss')
    else if(document.body.classList.contains('full'))act('full')
    else if([3,5,6,7].includes(page))act(({3:'cancel',5:'4',6:'4',7:inspecting?'6':'4'})[page])
  }
  if(['ArrowLeft','ArrowRight'].includes(e.key))act(e.key==='ArrowRight'?'next':'prev')
  if('ABC'.includes(e.key.toUpperCase())&&page>=10)act('style'+'ABC'.indexOf(e.key.toUpperCase()))
})
if(location.search.includes('shot'))document.body.classList.add('full')
onresize=fit;fit();render()
