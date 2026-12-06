"""Exercise the real executable through the AMP Verse API-2 GUI contract."""
import argparse,json,subprocess,sys,tempfile,queue,threading,time,wave
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--exe',type=Path,required=True);p.add_argument('--converter',type=Path,required=True);p.add_argument('--work',type=Path);a=p.parse_args();checks=[]
with tempfile.TemporaryDirectory(dir=a.work) as tmp:
 root=Path(tmp);providers=root/'providers';providers.mkdir();good=providers/'fixture';good.mkdir();audio=root/'sample.wav'
 with wave.open(str(audio),'wb') as w:w.setparams((1,2,8000,0,'NONE','none'));w.writeframes(b'\0\0'*8000)
 body="import sys,json,shutil\nr=json.loads(sys.stdin.readline())\nif r['verb']=='resolve':print(json.dumps({'ok':True,'id':'fixture','title':'GUI audio','container':'wav'}))\nelif r['verb']=='fetch':shutil.copyfile("+repr(str(audio))+",r['out']);print(json.dumps({'ok':True}))\nelse:print(json.dumps({'ok':True}))\n"
 (good/'main.py').write_text(body);(good/'provider.json').write_text(json.dumps({'name':'fixture','hosts':['gui.invalid'],'run':[sys.executable,'main.py'],'timeout_secs':10}))
 proc=subprocess.Popen([str(a.exe),'--amp-plugin'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,encoding='utf8');lines=queue.Queue()
 threading.Thread(target=lambda:[lines.put(line) for line in proc.stdout],daemon=True).start();state={};seq=0;grants=[]
 def nodes(tree):
  yield tree
  for child in tree.get('children',[]):yield from nodes(child)
 def request(action=None,value=None,allow_calls=False,extra=None):
  global state,seq
  seq+=1;r={'request_id':seq,'host_api':2,'deadline_ms':5000,'type':'action' if action else 'render','state':state,'context':{},'grants':grants,'viewport':{'w':1000,'h':700}}
  if action:r['action']={'name':action,'args':{'value':value} if value is not None else {}}
  if extra:r['action']['args'].update(extra)
  proc.stdin.write(json.dumps(r)+'\n');proc.stdin.flush();t=time.monotonic();reply=json.loads(lines.get(timeout=5))
  assert reply['request_id']==seq and (allow_calls or not reply.get('calls'));state=reply['state'];allnodes=list(nodes(reply['tree']));assert len({n['id'] for n in allnodes})==len(allnodes)
  return reply,time.monotonic()-t
 def status(reply):return next(n['text'] for n in nodes(reply['tree']) if n['id']=='status')
 try:
  first,_=request();ids={n['id'] for n in nodes(first['tree'])};assert {'urls','format','out','download','cancel','status','check-providers'}.issubset(ids);checks.append('real GUI tree, unique controls and host-correlated replies')
  request('set_urls','https://gui.invalid/song');request('set_out',str(root/'output'));request('set_providers',str(providers));request('set_converter',str(a.converter));reply,elapsed=request('download');assert elapsed<2;checks.append('download action returns without holding host deadline')
  until=time.monotonic()+15
  while True:
   reply,_=request('status')
   if status(reply).startswith(('Finished','Download stopped')):break
   assert time.monotonic()<until;time.sleep(.1)
  assert status(reply).startswith('Finished.'),status(reply);assert len(list((root/'output').glob('*.mp3')))==1;checks.append('GUI download converts actual audio and reports completion without stdout contamination')
  import hashlib
  before=hashlib.sha256(audio.read_bytes()).hexdigest()
  request('set_local',str(audio));request('set_bitrate','320');request('convert_local');until=time.monotonic()+15
  while True:
   reply,_=request('status')
   if status(reply).startswith(('Finished','Conversion failed')):break
   assert time.monotonic()<until;time.sleep(.1)
  assert status(reply).startswith('Finished.'),status(reply)
  converted=root/'output'/'sample_320k.mp3';assert converted.is_file() and converted.stat().st_size>0
  assert Path(state['completed_file']).samefile(converted), (state['completed_file'], str(converted.resolve()))
  assert hashlib.sha256(audio.read_bytes()).hexdigest()==before
  checks.append('local conversion at 320 kbps preserves source and exposes completed path')
  decoded=subprocess.run([str(a.converter),'-nostdin','-v','error','-i',str(converted),'-f','null','-'],capture_output=True,timeout=15);assert decoded.returncode==0,decoded.stderr
  for rate in ('128','192','256'):
   request('set_bitrate',rate);request('convert_local');until=time.monotonic()+15
   while True:
    reply,_=request('status')
    if status(reply).startswith(('Finished','Conversion failed')):break
    assert time.monotonic()<until;time.sleep(.1)
   assert status(reply).startswith('Finished.'),status(reply)
   assert (root/'output'/('sample_'+rate+'k.mp3')).stat().st_size>0
  request('set_bitrate','320')
  checks.append('all four bitrate choices produce separate nonempty output; MP3 decodes')
  prior_urls=state['urls'];prior_playlist=state.get('playlist');reply,_=request('view_history')
  assert reply['tree']['kind']=='workspace' and len(state['history'])==5
  request('select_completed',extra={'index':0});chosen=state['completed_file'];request('status')
  assert state['completed_file']==chosen,'job completion must not steal history selection'
  reply,_=request('view_converter');assert any(n['id']=='convert-local' for n in nodes(reply['tree']))
  assert state['urls']==prior_urls and state.get('playlist')==prior_playlist
  request('view_downloader');checks.append('feature navigation preserves drafts; completed history keeps selection across job refresh')

  request('convert_local');until=time.monotonic()+10
  while True:
   reply,_=request('status')
   if status(reply).startswith('Conversion failed'):break
   assert time.monotonic()<until;time.sleep(.1)
  assert 'already exists' in status(reply)
  checks.append('repeat local conversion refuses overwrite')
  reply,_=request('send_library');assert 'host update' in status(reply)
  checks.append('ungranted Library handoff reports missing host support')
  grants.extend(['lab.open','library.add_reference']);request()
  reply,_=request('send_lab',allow_calls=True);assert reply['calls']==[{'method':'lab_open','path':state['completed_file']}]
  reply,_=request('send_library',allow_calls=True);assert reply['calls']==[{'method':'library_add_reference','path':state['completed_file']}]
  checks.append('granted handoffs emit the original completed path through the host broker')

  request('set_urls','https://unknown.invalid/song');request('download');until=time.monotonic()+10
  while True:
   reply,_=request('status')
   if 'failed' in status(reply) or status(reply).startswith('Download stopped'):break
   assert time.monotonic()<until;time.sleep(.1)
  assert 'no provider accepts' in status(reply),status(reply);checks.append('GUI displays the actual provider error')
  playlist=providers/'playlist';playlist.mkdir();fetches=root/'fetches.txt'
  playlist_body="import json,sys,shutil\nr=json.loads(sys.stdin.readline())\nv=r['verb']\nif v=='list':print(json.dumps({'ok':True,'items':[{'title':'First','url':'https://lists.invalid/first'},{'title':'Second','url':'https://lists.invalid/second'},{'title':'Unavailable','url':'','available':False}]}))\nelif v=='resolve':print(json.dumps({'ok':True,'id':r['url'].rsplit('/',1)[-1],'title':'Selected','container':'wav'}))\nelif v=='fetch':\n shutil.copyfile("+repr(str(audio))+",r['out'])\n with open("+repr(str(fetches))+",'a') as f:f.write(r['url']+'\\n')\n print(json.dumps({'ok':True}))\nelse:print(json.dumps({'ok':True}))\n"
  playlist_body=playlist_body.replace("if v=='list':print", "if v=='list':\n if r['url'].endswith('/slow-list'):__import__('time').sleep(.4)\n print")
  (playlist/'main.py').write_text(playlist_body);(playlist/'provider.json').write_text(json.dumps({'name':'playlist','hosts':['lists.invalid'],'run':[sys.executable,'main.py'],'timeout_secs':10}))
  request('set_urls','https://lists.invalid/playlist');request('inspect_playlist');until=time.monotonic()+15
  while True:
   reply,_=request('status')
   if status(reply).startswith(('Playlist loaded','Cannot preview')):break
   assert time.monotonic()<until;time.sleep(.1)
  assert status(reply).startswith('Playlist loaded'),status(reply)
  assert len(state['playlist'])==3 and not any(i['selected'] for i in state['playlist']) and not fetches.exists()
  assert next(n for n in nodes(reply['tree']) if n['id']=='playlist-0')['kind']=='toggle'
  checks.append('playlist preview populates unchecked rows without downloading audio')
  request('select_all');assert [i['selected'] for i in state['playlist']]==[True,True,False]
  request('select_none');assert not any(i['selected'] for i in state['playlist'])
  request('select_track',True,extra={'index':1});assert [i['selected'] for i in state['playlist']]==[False,True,False]
  playlist_link=state['urls'];request('download_selected');assert state['urls']==playlist_link;until=time.monotonic()+15
  while True:
   reply,_=request('status')
   if status(reply).startswith(('Finished','Download stopped')):break
   assert time.monotonic()<until;time.sleep(.1)
  assert status(reply).startswith('Finished.'),status(reply)
  assert fetches.read_text().splitlines()==['https://lists.invalid/second']
  checks.append('Select all/Clear selection honor unavailable tracks; only checked songs are fetched')
  for changed_key,changed_value in [('urls','https://lists.invalid/different'),('providers',str(root/'different-providers'))]:
   request('set_providers',str(providers));request('set_urls','https://lists.invalid/slow-list');request('inspect_playlist');request('set_'+changed_key,changed_value)
   assert state['playlist']==[]
   until=time.monotonic()+15
   while True:
    reply,_=request('status')
    if next(n for n in nodes(reply['tree']) if n['id']=='download')['action']:break
    assert time.monotonic()<until;time.sleep(.05)
   assert state['playlist']==[] and status(reply).startswith('Link changed'),status(reply)
  request('set_providers',str(providers));assert fetches.read_text().splitlines()==['https://lists.invalid/second']
  checks.append('changing link or provider clears selections and rejects delayed stale previews without fetching audio')
  hang=providers/'slow';hang.mkdir();(hang/'provider.json').write_text(json.dumps({'name':'slow','hosts':['slow.invalid'],'run':[sys.executable,'main.py'],'timeout_secs':20}));(hang/'main.py').write_text('import time;time.sleep(30)')
  request('set_urls','https://slow.invalid/song');request('download');reply,elapsed=request('cancel');assert elapsed<2 and 'Canceled' in status(reply);checks.append('cancel responds promptly and restores controls')
  reply,_=request('status');assert next(n for n in nodes(reply['tree']) if n['id']=='download')['action'];checks.append('controls usable after cancel')
 finally:
  proc.stdin.close();proc.wait(timeout=5);assert proc.returncode==0
print(json.dumps({'passed':len(checks),'checks':checks},indent=2))
