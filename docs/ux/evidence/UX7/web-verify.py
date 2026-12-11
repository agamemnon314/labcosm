from pathlib import Path
from PIL import Image, ImageChops
import hashlib,json,statistics
p=Path(__file__).resolve().parent
C=p.name
assert C=='faacaaa9033752f60af2dfc07019be746e32e6a0'
def read(f):return json.loads(f.read_bytes())
def lines(f):return [json.loads(x)for x in f.read_bytes().splitlines() if x.strip()]
def sha(f):return hashlib.sha256(f.read_bytes()).hexdigest()
def put(name,obj):(p/name).write_bytes((json.dumps(obj,ensure_ascii=False,indent=2)+'\n').encode('utf8'))
def same(a,b,d,box):
 scale=1.5 if '1.5' in d.name else 1; rect=tuple(round(i*scale)for i in box)
 return ImageChops.difference(Image.open(d/(a+'.png')).convert('RGB').crop(rect),Image.open(d/(b+'.png')).convert('RGB').crop(rect)).getbbox() is None
runlist=['shell-1-1','shell-1.5-1','sample-1-1','sample-1.5-1','storage-1-3','storage-1.5-1','repair-1-2','repair-1.5-1','editor-1-1','editor-1.5-2','edit-input-1.5-1','management-1-1','management-1.5-1','management-extra-1-1','management-extra-1.5-1','cross-input-1-1','cross-input-1.5-1']
import sys
choices=read(p/'selected-runs.json') if (p/'selected-runs.json').exists() else {}
runlist=[choices.get(n,n) for n in runlist]
runs={};dat={};origins=set(); wasm='0a09642c08c5b718c21bff4ee85ba24af1e6d2feb95a8bc16e1008704e89bb12'
for name in runlist:
 d=p/name; log=lines(d/'observations.jsonl');inputs=lines(d/'input.jsonl');assert [[x['action'],*x['args']] for x in log if 'action'in x]==inputs
 assert log[0]['candidate']==C and log[0]['checkout']==C and log[0]['wasm']==wasm and log[-1]=={'finished':len(inputs),'fatal':False,'pageErrors':[]}
 rt=next(i for i in log if 'origin'in i);assert rt['wasm']==wasm and 'WebGL 2.0'in rt['gl'] and rt['origin'] not in origins;origins.add(rt['origin'])
 runs[name]={'origin':rt['origin'],'scale':rt['scale'],'physical_boot_pixels':list(Image.open(d/'00-main.png').size),'actions_and_frames':len(inputs),'beforeunload':[i['accepted'] for i in log if i.get('dialog')=='beforeunload'],'fatal':False,'page_errors':[]}
 if name.startswith('shell-'):
  assert any(i==['key','Alt+Space'] for i in inputs) and same('alt-before','alt-after',d,(0,0,237,26)),name
 if name.startswith('storage'):
  db=lambda n:read(d/(n+'.json'));slot=lambda n:json.loads(db(n)['slots'][0]);saved,current=slot('saved'),slot('own-replaced');w=saved['snapshot']['world'];worker=w['workers'][0]
  assert db('interrupted')==db('saved') and sha(d/'interrupted.json')==sha(d/'saved.json') and saved['snapshot']==read(d/'export.labcosm')['snapshot']
  assert current['snapshot']==read(d/'dirty-export.labcosm')['snapshot'] and saved['slot']['id']==current['slot']['id'] and current['slot']['tick']>saved['slot']['tick']
  assert worker['pather']['moving'] and worker['cur_job']['id']==1 and saved['controller']=='manual' and len(w['samples'])==1 and w['samples'][0]['location']=={'kind':'storage_slot','slot_id':1}
  assert db('cancel-delete')==db('two-slots') and len(db('two-slots')['slots'])==2 and db('deleted')==db('own-replaced') and same('29-alternate-loaded','30-late-reply',d,(0,0,250,28)) and same('31-catalog-during-read','32-after-late-catalog',d,(395,180,880,530))
  assert runs[name]['beforeunload']==[False]
  dat[name]={'saved_tick':saved['slot']['tick'],'latest_tick':current['slot']['tick'],'worker':worker['name'],'worker_position':worker['pos'],'steps_left':len(worker['pather']['remaining_steps']),'saved_database_sha256':sha(d/'saved.json'),'aborted_overwrite_database_sha256':sha(d/'interrupted.json'),'job':worker['cur_job']['id'],'sample':w['samples'][0]['location'],'late_load_and_new_catalog_pixel_checks':True}
 elif name.startswith('editor'):
  def sans_slot(n):return {k:v for k,v in read(d/n).items() if k!='slot'}
  assert sans_slot('world-on-entry.json')==sans_slot('world-after.json')==sans_slot('world-cold.json')
  layout=read(d/'saved-layout.json');assert layout==read(d/'draft-export.json')
  assert len(layout['layout']['extra_stations'])+1==27 and runs[name]['beforeunload']==[False]
  dat[name]={'old_baseline_tick':read(d/'world-before.json')['slot']['tick'],'restored_tick':read(d/'world-cold.json')['slot']['tick'],'control':read(d/'world-cold.json')['controller'],'layout_count':27,'export_and_storage_equal':True,'world_documents_except_slot_equal':True}
 elif name.startswith('edit-input'):
  l=read(d/'layout-150.json');assert l==read(d/'layout-150-cold.json');st=l['layout']['extra_stations'][-1];assert st['id']==31 and st['name']=='WASD H R' and st['footprint_pos']=={'x':42,'y':34} and runs[name]['beforeunload']==[False];dat[name]={'name':st['name'],'pos':st['footprint_pos'],'layout_equal_after_refresh':True}
 elif name.startswith('repair'):
  event=read(d/'filtered.json');assert event=={'tick':4,'kind':{'EquipmentServiced':{'station':1,'job':2}}};dat[name]=event
 elif name.startswith('management'):
  perf=[q['info']['frame_intervals_ms']for q in log if 'frame_intervals_ms'in q.get('info',{})];dat[name]={'requestAnimationFrame': [{'n':len(v),'median_ms':round(statistics.median(v),2),'max_ms':round(max(v),2)}for v in perf]}
v=lines(p/'visibility-real-running/observations.jsonl')
assert v[0]['candidate']==C and v[0]['wasm']==wasm and v[-1]=={'completed':True} and [q['away'] for q in v if 'away'in q]==['hidden','hidden'] and [q['returned'] for q in v if 'returned'in q]==['visible','visible']
assert same('alt-before','alt-after',p/'visibility-real-running',(0,0,284,28))
dat['visibility-real-running']={'origin':v[0]['origin'],'browser':v[0]['browser'],'events':[q['event']for q in v if 'event'in q], 'cycles':[q for q in v if 'away'in q or 'returned'in q]}
runtotal=sum(v['actions_and_frames']for v in runs.values())
put('verification.json',{'candidate':C,'app_wasm_sha256':wasm,'browser_and_host':{'version':log[0]['browser'],'os':log[0]['os'],'cpu':log[0]['cpu'].strip(),'renderer':'Chrome ANGLE/SwiftShader WebGL2'},'headless_replays':runs,'headless_actions_frames':runtotal,'headed_visibility':'visibility-real-running','verified_data':dat,'coverage_limits':['Chrome on Windows. No other browser or OS claimed.','requestAnimationFrame intervals include browser scheduling and shared-machine load. They are not a simulation cost or production GPU benchmark.','Creation failure, async save double submit, controller updates during an in-flight save and identity generation races have state tests; not every timing race was injected into the GUI.']})
