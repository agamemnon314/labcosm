'use strict'
// Original vector blocking study. S16 and S17 use separate state vocabularies.
const rect=(x,y,w,h,c,r=0,attr='')=>'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" rx="'+r+'" fill="'+c+'" '+attr+'/>'
const circle=(x,y,r,c)=>'<circle cx="'+x+'" cy="'+y+'" r="'+r+'" fill="'+c+'"/>'
const line=(d,c,w=4)=>'<path d="'+d+'" stroke="'+c+'" stroke-width="'+w+'" fill="none" stroke-linejoin="round" stroke-linecap="round"/>'
const group=(x,y,k,s)=>'<g transform="translate('+x+' '+y+') scale('+k+')">'+s+'</g>'
const ink='#163844',milk='#fffcf4',teal='#14606c',blue='#2db8da',amber='#ff8b24'
function tray(far){
  return '<g data-tray="1">'+(far?'':[0,1,2].map(n=>rect(n*14+4,-13,11,19,'#dbf7ff',2)+rect(n*14+4,-15,11,5,teal,1)).join(''))+
  rect(-2,-2,52,23,ink,4)+rect(0,0,48,18,amber,3)+rect(4,2,40,4,'#ffcd66',2)+'</g>'
}
function worker(gown,held,operating,walk,lod=0,cap=false){
  const far=lod===2,coat=gown?'#9bcce3':milk
  if(far)return rect(9,52,61,101,ink,18)+rect(14,57,51,86,coat,16)+circle(39,36,37,ink)+circle(39,36,31,milk)+
    rect(7,30,44,17,teal,7)+(held?group(-37,90,1.35,tray(true)):circle(18,108,12,blue))
  const spread=walk?19:0,lean=operating?-8:0
  return '<ellipse cx="38" cy="173" rx="53" ry="8" fill="#183c4933"/>'+
    [25,53].map((x,i)=>{let a=x+(i?spread:-spread)
      return line('M'+x+' 115L'+a+' 159',ink,29)+line('M'+x+' 115L'+a+' 159',coat,23)+rect(a-21,157,35,15,ink,7)+rect(a-19,157,31,10,milk,6)}).join('')+
    rect(6,56,66,79,ink,22)+rect(9,58,60,74,coat,21)+line('M22 65v61',teal,2)+
    group(lean,0,1,circle(36,38,37,ink)+circle(36,38,34,coat)+rect(1,23,48,32,'#e6ab81',12)+
      (cap||gown?rect(-10,13,73,12,blue,6):rect(1,41,48,18,'#b3dde4',7))+
      circle(12,34,3,ink)+circle(32,34,3,ink)+(lod?'':line('M55 19q13 17 0 31','#b5c2ca',3)))+
    (gown?line('M60 81L32 102L20 70',ink,21)+line('M60 81L32 102L20 70',coat,15)+circle(20,70,10,blue)+circle(29,96,9,blue):
    (held?group(-46,81,1,tray(false)):'')+
    [0,1].map(i=>{
      const x=operating?i*30-42:held?i*34-32:walk?i*75-4:i*44+14,y=held?102:operating?80:119
      const d='M'+(i?56:14)+' 74 L'+(i?50:8)+' 100 L'+x+' '+y
      return line(d,ink,18)+line(d,coat,13)+circle(x,y,9,blue)
    }).join(''))
}
function unit(state,lod=0){
  const open=['load','output','free'].includes(state),run=state==='run',far=lod===2
  return rect(2,50,150,115,ink,14)+rect(6,53,142,85,milk,11)+rect(7,136,139,21,teal,5)+
    rect(4,49,146,34,ink,12)+rect(10,53,134,24,open?'#506875':milk,11)+
    (open?rect(7,0,140,55,ink,15)+rect(11,4,132,46,'#617881',13)+rect(54,-6,45,12,amber,4):rect(54,48,45,10,amber,4))+
    (lod?'':line('M19 104h21M19 110h21M19 116h21',teal,3))+
    rect(47,87,62,43,ink,6)+
    (run?'<g class="motion" data-chamber="1">'+line('M78 95a14 14 0 1 1-14 14','#7ef4da',far?10:6)+'</g>':
    state==='loaded'?line('M71 98v21M85 98v21','#ffbe6b',7):
    state==='done'?line('M65 108l10 10 17-21','#ffd386',7):rect(58,101,40,10,teal,5))+
    (state==='output'?group(25,61,far?1.35:1,tray(far)):'')
}
function stateOf(f){return f.remaining?'run':f.output?'output':f.crew[1].action==='load_sample'?'load':'free'}
function pair(f,lod){
  const w=f.crew[1]
  return unit(stateOf(f),lod)+group(w.action==='goto_home_slot'?213:181,0,1,worker(false,w.held.includes(1),['load_sample','unload_sample'].includes(w.action),false,lod))
}
function handoff(){
  const f=study.frames[step],w=f.crew[0],s=page===13
  const lead=!labels?'':f.remaining?'机内 · 余 '+f.remaining+' 拍':f.output?'输出位 · 等待取回':
    f.crew[1].action==='load_sample'?'手中 · 装载':'手中 · 准备返回'
  const body=s?[2,.95,.35].map((k,i)=>group([70,790,1270][i],198-85*k,k,pair(f,i))).join(''):
    group(220,52,1.75,worker(w.gowning,false,false,!w.gowning&&!w.airlock,0,true))+group(785,56,1.77,pair(f,0))+
    line('M560 25v325','#b6bdb6',2)
  const captions=s?['近景　手与托盘','中景　帽形与动作','全景　持有轮廓']:
    ['陈澄　'+(w.gowning?'更衣 · 余 '+w.gowning+' 拍':w.airlock?'气闸 · 余 1 拍':'通行中'),'林岚　/　S1　'+lead]
  return div('test','',div('row','','<div><label>S16　 /　 '+(s?'缩放研究':'动作分镜')+'</label><h2>第 '+f.t+' 拍　 '+lead+'</h2></div>'+
    div('row','',btn('labels',labels?'关闭标签':'显示标签','layers','soft')+btn(s?8:13,s?'动作分镜':'比较尺度','zoom','soft')))+
    div('large','','<svg viewBox="0 0 1480 430" width="1480" height="430">'+body+
    (labels?captions.map((t,i)=>'<text x="'+(s?[330,925,1317]:[290,1015])[i]+'" y="407" text-anchor="middle" fill="'+ink+'" font-size="23">'+t+'</text>').join(''):'')+'</svg>')+
    div('row','justify-content:center',btn('auto',timer?'停下':'连播',timer?'pause':'play','primary')+
    study.frames.map((v,i)=>btn('tick'+i,'第 '+v.t+' 拍','',i===step?'hot':'soft')).join(''))+rule+
    div('row','','<div><label>S17　 /　 独立对照</label><h2 style="margin:12px 0">显式启动</h2><small>同一台分析仪，均在舱内。<br>以机身信号区分阶段。</small></div>'+
    study.states.map(([t,n,state],i)=>div('row','width:330px','<svg width="151" height="168" viewBox="-4 -4 160 174">'+unit(({Loaded:'loaded',Running:'run',CompletedInChamber:'done'})[state])+rect(48,11,53,36,ink,4)+rect(52,14,45,28,'#6694a2',3)+line('M56 33h8l5-11 6 14 6-6h10',milk,2)+'</svg>'+
    (labels?'<div><h3>'+['等待启动','自主运行','完成留舱'][i]+'</h3><small>第 '+t+' 拍 · '+n+' 条命令</small></div>':''))).join('')))
}

function stationShape(s){
  const w=s.w*20-2,h=s.h*20-2,x=w/2,y=h/2
  const t=s.type,steel='#afc6c7'
  let body=rect(0,1,w,h,'#193845',3)+rect(0,-2,w,h,'#fff4d8',3)
  if(/reactor|vessel|centrifuge|column/.test(t)){
    const r=Math.min(w,h)*.44
    body+=circle(x,y-2,r,ink)+circle(x,y-3,r*.87,steel)+circle(x,y-4,r*.58,milk)+circle(x,y-4,r*.3,teal)
    if(t.includes('reactor'))body+=line('M5 3h'+(x-5)+'v'+(y-5),amber,3)+rect(w-10,2,6,h-7,teal,2)
  }else if(/rack|washer/.test(t)){
    body+=rect(2,0,w-4,h-5,teal,2)+[.2,.45,.7].map(a=>rect(4,h*a-1,w-8,2,milk)).join('')
  }else if(/desk|bench|cabinet/.test(t)){
    body+=rect(1,-2,w-2,h-2,'#dfa675',2)+rect(x-6,0,12,9,ink,2)+rect(x-5,1,10,5,blue)
  }else body+=[.2,.5,.8].map(a=>rect(w*a-3,0,6,h-6,ink,2)+rect(w*a-2,2,4,h-10,'#86cede',1)).join('')
  return '<g data-id="'+s.id+'"><title>'+s.name+'</title>'+group(s.x*20+1,s.y*20+1,1,body)+
    (s.id===selected&&!room?rect(s.x*20-3,s.y*20-4,w+7,h+8,'none',3,'stroke="#ffab3a" stroke-width="4"'):'')+'</g>'
}
function floorMap(p,layer){
  const occupied=new Set(),walls=new Set(),gate=new Set(p.doors.map(d=>d.x+','+d.y))
  let floor='',objects='',text=''
  for(const r of p.rooms){
    const c=layer?(r.clean==null?'#99a4b2':r.clean<r.min?'#ec946e':'#64cbb6'):['#afbfc3','#d8cbb7','#aecbd3'][r.id%3]
    for(const [x,y,n] of r.rows){
      floor+=rect(x*20,y*20,n*20,20,c)
      for(let i=x;i<x+n;i++)occupied.add(i+','+y)
    }
    objects+=r.furniture.map(([type,x,y])=>{
      let chair=type==='chair'
      return group(x*20+2,y*20+2,1,rect(1,1,16,16,ink,3)+rect(1,-1,16,15,chair?'#986e4c':'#849c9e',3)+
        rect(3,0,12,chair?4:9,chair?'#ffc887':'#dae4db',1))
    }).join('')
    const [x,y,n]=r.rows.find(row=>row[2]>=6)||[]
    if(labels&&[1,2,3,4,7,11].includes(r.id)&&n){
      const title=r.name+(layer?'  '+r.clean+'‰':'')
      text+=group((x+n/2)*20,y*20+14,1,rect(-title.length*8,-14,title.length*16,27,'#0b2b37ed',5)+
        '<text y="6" font-size="17" text-anchor="middle" fill="#fff9e8">'+title+'</text>')
    }
  }
  for(const cell of occupied){
    const [x,y]=cell.split(',').map(Number)
    for(let i=x-1;i<=x+1;i++)for(let j=y-1;j<=y+1;j++){
      const k=i+','+j
      if(!occupied.has(k)&&!gate.has(k))walls.add(k)
    }
  }
  for(const cell of walls){
    const [x,y]=cell.split(',').map(Number)
    floor+=rect(x*20,y*20,20,20,'#334f5e')+rect(x*20,y*20-2,20,18,'#68828d')
  }
  return '<g shape-rendering="crispEdges">'+floor+'</g>'+p.doors.map(d=>rect(d.x*20,d.y*20,20,20,milk,3)+rect(d.x*20+3,d.y*20+3,14,14,'#497681',2)).join('')+
    objects+p.stations.map(stationShape).join('')+p.crew.map(w=>group(w.x*20+1,w.y*20-12,.21,worker(false,false,false,false,2))).join('')+text
}
function plantView(){
  const p=study.plant,l=layerOn,s=p.stations.find(s=>s.id===selected),r=p.rooms.find(r=>r.id===1)
  const k=[1,2,4][zoom],w=1160/k,h=1000/k
  const x=Math.min(1160-w,Math.max(0,(room?20:s.x)*20-w/2)),y=Math.min(1000-h,Math.max(0,(room?37:s.y)*20-h/2))
  const scale=[1,2,4][zoom]
  return div('grid','inset:0;opacity:.35;background-size:35px 35px;filter:brightness(3)','')+
    '<svg id="plant" viewBox="'+[x,y,w,h].join(' ')+'">'+floorMap(p,l)+'</svg>'+topBar(true)+
    box('right:27px;top:151px;width:390px','<label>NIBRT　 /　 中试厂</label><h2 style="margin:12px 0">'+(l?'房间洁净度':'整厂平面')+'</h2>'+
    (l?'<small>逐室读数　·　0 – 1000 ‰</small>'+rule+
      ['达到阈值','低于阈值','数据未知'].map((v,i)=>'<p><i class="legend" style="background:'+['#64cbb6','#ec946e','#99a4b2'][i]+'"></i>'+v+'</p>').join('')+rule+
      '<h3>17 / 17 个区域达标</h3><small>所有读数均为 1000 ‰</small>':
      '<small>58 × 50 格　 /　 17 区域</small>'+rule+'<p>26 台设备　　83 件陈设<br>16 道门　　　 1 名人员</p>')+
      rule+(room?'<h3>'+r.name+'</h3><p>洁净度　<strong>'+r.clean+' ‰</strong></p><small>最低阈值　'+r.min+' ‰</small>':
      '<h3>'+s.name+'</h3><p>机身　'+s.w+' × '+s.h+' 格</p><small>操作位　('+s.port.x+', '+s.port.y+')</small>')+
      rule+btn('plantLayer',l?'关闭观察层':'查看洁净度','layers','primary wide'))+
      bar('left:30px;bottom:19px',btn('labels',labels?'隐藏标签':'打开标签','layers')+sep+btn('zoom',scale+'×　切换倍率','zoom'))
}
