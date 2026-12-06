"""External direct-file adapter. Networking stays outside the engine."""
import json,sys,urllib.request,urllib.parse
from pathlib import Path

def response(url):
 if Path(urllib.parse.urlsplit(url).path).suffix.lower() not in ('.mp3','.m4a','.wav','.flac','.ogg','.opus','.aac','.webm','.aif','.aiff'):raise ValueError('not a direct audio URL - needs a provider for this site')
 if urllib.parse.urlsplit(url).scheme not in ('http','https'):raise ValueError('Expected an HTTP audio file URL')
 return urllib.request.urlopen(urllib.request.Request(url,headers={'User-Agent':'AMP-Direct-Audio/1.0'}),timeout=30)

def audio_type(reply):
 mime=reply.headers.get_content_type()
 types={'audio/mpeg':'mp3','audio/mp3':'mp3','audio/wav':'wav','audio/x-wav':'wav','audio/flac':'flac','audio/x-flac':'flac','audio/ogg':'ogg','application/ogg':'ogg','audio/mp4':'m4a','audio/aac':'aac','audio/webm':'webm','audio/opus':'opus','audio/aiff':'aiff','audio/x-aiff':'aiff'}
 if mime not in types:raise ValueError('The URL did not return a supported audio file; install a matching page provider')
 return types[mime]

def main():
 req=json.loads(sys.stdin.readline());verb=req.get('verb')
 if verb=='ping':return {'ok':True}
 if verb=='inspect':
  with response(req['url']) as reply:container=audio_type(reply)
  title=Path(urllib.parse.unquote(urllib.parse.urlsplit(req['url']).path)).stem or 'Audio'
  return {'ok':True,'kind':'song','title':title,'quality':container.upper()+' source; bitrate not provided'}
 if verb=='resolve':
  with response(req['url']) as reply:
   container=audio_type(reply)
  # Identity is stable for the requested URL, without embedding it into a filename.
  import hashlib
  title=Path(urllib.parse.unquote(urllib.parse.urlsplit(req['url']).path)).stem or 'Audio'
  return {'ok':True,'id':hashlib.sha256(req['url'].encode()).hexdigest(),'title':title,'container':container}
 if verb=='fetch':
  with response(req['url']) as reply:
   audio_type(reply)
   with Path(req['out']).open('xb') as output:
    while True:
     block=reply.read(65536)
     if not block:break
     output.write(block)
  return {'ok':True}
 raise ValueError('Unknown provider verb')

if __name__=='__main__':
 try: print(json.dumps(main()))
 except Exception as error:print(json.dumps({'ok':False,'error':str(error)}))
