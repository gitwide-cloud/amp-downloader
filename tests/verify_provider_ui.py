"""Exercise ZIP review/install and guide export through the executable add-on protocol."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import queue
import socket
import subprocess
import sys
import tempfile
import threading
import time
import wave
import zipfile

parser = argparse.ArgumentParser()
parser.add_argument('--exe', type=Path, required=True)
parser.add_argument('--work', type=Path)
parser.add_argument('--without-runtime-override', action='store_true')
args = parser.parse_args()


def nodes(tree):
    yield tree
    for child in tree.get('children', []):
        yield from nodes(child)


class Client:
    def __init__(self):
        self.state, self.number, self.reply = {}, 0, None
        self.events, self.replies = queue.Queue(), queue.Queue()
        environment = dict(os.environ)
        if args.without_runtime_override:
            environment.pop('AMPD_PYTHON', None)
        else:
            environment['AMPD_PYTHON'] = sys.executable
        self.process = subprocess.Popen([str(args.exe), '--amp-plugin'], stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, encoding='utf-8',
            env=environment)
        def read():
            for line in self.process.stdout:
                value = json.loads(line)
                (self.events if value == {'event': 'invalidate'} else self.replies).put(value)
        threading.Thread(target=read, daemon=True).start()

    def request(self, name=None, value=None, **fields):
        self.number += 1
        if value is not None:
            fields['value'] = value
        request = {'request_id': self.number, 'host_api': 2, 'deadline_ms': 5000,
            'type': 'action' if name else 'render', 'state': self.state, 'context': {},
            'grants': [], 'viewport': {'w': 1100, 'h': 800}}
        if name:
            request['action'] = {'name': name, 'args': fields}
        started = time.monotonic()
        self.process.stdin.write(json.dumps(request) + '\n')
        self.process.stdin.flush()
        self.reply = self.replies.get(timeout=5)
        assert self.reply['request_id'] == self.number
        self.state = self.reply['state']
        identifiers = [n['id'] for n in nodes(self.reply['tree'])]
        assert len(identifiers) == len(set(identifiers)), 'duplicate UI IDs'
        return time.monotonic() - started

    def wait(self, predicate, seconds=20):
        end = time.monotonic() + seconds
        while True:
            self.request()
            if predicate():
                return
            # The app pushes invalidation on completion; no timed status polling.
            self.events.get(timeout=max(.01, end - time.monotonic()))

    def status(self):
        return self.state.get('provider_package', {}).get('status', '')

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=5)
        assert self.process.returncode == 0


with tempfile.TemporaryDirectory(dir=args.work) as directory:
    root = Path(directory)
    providers, archive, marker = root / 'provider folders', root / 'provider.zip', root / 'ran.txt'
    audio = root / 'sample.wav'
    with wave.open(str(audio), 'wb') as output:
        output.setparams((1, 2, 8000, 0, 'NONE', 'none'))
        output.writeframes(b'\0\0' * 8000)
    listener = socket.socket()
    listener.bind(('127.0.0.1', 0))
    listener.listen(1)
    listener.settimeout(15)
    accepted, release = threading.Event(), threading.Event()
    def hold_fetch():
        connection, _ = listener.accept()
        accepted.set()
        release.wait(15)
        connection.sendall(b'x')
        connection.close()
    program = f'''import json,socket,shutil,sys
from pathlib import Path
Path({str(marker)!r}).write_text("executed")
r=json.loads(sys.stdin.readline());v=r['verb']
if v=='ping': out={{'ok':True}}
elif v in ('inspect','list'): out={{'ok':True,'kind':'song','title':'Fixture','items':[{{'title':'Fixture','url':'https://ui.invalid/song','available':True}}]}}
elif v=='resolve': out={{'ok':True,'id':'fixture','title':'Fixture','container':'wav'}}
elif v=='fetch':
 with socket.create_connection(('127.0.0.1',{listener.getsockname()[1]}),timeout=10) as s: s.recv(1)
 shutil.copyfile({str(audio)!r},r['out']);out={{'ok':True}}
else: out={{'ok':False,'error':'unsupported'}}
print(json.dumps(out))
'''
    manifest = {'name': 'fixture', 'hosts': ['ui.invalid'], 'run': ['python', 'main.py'], 'timeout_secs': 15}
    def make_zip(code):
        with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as package:
            package.writestr('author folder/provider.json', json.dumps(manifest))
            package.writestr('author folder/main.py', code)
    make_zip(program)
    client = Client()
    try:
        client.request('view_settings')
        controls = {n['id']: n for n in nodes(client.reply['tree'])}
        assert controls['provider-package-import']['text'] == 'Import provider ZIP…'
        assert controls['provider-package-guide']['text'] == 'Save provider guide (.md)'

        guide = root / 'provider guide.md'
        assert client.request('provider_package_guide', path=str(guide)) < 2
        client.wait(lambda: client.status().startswith('Guide saved:'))
        expected = (Path(__file__).resolve().parents[1] / 'docs/PROVIDER_ZIP_GUIDE.md').read_text(encoding='utf-8')
        assert guide.read_text(encoding='utf-8') == expected
        original = guide.read_bytes()
        client.request('provider_package_guide', path=str(guide))
        client.wait(lambda: 'already exists' in client.status())
        assert guide.read_bytes() == original

        client.request('set_providers', str(providers))
        client.request('provider_package_set_archive', str(archive))
        assert client.request('provider_package_review') < 2
        client.wait(lambda: bool(client.state.get('provider_package', {}).get('preview')))
        assert not marker.exists() and not providers.exists()
        assert client.state['provider_package']['preview']['providers'][0]['name'] == 'fixture'
        bad_archive = root / 'bad.zip'
        bad_archive.write_bytes(b'not a ZIP')
        client.request('provider_package_browse', path=str(bad_archive))
        client.wait(lambda: 'ZIP' in client.status() and not client.state['provider_package'].get('busy'))
        assert client.state['provider_zip'] == str(bad_archive)
        assert not client.state['provider_package'].get('preview')
        assert not any(n['id'] == 'provider-package-install' for n in nodes(client.reply['tree']))
        client.request('provider_package_set_archive', str(archive))
        client.request('provider_package_review')
        client.wait(lambda: bool(client.state['provider_package'].get('preview')))
        assert client.request('provider_package_install') < 2
        # A delayed/stale host state must not hide a real installation outcome.
        client.state['provider_zip'] = str(root / 'changed-while-installing.zip')
        client.wait(lambda: client.status().startswith('Installed 1 provider'))
        assert client.state['provider_package']['last_install']['installed'] == ['fixture']
        assert client.state['provider_package']['last_install']['folder'] == str(providers.resolve())
        assert not marker.exists(), 'import must not execute provider scripts'
        installed = providers / 'fixture/main.py'
        first = installed.read_bytes()

        client.request('provider_package_set_archive', str(archive))

        client.request('provider_package_review')
        client.wait(lambda: bool(client.state['provider_package']['preview']))
        controls = {n['id']: n for n in nodes(client.reply['tree'])}
        assert controls['provider-package-install']['text'] == 'Replace existing providers'
        client.request('provider_package_install')
        client.wait(lambda: 'already installed' in client.status())
        assert installed.read_bytes() == first
        make_zip(program + '\n# replacement\n')
        client.request('provider_package_replace')
        client.wait(lambda: 'changed after review' in client.status())
        assert installed.read_bytes() == first
        client.request('provider_package_review')
        client.wait(lambda: client.status().startswith('Review these providers'))
        client.request('provider_package_replace')
        client.wait(lambda: client.status().startswith('Installed 1 provider'))
        backups = list(root.glob('.amp-provider-backup-*/fixture/main.py'))
        assert len(backups) == 1 and backups[0].read_bytes() == first
        assert installed.read_bytes() != first and not marker.exists()

        # Simulate an add-on upgrade removing its old runtime folder. The explicit
        # runtime marker must rebind to this running downloader, not the stale path.
        manifest_path = providers / 'fixture/provider.json'
        portable_manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
        assert portable_manifest['amp_runtime'] == 'python'
        portable_manifest['run'][0] = 'C:/NoLongerInstalled/old-addon/python.exe'
        manifest_path.write_text(json.dumps(portable_manifest), encoding='utf-8')
        client.request('check_providers')
        client.wait(lambda: any('fixture: Ready' in n.get('text', '') for n in nodes(client.reply['tree'])))
        assert marker.exists()
        client.request('provider_package_review')
        client.wait(lambda: client.status().startswith('Review these providers'))
        client.request('set_format', 'Original')
        client.request('set_out', str(root / 'audio output'))
        client.request('set_urls', 'https://ui.invalid/song')
        client.request('inspect_source')
        client.wait(lambda: bool(client.state.get('playlist')))
        threading.Thread(target=hold_fetch, daemon=True).start()
        client.request('start_download')
        assert accepted.wait(10), 'fixture fetch did not start'
        current = hashlib.sha256(installed.read_bytes()).hexdigest()
        client.request('provider_package_replace')
        assert 'active downloads' in client.status()
        assert hashlib.sha256(installed.read_bytes()).hexdigest() == current
        release.set()
        client.wait(lambda: any(row['phase'] == 'Finished' for row in client.state.get('transfers', [])))

        other = root / 'different provider folder'
        client.request('set_providers', str(other))
        assert not any(n['id'] == 'provider-package-install' for n in nodes(client.reply['tree']))
        client.request('provider_package_install')
        assert 'Review this ZIP and destination' in client.status()
        assert not other.exists()
        print(json.dumps({'provider_zip_workflow': 'PASS', 'guide_export': 'PASS',
            'replacement_backup': 'PASS', 'changed_archive': 'PASS', 'active_download_guard': 'PASS',
            'stale_destination': 'PASS', 'provider_execution_during_import': False}))
    finally:
        release.set()
        listener.close()
        client.close()
