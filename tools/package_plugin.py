"""Build an API-2 .ampplugin from already verified local binaries. No downloads."""
import argparse,json,zipfile
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--exe',type=Path,required=True);p.add_argument('--python-runtime',type=Path,required=True);p.add_argument('--licenses',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
root=Path(__file__).resolve().parents[1];items={}
items['plugin.json']=(root/'plugin/plugin.json').read_bytes()
items['bin/amp-downloader.exe']=a.exe.read_bytes()
for file in a.python_runtime.iterdir():
 if file.is_file() and file.suffix.lower() in ('.exe','.dll','.pyd','.zip','.txt'):
  items['bin/runtime/python/'+file.name]=file.read_bytes()
items['bin/runtime/python/python312._pth']=b'python312.zip\n.\n'
manifest=json.loads((root/'provider-examples/direct-audio/provider.json').read_text());manifest['run'][0]='../../runtime/python/python.exe'
manifest['amp_runtime']='python'
items['bin/providers/direct-audio/provider.json']=(json.dumps(manifest,indent=2)+'\n').encode()
items['bin/providers/direct-audio/main.py']=(root/'provider-examples/direct-audio/main.py').read_bytes()
for name in ('README.md','LICENSE','THIRD_PARTY_NOTICES.md'):items[name]=(root/name).read_bytes()
notices=[]
for path in sorted(a.licenses.rglob('*')):
 if path.is_file():notices.extend([str(path.relative_to(a.licenses)).encode(),path.read_bytes()])
items['licenses/RUST-NOTICES.txt']=b'\n\n'.join(notices)
assert len(items)<=128 and sum(map(len,items.values()))<=64*1024*1024
assert b'--amp-plugin' in items['plugin.json']
a.output.parent.mkdir(exist_ok=True,parents=True)
with zipfile.ZipFile(a.output,'w',zipfile.ZIP_DEFLATED) as z:
 for name,data in items.items():z.writestr(name,data)
assert a.output.stat().st_size<=64*1024*1024
print(json.dumps({'artifact':str(a.output),'files':len(items),'expanded_bytes':sum(map(len,items.values())),'compressed_bytes':a.output.stat().st_size}))
