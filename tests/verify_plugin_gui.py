"""Executable workflow tests: inspection, serial queue, push updates and source-preserving conversion."""
import argparse,hashlib,json,queue,subprocess,sys,tempfile,threading,time,wave
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--exe',type=Path,required=True);p.add_argument('--converter',type=Path,required=True);p.add_argument('--work',type=Path);a=p.parse_args();checks=[]
def nodes(tree):
 yield tree
 for child in tree.get('children',[]):yield from nodes(child)
class Client:
 def __init__(self,state=None):
  self.state=state or {};self.context={};self.sequence=0;self.grants=[];self.events=queue.Queue();self.replies=queue.Queue()
  self.proc=subprocess.Popen([str(a.exe),'--amp-plugin'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True,encoding='utf8')
  def read():
   for line in self.proc.stdout:
    item=json.loads(line)
    (self.events if item=={'event':'invalidate'} else self.replies).put(item)
  threading.Thread(target=read,daemon=True).start()
 def request(self,name=None,value=None,**args):
  self.sequence+=1
  request={'request_id':self.sequence,'host_api':2,'deadline_ms':5000,'type':'action' if name else 'render','state':self.state,'context':self.context,'grants':self.grants,'viewport':{'w':1000,'h':700}}
  if name:
   request.pop('grants',None) # Real host actions carry context/state, never grants.
   if value is not None:args={'args':args,'value':value}
   request['action']={'name':name,'args':args}
  started=time.monotonic();self.proc.stdin.write(json.dumps(request)+'\n');self.proc.stdin.flush();reply=self.replies.get(timeout=5)
  assert reply['request_id']==self.sequence
  allnodes=list(nodes(reply['tree']));assert len(allnodes)==len({n['id'] for n in allnodes}),[n['id'] for n in allnodes]
  self.state=reply['state'];return reply,time.monotonic()-started
 def wait(self,predicate,seconds=15):
  deadline=time.monotonic()+seconds
  while True:
   reply,_=self.request()
   if predicate(self.state):return reply
   self.events.get(timeout=max(.01,deadline-time.monotonic()))
 def close(self):
  self.proc.stdin.close();self.proc.wait(timeout=5);assert self.proc.returncode==0
with tempfile.TemporaryDirectory(dir=a.work) as temporary:
 root=Path(temporary);providers=root/'providers';provider=providers/'fixture';provider.mkdir(parents=True);audio=root/'sample.wav';fetches=root/'fetches.txt';verbs=root/'verbs.txt'
 with wave.open(str(audio),'wb') as f:f.setparams((1,2,8000,0,'NONE','none'));f.writeframes(b'\0\0'*8000)
 import struct,zlib
 def chunk(kind,data):return struct.pack('>I',len(data))+kind+data+struct.pack('>I',zlib.crc32(kind+data))
 thumbnail=list(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',1,1,8,2,0,0,0))+chunk(b'IDAT',zlib.compress(b'\x00\xff\x00\x00'))+chunk(b'IEND',b''))
 corpus=json.loads((Path(__file__).parent/'name_matches.json').read_text(encoding='utf-8'));ownership_rows=[dict(c['name'],url=f'https://gui.invalid/owned-{i}',available=True) for i,c in enumerate(corpus['cases'])]
 body=f"""import json,sys,shutil,time
from pathlib import Path
r=json.load(sys.stdin);verb=r['verb'];url=r.get('url','');slug=url.rsplit('/',1)[-1]
with open({str(verbs)!r},'a') as f:f.write(verb+'\\n')
if verb=='inspect':
 if slug=='slow-inspect':time.sleep(.4)
 if slug=='unsupported':print(json.dumps({{'ok':False,'error':'Inspection unavailable'}}));sys.exit()
 playlist=slug=='playlist'
 result={{'ok':True,'kind':'playlist' if playlist else 'song','title':'Fixture playlist' if playlist else slug,'artist':'Fixture artist','quality':'128 kbps source','artwork':{{'mime':'image/png','bytes':{thumbnail!r}}}}}
 if playlist:result['items']=[{{'title':'First','artist':'Artist one','url':'https://gui.invalid/first','available':True}},{{'title':'Second','url':'https://gui.invalid/second','available':True}},{{'title':'Missing','url':'','available':False}}]
 if slug=='owned':result.update(kind='playlist',items={ownership_rows!r})
 print(json.dumps(result))
elif verb=='resolve':print(json.dumps({{'ok':True,'id':slug,'title':slug,'container':'wav'}}))
elif verb=='fetch':
 if slug.startswith('delay'):time.sleep(.6)
 if slug=='fail':print(json.dumps({{'ok':False,'error':'Fixture transfer failed'}}));sys.exit()
 shutil.copyfile({str(audio)!r},r['out'])
 with open({str(fetches)!r},'a') as f:f.write(url+'\\n')
 print(json.dumps({{'ok':True}}))
else:print(json.dumps({{'ok':True}}))
"""
 (provider/'main.py').write_text(body,encoding='utf-8');(provider/'provider.json').write_text(json.dumps({'name':'fixture','hosts':['gui.invalid'],'run':[sys.executable,'main.py'],'timeout_secs':10}))
 client=Client()
 try:
  reply,_=client.request();left=reply['tree']['children'][0];leftids={n['id'] for n in nodes(left)}
  assert {'urls','clear-url','confirm-url','queue-card','converter-card','history-card'}.issubset(leftids)
  assert not {'out','providers','converter','format','check-providers'}.intersection(leftids)
  assert next(n for n in nodes(left) if n['id']=='url-entry')['kind']=='input_actions'
  assert next(n for n in nodes(left) if n['id']=='confirm-url')['action']['name']=='inspect_source'
  checks.append('minimal left cards and explicit Clear/Inspect; detailed controls stay on the right')
  client.request('set_providers',str(providers));client.request('set_converter',str(a.converter));client.request('set_out',str(root/'output'));client.request('set_urls','https://gui.invalid/song')
  assert not verbs.exists(),'typing must not inspect or fetch'
  reply,elapsed=client.request('inspect_source');assert elapsed<2
  reply=client.wait(lambda s:(s.get('inspection') or {}).get('title')=='song')
  info=client.state['inspection'];assert info['kind']=='song' and info['quality']=='128 kbps source' and info['artist']=='Fixture artist' and info['artwork']['bytes']==thumbnail
  assert client.state['playlist'][0]['selected'] and not fetches.exists()
  assert next(n for n in nodes(reply['tree']) if n['id']=='download')['text']=='Start download'
  assert any(n['id']=='download' for n in nodes(next(n for n in nodes(reply['tree']) if n['id']=='result-actions'))), 'Start download must stay in the fixed bottom action bar'
  checks.append('inspection pushes a song card with artwork, metadata and source quality without audio fetching')
  # Interrupted history must reserve actual bytes, not imaginary future files.
  history_client=Client(dict(client.state))
  try:
   template={'id':1,'spec':{'title':'Old batch','source':'https://gui.invalid/old','urls':['https://gui.invalid/'+('x'*80)+str(i) for i in range(148)],'local':None,'out':str(root/('folder'*15)),'providers':str(providers),'converter':str(a.converter),'format':'MP3','bitrate':'192'},'phase':'Interrupted','done':0,'total':148,'failed':0,'detail':'App closed','files':[]}
   history_client.state['transfers']=[dict(template,id=i+1) for i in range(4)]
   history_client.state['playlist']=[{'url':'https://gui.invalid/'+('good'*20)+str(i),'title':str(i),'selected':True,'available':True} for i in range(148)]
   reply,_=history_client.request('start_download')
   assert history_client.state['view']=='queue', 'interrupted history must not block a new batch'
   assert len(history_client.state['transfers'])==5
  finally:history_client.close()
  checks.append('four interrupted large batches do not reserve nonexistent future files or block Start')
  client.request('clear_url');assert client.state['urls']=='' and client.state['inspection'] is None and client.state['playlist']==[]
  checks.append('Clear removes URL and stale result without starting a job')
  def inspect(url):
   client.request('set_urls','https://gui.invalid/'+url);client.request('inspect_source')
   return client.wait(lambda s:(s.get('inspection') or {}).get('source')=='https://gui.invalid/'+url)
  def record(identity):return next(r for r in client.state['transfers'] if r['id']==identity)
  inspect('delay-one');client.request('start_download');first=client.state['selected_job'];assert client.state['view']=='queue', 'Start must open visible queue progress';client.request('start_download');assert len(client.state['transfers'])==1, 'repeated Start must not queue the same active batch twice';client.request('clear_url')
  inspect('delay-two');client.request('set_out',str(root/'other'));client.request('start_download');second=client.state['selected_job']
  assert first!=second and len(client.state['transfers'])==2
  reply,_=client.request('view_queue');assert len([n for n in nodes(reply['tree']) if n['kind']=='card' and n['id'] in [f'job-{first}',f'job-{second}']])==2
  reply=client.wait(lambda s:all(r['phase']=='Finished' for r in s['transfers']))
  records=client.state['transfers'];assert records[0]['spec']['out']==str(root/'output') and records[1]['spec']['out']==str(root/'other')
  assert all(r['done']==r['total']==1 and len(r['files'])==1 for r in records)
  assert all(Path(r['files'][0]).is_file() for r in records)
  checks.append('multiple jobs serialize through pushed changes and retain their own output settings')
  assert next(n for n in nodes(reply['tree']) if n['id']==f'job-{first}-progress')['value']==1
  assert next(n for n in nodes(reply['tree']) if n['id']==f'job-{first}-folder')['action']['name']=='open_folder'
  checks.append('each queue process has progress and Explorer/Library/Lab actions')
  client.request('view_downloader');reply=inspect('unrelated-source')
  assert next(n for n in nodes(reply['tree']) if n['id']=='result-library')['action'] is None
  assert next(n for n in nodes(reply['tree']) if n['id']=='completed-file')['text']=='No completed file for this source'
  assert next(n for n in nodes(reply['tree']) if n['id']=='transfer-progress')['value']==0
  checks.append('new source never inherits another job progress or completed-file actions')
  inspect('playlist');assert len(client.state['playlist'])==3 and not any(i['selected'] for i in client.state['playlist'])
  reply,_=client.request('view_importer');assert client.state['view']=='importer'
  assert any(n['id']=='playlist-import-card' and n['text']=='Playlist importer' for n in nodes(reply['tree']))
  assert next(n for n in nodes(reply['tree']) if n['id']=='create-library-playlist')['action'] is None
  client.context['playlist_names_import']=True;client.context['playlist_source_slots']=True;client.grants=['library.add_reference'];client.request()
  prior_reads=verbs.read_text();prior_audio=fetches.read_text()
  reply,_=client.request('import_playlist_library')
  assert reply['calls'][0]['method']=='library_playlist_import_names'
  assert len(reply['calls'][0]['tracks'])==3, 'metadata import keeps unavailable/missing rows'
  assert verbs.read_text()==prior_reads and fetches.read_text()==prior_audio, 'Library handoff never fetches audio'
  client.grants=[];client.context={};client.request();client.request('view_downloader')
  checks.append('separate Playlist importer opens reviewable ordered metadata handoff without downloading')
  client.context['playlist_service_reader']=True;client.grants=['library.add_reference'];client.request()
  reply,_=client.request('read_service_playlist')
  assert reply['calls']==[{'method':'library_playlist_read','url':'https://gui.invalid/playlist'}], 'real Action envelope must use granted host session'
  reply,_=client.request();assert not reply['calls'], 'renders must never deliver Library operations'
  checks.append('service reader uses real action envelope and renders remain side-effect free')
  client.grants=[];client.context={};client.request()


  prior=fetches.read_text();client.request('select_all');assert [i['selected'] for i in client.state['playlist']]==[True,True,False]
  client.request('select_none');client.request('select_track',True,index=1);client.request();assert client.state['playlist'][1]['selected'], 'host-shaped checkbox action must survive render';client.request('start_download');playlist_job=client.state['selected_job']
  client.wait(lambda s:record(playlist_job)['phase']=='Finished')
  assert fetches.read_text()==prior+'https://gui.invalid/second\n'
  checks.append('playlist selections exclude unavailable rows and fetch only checked songs')
  client.request('select_all');client.request('start_download');batch=client.state['selected_job'];client.wait(lambda s:record(batch)['phase']=='Finished')
  reply,_=client.request('send_library',job=batch);assert not reply['calls']
  client.grants=['library.add_reference','lab.open'];client.request();reply,_=client.request('send_library',job=batch)
  assert len(reply['calls'])==1 and reply['calls'][0]['method']=='library_add_references' and len(reply['calls'][0]['paths'])==2
  reply,_=client.request('send_lab',job=batch);assert len(reply['calls'])==1 and reply['calls'][0]['method']=='lab_open' and Path(reply['calls'][0]['path']).is_file()
  checks.append('granted Library handoff references the full batch; Lab opens a completed original path')
  chosen_file=record(batch)['files'][0]
  client.request('check_completed_file',True,file=chosen_file);client.request()
  assert chosen_file in client.state['completed_checks']
  reply,_=client.request('send_library',job=batch,selected_only=True)
  assert reply['calls'][0]['paths']==[chosen_file], 'selected handoff must not import the whole batch'
  reply,_=client.request('send_lab',job=batch,selected_only=True)
  assert reply['calls'][0]['path']==chosen_file
  for action in ['preview_file','stop_preview','send_player']:
   reply,_=client.request(action,job=batch,selected_only=True);assert not reply['calls']
  client.grants+=['preview.play','player.play_file'];reply,_=client.request()
  assert not reply['calls']
  for action,method in [('preview_file','preview_play'),('send_player','player_play_file')]:
   reply,_=client.request(action,job=batch,selected_only=True)
   assert reply['calls']==[{'method':method,'path':chosen_file}]
  reply,_=client.request('stop_preview')
  assert reply['calls']==[{'method':'preview_stop'}]
  checks.append('playback grants are independent and use the checked file')
  client.request('check_completed_file',False,file=chosen_file)
  reply,_=client.request('send_library',job=batch,selected_only=True);assert not reply['calls']
  client.request('view_history');reply,_=client.request()
  assert any(n['id']=='history-file-0' and n['kind']=='toggle' for n in nodes(reply['tree']))
  checks.append('completed files have persistent checkboxes and selected-only Library/Lab handoffs')
  client.request('check_completed_file',True,file=chosen_file)
  reply,_=client.request('send_playlist',job=batch,selected_only=True);assert not reply['calls'],'older hosts must not receive unknown playlist calls'
  client.context['playlist_import']=True;client.request()
  reply,_=client.request('send_playlist',job=batch,selected_only=True)
  assert reply['calls']==[{'method':'library_playlist_import','paths':[chosen_file],'name':'Fixture playlist'}]
  assert Path(chosen_file).is_file()
  other_file=record(batch)['files'][1]
  client.request('check_completed_file',False,file=chosen_file);client.request('check_completed_file',True,file=other_file);client.request('check_completed_file',True,file=chosen_file)
  reply,_=client.request('send_playlist',job=batch,selected_only=True)
  assert reply['calls'][0]['paths']==record(batch)['files'], 'checkbox click order must not change source playlist order'
  client.request('check_completed_file',False,file=other_file)
  client.request('check_completed_file',False,file=chosen_file)
  checks.append('selected playlist handoff carries source name/order and refuses unsupported hosts')


  inspect('fail');client.request('start_download');failed=client.state['selected_job'];inspect('good-after-failure');client.request('start_download');good=client.state['selected_job']
  client.wait(lambda s:record(good)['phase']=='Finished');assert record(failed)['phase']=='Failed'
  checks.append('failed jobs remain visible without aborting later queued work')
  inspect('playlist');client.state['playlist'][1]['url']='https://gui.invalid/fail';client.request('select_all');client.request('start_download');partial=client.state['selected_job']
  reply=client.wait(lambda s:record(partial)['phase']=='Failed')
  assert record(partial)['failed']==1 and len(record(partial)['files'])==1
  assert next(n for n in nodes(reply['tree']) if n['id']==f'job-{partial}-errors')['kind']=='details'
  detail=next(n for n in nodes(reply['tree']) if n['id']==f'job-{partial}-detail')['text']
  assert '1 files ready' in detail and 'Fixture transfer failed' not in detail
  assert next(n for n in nodes(reply['tree']) if n['id']==f'job-{partial}-progress-label')['text'].startswith('Completed with errors')
  client.request('select_completed_files',job=partial,all=True)
  reply,_=client.request('send_library',job=partial,selected_only=True)
  assert reply['calls'][0]['paths']==record(partial)['files']
  checks.append('partial success shows usable files with a concise summary and collapsed diagnostics')

  original_hash=hashlib.sha256(audio.read_bytes()).hexdigest();client.request('set_local',str(audio));client.request('view_converter')
  for rate in ('128','192','256','320'):
   client.request('set_bitrate',rate);client.request('convert_local');identity=client.state['selected_job'];client.wait(lambda s:record(identity)['phase']=='Finished')
   file=root/'other'/f'sample_{rate}k.mp3';assert file.is_file() and file.stat().st_size>0
   decode=subprocess.run([str(a.converter),'-nostdin','-v','error','-i',str(file),'-f','null','-'],capture_output=True,timeout=15);assert decode.returncode==0,decode.stderr
  assert hashlib.sha256(audio.read_bytes()).hexdigest()==original_hash
  checks.append('all four conversion bitrates decode and preserve the source hash')
  client.request('convert_local');identity=client.state['selected_job'];client.wait(lambda s:record(identity)['phase']=='Failed')
  assert 'already exists' in record(identity)['detail'];checks.append('repeat conversions refuse overwrite')
  client.request('set_urls','https://gui.invalid/slow-inspect');client.request('inspect_source');client.request('set_urls','https://gui.invalid/changed')
  client.wait(lambda s:not s['inspecting']);assert client.state['inspection'] is None and client.state['playlist']==[]
  checks.append('a late inspection cannot repopulate a changed link')
  inspect('delay-cancel');client.request('start_download');cancelled=client.state['selected_job'];inspect('after-cancel');client.request('start_download');successor=client.state['selected_job'];client.request('cancel_job',job=cancelled)
  client.wait(lambda s:record(successor)['phase']=='Finished');assert record(cancelled)['phase']=='Canceled'
  checks.append('per-job cancellation preserves later queued work')
  client.request('view_queue');client.request('remove_job',job=cancelled)
  assert all(r['id']!=cancelled for r in client.state['transfers'])
  assert record(successor)['phase']=='Finished'
  inspect('delay-cancel-all-a');client.request('start_download');cancel_a=client.state['selected_job']
  inspect('delay-cancel-all-b');client.request('start_download');cancel_b=client.state['selected_job']
  client.request('cancel_all');client.wait(lambda s:all(record(i)['phase']=='Canceled' for i in (cancel_a,cancel_b)))
  assert all(Path(r['files'][0]).is_file() for r in client.state['transfers'] if r['files'])
  checks.append('remove stopped batch and cancel all preserve completed files and other history')

  client.request('view_downloader');client.request('set_urls','https://gui.invalid/unsupported');client.request('inspect_source');reply=client.wait(lambda s:not s['inspecting'])
  assert 'Inspection unavailable' in next(n for n in nodes(reply['tree']) if n['id']=='status')['text']
  assert verbs.read_text().splitlines().count('list')==0
  checks.append('unsupported inspection reports failure without silently changing provider verbs')
  snapshot=root/'library-names.json';document={'schema':1,'revision':'one','available':True,'tracks':[{'artist':'Unrelated','title':f'Other {i}','filename':f'{i}.mp3'} for i in range(600)]+corpus['library']+[{'artist':'Fixture artist','title':'song','filename':'existing-song.mp3'}]};snapshot.write_text(json.dumps(document),encoding='utf-8')
  client.context={'library_names':{'schema':1,'revision':'one','path':str(snapshot)}};client.grants.append('library.read');prior=fetches.read_text()
  reply=inspect('song');assert client.state['playlist'][0]['ownership']=='have' and not client.state['playlist'][0]['selected']
  assert any(n['id']=='playlist-0' and n['kind']=='ownership_toggle' for n in nodes(reply['tree']))
  client.request('select_track',True,index=0);reply,_=client.request();assert client.state['playlist'][0]['selected'] and next(n for n in nodes(reply['tree']) if n['id']=='download')['action'] is not None
  checks.append('an owned single-song link keeps a visible manual download override')
  reply=inspect('owned');expected=[c['status'] for c in corpus['cases']]
  assert [r['ownership'] for r in client.state['playlist']]==expected
  assert [r['selected'] for r in client.state['playlist']]==[v=='missing' for v in expected]
  count=next(n for n in nodes(reply['tree']) if n['id']=='ownership-counts')['text'];assert count==f"{expected.count('have')} have · {expected.count('maybe')} might have · {expected.count('missing')} missing"
  checks.append('shared fixture playlist has correct ownership counts/colors and missing-only defaults')
  client.request('filter_have');reply,_=client.request();assert len([n for n in nodes(reply['tree']) if n['kind']=='ownership_toggle'])==expected.count('have')
  client.request('filter_maybe');reply,_=client.request();assert len([n for n in nodes(reply['tree']) if n['kind']=='ownership_toggle'])==expected.count('maybe')
  client.request('filter_missing');reply,_=client.request();assert len([n for n in nodes(reply['tree']) if n['kind']=='ownership_toggle'])==expected.count('missing')
  client.request('filter_all');reply,_=client.request('expand_match',index=0);assert any(n['id']=='matched-0-0' and 'crazy.mp3' in n['text'] for n in nodes(reply['tree']))
  copied=next(n for n in nodes(reply['tree']) if n['id']=='copy-missing')['value'];assert copied=='Other - Missing Song\nStranger - September'
  assert fetches.read_text()==prior and not reply['calls'];checks.append('filters, expandable Library matches and copy list work without fetches or Library writes')
  client.request('select_track',True,index=0);client.request('select_track',True,index=1);client.request('select_track',False,index=1);client.request();assert client.state['playlist'][0]['selected'] and not client.state['playlist'][1]['selected']
  snapshot.write_text('invalid',encoding='utf-8');client.request();assert client.state['playlist'][0]['ownership']=='have','session cache must not reread on render'
  document.update(revision='two',tracks=[]);snapshot.write_text(json.dumps(document),encoding='utf-8');client.context['library_names']['revision']='two';client.request();assert all(r['ownership']=='missing' for r in client.state['playlist']) and client.state['playlist'][0]['selected'] and not client.state['playlist'][1]['selected']
  client.request('select_missing');assert all(r['selected'] for r in client.state['playlist']);checks.append('Library change refreshes name cache without overwriting manual selections')
  client.request('filter_have');client.context={};reply,_=client.request();assert client.state['ownership_filter']=='all';assert any(n['id']=='ownership-unavailable' for n in nodes(reply['tree'])) and not any(n['kind']=='ownership_toggle' for n in nodes(reply['tree']));checks.append('older or unavailable hosts show an uncolored preview and explicit unavailable message')
  saved=json.loads(json.dumps(client.state));saved['transfers'][-1]['phase']='Downloading';before=fetches.read_text();client.close();client=None
  restored=Client(saved)
  try:
   restored.request();assert restored.state['transfers'][-1]['phase']=='Interrupted';assert fetches.read_text()==before
   checks.append('restart retains history and marks unfinished work Interrupted without replay')
  finally:restored.close()
 finally:
  if client is not None:client.close()
print(json.dumps({'passed':len(checks),'checks':checks},indent=2))
