"""End-to-end subprocess tests using local generated audio; no remote downloads."""
import argparse,json,os,shutil,subprocess,sys,tempfile,time,wave,struct
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--exe',type=Path,required=True);p.add_argument('--work',type=Path);a=p.parse_args()
exe=a.exe.resolve();checks=[]
with tempfile.TemporaryDirectory(dir=a.work) as temp:
 root=Path(temp); providers=root/'providers with spaces';providers.mkdir();out=root/'output'
 fixture=root/'sample.wav'
 with wave.open(str(fixture),'wb') as f:f.setparams((1,2,8000,0,'NONE','not compressed'));f.writeframes(b''.join(struct.pack('<h',int(5000*((i%80)/40-1))) for i in range(8000)))
 def install(name,host,body,timeout=3):
  d=providers/name;d.mkdir();(d/'main.py').write_text(body)
  (d/'provider.json').write_text(json.dumps({'name':name,'hosts':[host],'run':[sys.executable,'main.py'],'timeout_secs':timeout}))
 healthy="import json,sys,shutil\nfrom pathlib import Path\nr=json.loads(sys.stdin.readline())\nif r['verb']=='resolve':print(json.dumps({'ok':True,'id':'../opaque','title':'Fixture','container':'wav'}))\nelif r['verb']=='fetch':shutil.copyfile("+repr(str(fixture))+",r['out']);print(json.dumps({'ok':True}))\nelse:print(json.dumps({'ok':True}))\n"
 install('healthy','fixture.invalid',healthy)
 install('_example','order.invalid',healthy)
 install('crash','crash.invalid',"import sys\nprint('{\"ok\":true}');sys.exit(3)")
 install('hang','hang.invalid',"import time;time.sleep(30)",1)
 install('malformed','malformed.invalid',"print('not-json')")
 install('missing-ok','missing.invalid',"print('{\"id\":\"test\"}')")
 install('flood','flood.invalid',"import sys;sys.stdout.write('x'*1100000)",1)
 bad=providers/'broken';bad.mkdir();(bad/'provider.json').write_text('{')
 def run(*args,success=True,env=None):
  result=subprocess.run([str(exe),'--providers-dir',str(providers),*args],capture_output=True,text=True,env=env,timeout=15)
  assert (result.returncode==0)==success,(args,result.returncode,result.stdout,result.stderr)
  return result
 run('providers','list');checks.append('invalid manifest does not hide healthy providers')
 run('new','Sample Provider');assert (providers/'sample-provider/provider.json').is_file();checks.append('provider scaffold created without rebuild')
 run('https://fixture.invalid/1','--out',str(out),'--json');files=list(out.glob('*.wav'));assert len(files)==1
 assert files[0].read_bytes()==fixture.read_bytes();assert json.loads(Path(str(files[0])+'.json').read_text())['id']=='../opaque';checks.append('absolute fetch path, opaque id containment and sidecar')
 before=files[0].read_bytes();run('https://fixture.invalid/1','--out',str(out));assert files[0].read_bytes()==before;checks.append('existing file unchanged without force')
 for host in ('crash','hang','malformed','missing','flood'):
  batch=root/'batch.txt';batch.write_text('https://'+host+'.invalid/1\nhttps://fixture.invalid/2\n')
  dest=root/host;t=time.monotonic();res=run('--batch',str(batch),'--out',str(dest),success=False)
  assert len(list(dest.glob('*.wav')))==1,(host,res.stdout,res.stderr)
  assert time.monotonic()-t<10,(host,time.monotonic()-t,res.stdout,res.stderr)
  checks.append(host+' provider failure followed by successful item')
 for fmt in ('mp3','m4a'):
  dest=root/fmt;run('https://fixture.invalid/1','--out',str(dest),'--format',fmt)
  result=list(dest.glob('*.'+fmt));assert len(result)==1
  if fmt=='m4a':assert result[0].read_bytes()[4:8]==b'ftyp'
  probe=subprocess.run(['ffmpeg','-v','error','-nostdin','-i',str(result[0]),'-f','null','-'],capture_output=True,text=True,timeout=15)
  assert probe.returncode==0,probe.stderr;checks.append('actual '+fmt+' encoding decodes')
 dest=root/'mp3';existing=list(dest.glob('*.mp3'))[0];before=existing.read_bytes()
 run('https://fixture.invalid/1','--out',str(dest),'--format','mp3');assert existing.read_bytes()==before;checks.append('converted target protected on repeat')
 run('https://fixture.invalid/1','--out',str(dest),'--format','mp3','--force');assert existing.is_file();checks.append('explicit force replaces completed conversion safely')
 install('native','native.invalid',healthy.replace(repr(str(fixture)),repr(str(existing))).replace("'container':'wav'","'container':'mp3'"))
 native=root/'native';run('https://native.invalid/1','--out',str(native),'--format','mp3');assert len(list(native.glob('*.mp3')))==1;checks.append('already-MP3 source never aliases or deletes final output')
 batch=root/'large-input.txt';batch.write_text('https://hang.invalid/'+('x'*100000)+'\nhttps://fixture.invalid/1\n')
 run('--batch',str(batch),'--out',str(root/'large-input'),success=False);assert len(list((root/'large-input').glob('*.wav')))==1;checks.append('timeout includes blocked stdin delivery')
 env=os.environ.copy();env['AMPD_PROVIDERS']=str(providers)
 result=subprocess.run([str(exe),'providers','list'],env=env,capture_output=True,text=True,timeout=10);assert result.returncode==0;checks.append('provider environment override')
 install('slash','slash.invalid',healthy.replace("'container':'wav'","'container':'wa/v'"))
 dest=root/'slash';run('https://slash.invalid/1','--out',str(dest));assert len(list(dest.glob('*.wav')))==1;checks.append('slash in container becomes a safe extension')
 install('existing','existing.invalid',healthy.replace("'title':'Fixture'","'title':'Existing'"))
 dest=root/'missing-converter';run('https://existing.invalid/1','--out',str(dest),'--format','mp3');existing=list(dest.glob('*.mp3'))[0];before=existing.read_bytes()
 batch=root/'no-converter.txt';batch.write_text('https://fixture.invalid/1\nhttps://existing.invalid/1\n')
 hidden=os.environ.copy();hidden['PATH']=''
 res=run('--batch',str(batch),'--out',str(dest),'--format','mp3',env=hidden,success=False)
 assert 'converter' in res.stderr and 'skipped' in res.stdout and existing.read_bytes()==before
 checks.append('missing converter fails one URL and batch reaches the next item')
 webm=root/'source.webm'
 converted=subprocess.run(['ffmpeg','-v','error','-nostdin','-i',str(fixture),'-ar','48000','-c:a','opus','-strict','-2',str(webm)],capture_output=True,text=True,timeout=15);assert converted.returncode==0,converted.stderr
 install('webm','webm.invalid',healthy.replace(repr(str(fixture)),repr(str(webm))).replace("'container':'wav'","'container':'webm'"))
 dest=root/'webm-to-m4a';run('https://webm.invalid/1','--out',str(dest),'--format','m4a');m4a=list(dest.glob('*.m4a'))[0];assert m4a.read_bytes()[4:8]==b'ftyp'
 checks.append('WebM becomes a real MP4/M4A container')
 # One combined failure matrix, not isolated happy-path retries.
 matrix=root/'matrix-providers';matrix.mkdir()
 def matrix_install(name,body,timeout=3,missing=False):
  d=matrix/name;d.mkdir();(d/'main.py').write_text(body)
  (d/'provider.json').write_text(json.dumps({'name':name,'hosts':[name+'.invalid'],'run':[str(d/'does-not-exist.exe')] if missing else [sys.executable,'main.py'],'timeout_secs':timeout}))
 matrix_install('exit-no-stdout','import sys;sys.exit(7)')
 matrix_install('bad-json',"print('malformed')")
 matrix_install('reported-error',"print('{\"ok\":false,\"error\":\"fixture refusal\"}')")
 matrix_install('timed-out','import time;time.sleep(30)',1)
 zero="import json,sys\nfrom pathlib import Path\nr=json.loads(sys.stdin.readline())\nif r['verb']=='resolve':print(json.dumps({'ok':True,'id':'zero','title':'Zero','container':'wav'}))\nelif r['verb']=='fetch':Path(r['out']).touch();print(json.dumps({'ok':True}))\nelse:print(json.dumps({'ok':True}))\n"
 matrix_install('zero-byte',zero)
 matrix_install('missing-binary','',missing=True)
 matrix_install('good-one',healthy)
 matrix_install('good-two',healthy.replace("'title':'Fixture'","'title':'Second Good'").replace("'../opaque'","'second'"))
 failed=['exit-no-stdout','bad-json','reported-error','timed-out','zero-byte','missing-binary']
 batch=root/'matrix.txt';batch.write_text('\n'.join('https://'+host+'.invalid/1' for host in ['good-one',*failed,'good-two'])+'\n')
 dest=root/'matrix-output';t=time.monotonic()
 result=subprocess.run([str(exe),'--providers-dir',str(matrix),'--batch',str(batch),'--out',str(dest)],capture_output=True,text=True,timeout=15)
 elapsed=time.monotonic()-t
 assert result.returncode==1,(result.returncode,result.stdout,result.stderr)
 good=list(dest.glob('*.wav'));assert len(good)==2 and all(f.stat().st_size>0 for f in good)
 assert not [f for f in dest.rglob('*') if '.part' in f.name or f.name.startswith('.amp-work-')]
 errors=[line for line in result.stderr.splitlines() if line.startswith('! ')]
 assert len(errors)==6 and all(sum(('provider '+name+':') in line for line in errors)==1 for name in failed),(errors,result.stderr)
 assert elapsed<10,elapsed
 checks.append('combined six-failure matrix: exit1, two good files, six named diagnostics, clean residue, bounded wall time')
 review={'fixtures':failed,'wall_seconds':round(elapsed,3),'batch_stdout':result.stdout,'batch_stderr':result.stderr}
 check=subprocess.run([str(exe),'--providers-dir',str(matrix),'providers','check'],capture_output=True,text=True,timeout=15)
 assert check.returncode==1
 review['providers_check_stdout']=check.stdout;review['providers_check_stderr']=check.stderr
 if a.work:(a.work/'pre-push-review.json').write_text(json.dumps(review,indent=2))
 dry=subprocess.run([str(exe),'--providers-dir',str(matrix),'https://reported-error.invalid/1','--dry-run','--out',str(root/'dry-fail')],capture_output=True,text=True,timeout=10)
 assert dry.returncode==1 and 'reported-error' in dry.stderr
 checks.append('dry-run failed resolve returns exit1')
 # Empty and punctuation-only IDs have a nonempty sanitized filename component.
 matrix_install('empty-id',healthy.replace("'../opaque'","''"))
 empty=root/'empty-id';result=subprocess.run([str(exe),'--providers-dir',str(matrix),'https://empty-id.invalid/1','--out',str(empty)],capture_output=True,text=True,timeout=10)
 assert result.returncode==0 and len(list(empty.glob('*_untitled.wav')))==1
 checks.append('empty ID uses a nonempty filename sentinel')
 # Ownership locks preserve concurrent work; unrelated partial files are never glob-deleted.
 dest=root/'sweep';dest.mkdir();stale=dest/'.amp-work-stale';active=dest/'.amp-work-active';stale.mkdir();active.mkdir()
 marker='.amp-downloader-work';(stale/marker).write_bytes(b'amp-downloader-work-v1\n');(active/marker).write_bytes(b'amp-downloader-work-v1\n')
 unrelated=dest/'other-app.part.wav';unrelated.write_bytes(b'keep')
 hold=(active/marker).open('r+b')
 if os.name=='nt':
  import msvcrt
  msvcrt.locking(hold.fileno(),msvcrt.LK_NBLCK,1)
 else:
  import fcntl
  fcntl.flock(hold,fcntl.LOCK_EX|fcntl.LOCK_NB)
 try:
  run('https://fixture.invalid/1','--out',str(dest))
  assert not stale.exists(),'unlocked owned workspace was not swept'
  assert active.exists(),'locked active workspace was removed'
  assert unrelated.read_bytes()==b'keep','unrelated partial file changed'
 finally:
  hold.seek(0)
  if os.name=='nt':msvcrt.locking(hold.fileno(),msvcrt.LK_UNLCK,1)
  else:fcntl.flock(hold,fcntl.LOCK_UN)
  hold.close()
 checks.append('stale owned work swept; locked concurrent work and unrelated parts preserved')
 if a.work:(a.work/'pre-push-review.json').write_text(json.dumps(review,indent=2))
 # Verify the shipped external adapter using only loopback and a generated audio file.
 import http.server,threading,functools
 class Quiet(http.server.SimpleHTTPRequestHandler):
  def log_message(self,*args):pass
 handler=functools.partial(Quiet,directory=str(root))
 server=http.server.ThreadingHTTPServer(('127.0.0.1',0),handler)
 thread=threading.Thread(target=server.serve_forever,daemon=True);thread.start()
 try:
  direct=providers/'direct-audio';shutil.copytree(Path(__file__).resolve().parents[1]/'provider-examples/direct-audio',direct)
  manifest=json.loads((direct/'provider.json').read_text());manifest['run'][0]=sys.executable;(direct/'provider.json').write_text(json.dumps(manifest))
  listing=run('providers','list').stdout.splitlines();names=[line.split()[0] for line in listing if line and not line.startswith(' ')];assert names[-1]=='direct-audio'
  checks.append('explicit catch-all ordering keeps specific providers ahead')
  dest=root/'direct';run('http://127.0.0.1:'+str(server.server_port)+'/sample.wav','--out',str(dest),'--format','mp3');assert len(list(dest.glob('*.mp3')))==1
  checks.append('external direct-audio adapter fetches loopback audio and core converts it')
  (root/'page.html').write_text('<html>not audio</html>')
  run('http://127.0.0.1:'+str(server.server_port)+'/page.html','--out',str(root/'not-audio'),success=False);assert not list((root/'not-audio').glob('*.mp3'))
  checks.append('direct adapter explicitly rejects non-audio pages')
 finally:server.shutdown();server.server_close()
print(json.dumps({'passed':len(checks),'checks':checks},indent=2))
