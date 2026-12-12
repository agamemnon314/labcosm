// Read-only design fixtures. Run after cargo build -p sim-cli.
const fs = require('node:fs'), path = require('node:path'), assert = require('node:assert/strict')
const root = path.resolve(__dirname,'../..')
const hashes = {}
function run(file,t,...args) {
  const source = 'scenarios/'+file+'.json'
  hashes[source] = require('node:crypto').createHash('sha256').update(fs.readFileSync(path.join(root,source))).digest('hex')
  const cli = path.join(process.env.CARGO_TARGET_DIR || path.join(root,'target'),'debug', process.platform==='win32'?'sim-cli.exe':'sim-cli')
  return JSON.parse(require('node:child_process').execFileSync(cli,['run',source,'--until-tick',String(t),...args],
    {cwd:root,maxBuffer:30000000})).view
}
const frames = [48,49,50,51,52].map(t=>{
  const v=run('s16_gowning_and_fatigue_lab',t), s=v.stations.find(s=>s.id===2), sample=v.samples.find(s=>s.id===1)
  const crew=v.workers.map(w=>({id:w.id,name:w.name,pos:w.pos,capacity:w.tray_capacity,gown:w.gown,airlock:w.airlock_ticks_left||0,gowning:w.gowning_ticks_left||0,
    moving:w.moving,action:w.cur_toil_kind,held:w.carried_samples||[],fatigue:w.fatigue_permille}))
  assert.equal(v.now_tick,t)
  assert.equal(crew.filter(w=>w.held.includes(1)).length,Number(t===48||t===52))
  const zones=v.rooms.map(r=>({id:r.id,name:r.name,clean:r.cleanliness_permille,min:r.min_cleanliness_permille}))
  return {t,crew,zones,place:sample.location,remaining:s.autonomous?.ticks_remaining||0,output:s.output_sample||0,station:s.name}
})
assert.deepEqual(frames.map(f=>[f.place.kind,f.place.worker_id??f.place.station_id,f.remaining,f.output]),[
  ['carried_by',2,0,0],['inside_station',2,2,0],['inside_station',2,1,0],['station_output',2,0,1],['carried_by',2,0,0]])
assert.deepEqual(frames.slice(2).map(f=>f.crew.find(w=>w.id===1).gowning),[4,3,2])
assert.deepEqual(frames[0].zones.map(r=>[r.clean,r.min]),[[910,800],[900,600],[960,0],[920,0]])
assert.deepEqual(frames.map(f=>f.crew[0].airlock),[1,0,0,0,0])
const commands=[[0,{"kind":"pickup_sample","worker_id":1,"sample_id":1,"slot_id":1}],[1,{"kind":"move_worker","worker_id":1,"destination":{"x":3,"y":3}}],[3,{"kind":"load_chamber","worker_id":1,"sample_id":1,"station_id":1}],[5,{"kind":"start_process","station_id":1,"process_id":1}]]
const states=[[5,3],[5,4],[8,4]].map(([t,count])=>{
  const v=run('s17_physical',t,'--physical-only','--commands-json',JSON.stringify(commands.slice(0,count)
    .map(([at_tick,action])=>({at_tick,cmd:{kind:'submit_action',action}}))))
  return [t,count,v.stations[0].process.stage,v.samples[0].location.kind]
})
assert.deepEqual(states.map(s=>s[2]),['Loaded','Running','CompletedInChamber'])
assert.ok(states.every(s=>s[3]==='inside_station'))
const v=run('maps/five_suite_lab',0)
const floor=new Set(),key=(x,y)=>x+','+y
const rooms=v.rooms.filter(r=>![5,20].includes(r.id)&&r.kind!=='unmapped').map(r=>{
  const rows=[]
  for(const {x,y} of r.cells.sort((a,b)=>a.y-b.y||a.x-b.x)){
    floor.add(key(x,y))
    const last=rows.at(-1)
    if(last&&last[1]===y&&last[0]+last[2]===x) last[2]++
    else rows.push([x,y,1])
  }
  return {id:r.id,name:r.name,clean:r.cleanliness_permille,min:r.min_cleanliness_permille,rows,furniture:(r.furnishings||[]).map(f=>[f.kind,f.pos.x,f.pos.y])}
})
const doors=v.doors.filter(({pos:{x,y}})=>[[0,1],[1,0]].some(([a,b])=>floor.has(key(x+a,y+b))&&floor.has(key(x-a,y-b)))).map(d=>d.pos)
const stations=v.stations.filter(s=>floor.has(key(s.footprint_pos.x,s.footprint_pos.y))).map(s=>({
  id:s.id,name:s.name,type:s.archetype,...s.footprint_pos,w:s.footprint_size?.width||1,h:s.footprint_size?.height||1,port:s.interaction_pos}))
const crew=v.workers.map(w=>({name:w.name,...w.pos}))
const width=Math.max(...rooms.flatMap(r=>r.rows.map(([x,,n])=>x+n)))+2
assert.ok(rooms.every(r=>r.clean===1000&&r.min===0))
const plant={width,height:v.room.height,rooms,doors,stations,crew}
assert.deepEqual([width,plant.height,rooms.length,doors.length,stations.length,rooms.flatMap(r=>r.furniture).length],[58,50,17,16,26,83])
console.log(states, width,plant.height,rooms.length,doors.length,stations.length,rooms.flatMap(r=>r.furniture).length,crew)
const dest=path.join(__dirname,'data.js'), result='window.study = '+JSON.stringify({frames,states,plant,hashes})+'\n'
if(process.argv.includes('--check')) assert.equal(fs.readFileSync(dest,'utf8').replaceAll('\r',''),result)
else fs.writeFileSync(dest,result)
