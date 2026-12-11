from pathlib import Path
import json, hashlib
from PIL import Image, ImageChops
p=Path(__file__).parent
def get(n):
    return json.loads((p/n).read_bytes())
def slot(n):
    return json.loads(get(n)['slots'][0])
def sha(n):
    return hashlib.sha256((p/n).read_bytes()).hexdigest()
original=slot('saved.json')
current=slot('own-replaced.json')
assert get('interrupted.json')==get('saved.json') and sha('interrupted.json')==sha('saved.json')
assert original['snapshot']==get('export.labcosm')['snapshot']
assert current['snapshot']==get('dirty-export.labcosm')['snapshot']
assert original['slot']['tick']<current['slot']['tick']
assert original['slot']['id']==current['slot']['id'] and original['controller']=='manual'
worker=original['snapshot']['world']['workers'][0]
assert worker['cur_job']['id']==1 and worker['pather']['moving']
assert len(original['snapshot']['world']['samples'])==1
sample=original['snapshot']['world']['samples'][0]
assert sample['location']=={'kind':'storage_slot','slot_id':1}
assert get('two-slots.json')==get('cancel-delete.json') and len(get('two-slots.json')['slots'])==2
assert get('deleted.json')==get('own-replaced.json')
logs=[json.loads(line) for line in (p/'observations.jsonl').read_bytes().splitlines()]
assert any(a.get('dialog')=='beforeunload' and a['accepted']==False for a in logs)
assert not any('pageerror' in a for a in logs)
assert logs[-1].get('fatal') is False and not logs[-1]['pageErrors']
def same_pixels(a, b, region):
    left=Image.open(p/(a+'.png')).convert('RGB').crop(region)
    right=Image.open(p/(b+'.png')).convert('RGB').crop(region)
    return ImageChops.difference(left,right).getbbox() is None
assert same_pixels('29-alternate-loaded','30-late-reply',(0,0,250,28))
assert same_pixels('31-catalog-during-read','32-after-late-catalog',(395,180,880,530))
print(json.dumps({'saved_tick':original['slot']['tick'],'latest_tick':current['slot']['tick'],'job':worker['cur_job']['id'],'position':worker['pos'],'remaining_steps':len(worker['pather']['remaining_steps']),'sample':sample['location'],'control':original['controller'],'old_storage_sha256':sha('saved.json'),'interrupted_storage_sha256':sha('interrupted.json'),'export_snapshot_match':True,'newest_export_match':True,'delete_cancel_unchanged':True,'delete_preserved_other_slot':True},indent=2))
