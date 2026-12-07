"""Qualify the packaged provider/runtime with loopback audio and no ambient Python."""
import argparse,functools,http.server,json,os,subprocess,sys,tempfile,threading,wave,zipfile
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--package',type=Path,required=True);p.add_argument('--converter',type=Path,required=True);a=p.parse_args()
with tempfile.TemporaryDirectory(prefix='amp-downloader-package-') as temporary:
 root=Path(temporary);package=root/'plugin';package.mkdir()
 with zipfile.ZipFile(a.package) as archive:archive.extractall(package)
 audio=root/'tone.wav'
 with wave.open(str(audio),'wb') as output:output.setparams((1,2,44100,0,'NONE','none'));output.writeframes(b'\0\0'*44100)
 class Quiet(http.server.SimpleHTTPRequestHandler):
  def log_message(self,*args):pass
 server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(Quiet,directory=str(root)));threading.Thread(target=server.serve_forever,daemon=True).start()
 try:
  env=os.environ.copy();env['PATH']=str(a.converter.parent)
  inspected=subprocess.run([str(package/'bin/runtime/python/python.exe'),str(package/'bin/providers/direct-audio/main.py')],input=json.dumps({'verb':'inspect','url':f'http://127.0.0.1:{server.server_port}/tone.wav'})+'\n',capture_output=True,text=True,env=env,timeout=15)
  info=json.loads(inspected.stdout);assert inspected.returncode==0 and info['ok'] and info['kind']=='song' and info['title']=='tone' and 'source' in info['quality'],(inspected.stdout,inspected.stderr)
  assert not (root/'output').exists(),'inspection cannot create downloaded audio'
  result=subprocess.run([str(package/'bin/amp-downloader.exe'),'--providers-dir',str(package/'bin/providers'),f'http://127.0.0.1:{server.server_port}/tone.wav','--format','mp3','--out',str(root/'output')],capture_output=True,text=True,env=env,timeout=30)
  assert result.returncode==0,(result.stdout,result.stderr)
  files=list((root/'output').glob('*.mp3'));assert len(files)==1 and files[0].stat().st_size>0
  decode=subprocess.run([str(a.converter),'-nostdin','-v','error','-i',str(files[0]),'-f','null','-'],capture_output=True,timeout=15);assert decode.returncode==0,decode.stderr
  assert (package/'bin/runtime/python/python312._pth').read_text().splitlines()==['python312.zip','.']
  ui=subprocess.run([sys.executable,str(Path(__file__).with_name('verify_provider_ui.py')),'--exe',str(package/'bin/amp-downloader.exe'),'--without-runtime-override'],capture_output=True,text=True,encoding='utf-8',env=env,timeout=60)
  assert ui.returncode==0,(ui.stdout,ui.stderr)
  print(json.dumps({'passed':5,'checks':['packaged provider inspects metadata without fetching an audio output','packaged direct provider and embedded runtime fetch loopback audio without ambient Python','packaged executable produces decodable MP3','runtime search path contains no developer locations','packaged ZIP import, update, runtime rebinding and Markdown export work without ambient Python'],'provider_ui':json.loads(ui.stdout)}))
 finally:server.shutdown();server.server_close()
