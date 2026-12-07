"""Local provider ZIP inspection/installation. Standard library only; no provider execution."""
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import struct
import sys
import tempfile
import time
import unicodedata
import uuid
import zipfile

MAX_ARCHIVE = 128 * 1024 * 1024
MAX_EXPANDED = 512 * 1024 * 1024
MAX_FILE = 256 * 1024 * 1024
MAX_ENTRIES = 8192
MAX_PROVIDERS = 32


def safe_parts(name):
    if len(name) > 512 or '\\' in name or ':' in name or name.startswith('/'):
        raise ValueError('ZIP contains an invalid path')
    parts = name.rstrip('/').split('/')
    for part in parts:
        stem = part.split('.')[0].upper()
        if (not part or part in ('.', '..') or part.endswith((' ', '.'))
                or any(ord(c) < 32 or c in '<>"|?*' for c in part)
                or stem in {'CON', 'PRN', 'AUX', 'NUL'}
                or re.fullmatch(r'(COM|LPT)[1-9]', stem)):
            raise ValueError('ZIP contains an unsafe or nonportable path')
    return tuple(parts)


def preflight(file):
    size = file.stat().st_size
    if not file.is_file() or file.is_symlink() or size > MAX_ARCHIVE:
        raise ValueError('Choose a regular ZIP file no larger than 128 MB')
    with file.open('rb') as stream:
        stream.seek(max(0, size - 65557))
        tail = stream.read()
    at = tail.rfind(b'PK\x05\x06')
    if at < 0 or len(tail) - at < 22:
        raise ValueError('This file is not a supported ZIP archive')
    _, disk, directory_disk, disk_count, count, directory_size, offset, comment = struct.unpack('<4s4H2IH', tail[at:at + 22])
    if (disk or directory_disk or disk_count != count or count > MAX_ENTRIES
            or directory_size > 8 * 1024 * 1024 or offset + directory_size > size
            or at + 22 + comment != len(tail)):
        raise ValueError('ZIP has too many entries or an unsupported directory layout')


def manifest(raw):
    if len(raw) > 65536:
        raise ValueError('provider.json exceeds 64 KiB')
    data = json.loads(raw.decode('utf-8-sig'))
    if (not isinstance(data, dict) or not isinstance(data.get('name'), str)
            or not re.fullmatch(r'[A-Za-z0-9_-]{1,80}', data['name'])):
        raise ValueError('provider.json needs a name using letters, numbers, _ or -')
    hosts = data.get('hosts')
    run = data.get('run', ['./run'])
    timeout = data.get('timeout_secs', 180)
    if (not isinstance(hosts, list) or not 1 <= len(hosts) <= 64
            or not isinstance(data.get('description', ''), str)
            or any(not isinstance(h, str) or not h or len(h) > 253 for h in hosts)
            or not isinstance(run, list) or not 1 <= len(run) <= 64
            or any(not isinstance(a, str) or not a or len(a) > 8192 for a in run)
            or type(timeout) is not int or not 1 <= timeout <= 3600
            or data.get('amp_runtime') not in (None, 'python')
            or not isinstance(data.get('path_prefixes', []), list)
            or any(not isinstance(p, str) for p in data.get('path_prefixes', []))):
        raise ValueError('provider.json has invalid hosts, run arguments or timeout')
    data['run'] = run
    return data


def is_python(program):
    return program.replace('\\', '/').rsplit('/', 1)[-1].lower() in ('python', 'python.exe', 'python3', 'python3.exe')


def inspect_archive(file):
    file = Path(file)
    preflight(file)
    digest = hashlib.sha256()
    with file.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    with zipfile.ZipFile(file) as archive:
        infos = archive.infolist()
        if len(infos) > MAX_ENTRIES:
            raise ValueError('ZIP has too many entries')
        members, seen, expanded = [], set(), 0
        for info in infos:
            parts = safe_parts(info.orig_filename)
            key = unicodedata.normalize('NFC', '/'.join(parts)).casefold()
            if key in seen:
                raise ValueError('ZIP contains duplicate or case-conflicting paths')
            seen.add(key)
            mode = info.external_attr >> 16
            if (info.flag_bits & 1 or stat.S_ISLNK(mode)
                    or stat.S_IFMT(mode) not in (0, stat.S_IFREG, stat.S_IFDIR)
                    or info.compress_type not in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED)):
                raise ValueError('ZIP contains encrypted, linked or unsupported files')
            if info.is_dir():
                continue
            expanded += info.file_size
            if info.file_size > MAX_FILE or expanded > MAX_EXPANDED:
                raise ValueError('ZIP expands beyond the provider package limit')
            members.append((parts, info))
        # Accept a single wrapper folder, including the folder Windows adds when
        # the author compresses a provider directory rather than its contents.
        wrapper = len({parts[0] for parts, _ in members}) == 1 and all(len(parts) > 1 for parts, _ in members)
        entries = [(parts[1:] if wrapper else parts, info) for parts, info in members]
        roots = [parts[:-1] for parts, _ in entries if parts[-1] == 'provider.json' and len(parts) <= 2]
        if () in roots:
            roots = [()]
        if not roots or len(roots) > MAX_PROVIDERS:
            raise ValueError('ZIP must contain provider.json at its root or inside each provider folder')
        providers, names = [], set()
        for root in roots:
            files = [(parts[len(root):], info) for parts, info in entries if parts[:len(root)] == root]
            lookup = {parts: info for parts, info in files}
            info = lookup[('provider.json',)]
            if info.file_size > 65536:
                raise ValueError('provider.json exceeds 64 KiB')
            with archive.open(info) as source:
                raw = source.read(65537)
            data = manifest(raw)
            name = data['name']
            if name.casefold() in names:
                raise ValueError('ZIP contains more than one provider with the same name')
            names.add(name.casefold())
            run = data['run']
            if is_python(run[0]) or data.get('amp_runtime') == 'python':
                if len(run) < 2:
                    raise ValueError(f'{name}: Python provider needs a script or -c command')
                if run[1] != '-c' and safe_parts(run[1]) not in lookup:
                    raise ValueError(f'{name}: Python entry script is missing from ZIP')
                if run[1] == '-c' and len(run) < 3:
                    raise ValueError(f'{name}: Python -c command is missing')
                runtime = 'AMP bundled Python'
            else:
                entry = safe_parts(run[0].removeprefix('./'))
                if entry not in lookup:
                    raise ValueError(f'{name}: launch executable is missing from ZIP')
                runtime = 'Bundled executable'
            providers.append({'name': name, 'description': str(data.get('description', ''))[:512],
                              'hosts': data['hosts'], 'runtime': runtime, 'root': list(root),
                              'manifest': data, 'files': [(list(parts), item.filename) for parts, item in files],
                              'file_count': len(files)})
    return {'sha256': digest.hexdigest(), 'providers': providers, 'expanded_bytes': expanded}


def portable_run(data, python):
    run = data['run']
    if not is_python(run[0]) and data.get('amp_runtime') != 'python':
        return run
    paths = ['.', 'vendor'] if run[1] == '-c' else ['.', 'vendor', str(Path(run[1]).parent)]
    setup = 'import runpy,sys;sys.path[:0]=' + repr(paths) + ';'
    if run[1] == '-c':
        code = setup + 'sys.argv=' + repr(['-c', *run[3:]]) + ';exec(compile(' + repr(run[2]) + ",'<provider>','exec'),{'__name__':'__main__'})"
    else:
        code = setup + 'sys.argv=' + repr(run[1:]) + ';runpy.run_path(' + repr(run[1]) + ",run_name='__main__')"
    return [str(python), '-c', code]


def installed_targets(root, providers):
    known = {}
    if root.is_dir():
        for folder in root.iterdir():
            file = folder / 'provider.json'
            if not folder.is_dir() or folder.is_symlink() or not file.is_file() or file.is_symlink():
                continue
            try:
                with file.open('rb') as source:
                    data = manifest(source.read(65537))
                known.setdefault(data['name'].casefold(), []).append(folder)
            except (OSError, ValueError):
                continue
    targets = []
    for provider in providers:
        name = provider['name']
        matches = known.get(name.casefold(), [])
        if len(matches) > 1:
            raise ValueError(f'{name}: more than one installed folder has this provider name; review the duplicates first')
        target = matches[0] if matches else root / name
        if not matches and (target.exists() or target.is_symlink()):
            raise ValueError('Destination folder is not this installed provider. Choose a different Provider folder')
        for existing_name, folders in known.items():
            if existing_name != name.casefold() and target in folders:
                raise ValueError('Provider folder is occupied by a different provider')
        targets.append(target)
    if len({str(target).casefold() for target in targets}) != len(targets):
        raise ValueError('Provider destinations conflict')
    return targets


def install_archive(file, root, python, expected_digest, replace=False):
    if not str(root).strip() or not Path(root).is_absolute():
        raise ValueError('Choose an absolute Provider folder before installing')
    report = inspect_archive(file)
    if report['sha256'] != expected_digest:
        raise ValueError('ZIP changed after review. Review it again before installing')
    root = Path(root)
    if root.is_symlink() or (root.exists() and not root.is_dir()):
        raise ValueError('Provider folder must be a real directory')
    root.mkdir(parents=True, exist_ok=True)
    root = root.resolve()
    targets = installed_targets(root, report['providers'])
    previous = {target: target.stat() if target.exists() else None for target in targets}
    for target in targets:
        if target.is_symlink() or (target.exists() and not target.is_dir()):
            raise ValueError('Existing provider is not a regular directory')
        if target.exists() and not replace:
            raise ValueError('Provider already installed. Choose Replace to retain a backup and update it')
    work = Path(tempfile.mkdtemp(prefix='.amp-provider-import-', dir=root.parent))
    backup = root.parent / ('.amp-provider-backup-' + uuid.uuid4().hex)
    moved, originals = [], []
    snapshot = work / 'package.zip'
    try:
        digest, copied = hashlib.sha256(), 0
        with Path(file).open('rb') as source, snapshot.open('xb') as output:
            for block in iter(lambda: source.read(1024 * 1024), b''):
                copied += len(block)
                if copied > MAX_ARCHIVE:
                    raise ValueError('ZIP grew beyond the package limit')
                digest.update(block)
                output.write(block)
        if digest.hexdigest() != expected_digest:
            raise ValueError('ZIP changed after review. Review it again before installing')
        with zipfile.ZipFile(snapshot) as archive:
            expanded = 0
            for provider in report['providers']:
                destination = work / provider['name']
                destination.mkdir()
                for parts, member in provider['files']:
                    target = destination.joinpath(*parts)
                    target.parent.mkdir(parents=True, exist_ok=True)
                    count = 0
                    with archive.open(member) as source, target.open('xb') as output:
                        for block in iter(lambda: source.read(1024 * 1024), b''):
                            count += len(block)
                            expanded += len(block)
                            if count > MAX_FILE or expanded > MAX_EXPANDED:
                                raise ValueError('ZIP expanded beyond its validated limits')
                            output.write(block)
                data = provider['manifest']
                python_provider = is_python(data['run'][0]) or data.get('amp_runtime') == 'python'
                data['run'] = portable_run(data, python)
                if python_provider:
                    data['amp_runtime'] = 'python'
                encoded = (json.dumps(data, indent=2) + '\n').encode('utf-8')
                if len(encoded) > 65536:
                    raise ValueError('Portable provider launch exceeds the manifest size limit')
                (destination / 'provider.json').write_bytes(encoded)
                if not python_provider and os.name != 'nt':
                    entry = destination.joinpath(*safe_parts(data['run'][0].removeprefix('./')))
                    entry.chmod(entry.stat().st_mode | stat.S_IXUSR)
                (destination / 'AMP-IMPORT.json').write_text(json.dumps({'zip_sha256': expected_digest,
                    'installed_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())}) + '\n', encoding='utf-8')
        for provider, target in zip(report['providers'], targets):
            expected = previous[target]
            if target.is_symlink() or target.exists() != (expected is not None):
                raise ValueError('Provider folder changed while installation was prepared')
            if expected is not None:
                current = target.stat()
                if (current.st_dev, current.st_ino) != (expected.st_dev, expected.st_ino):
                    raise ValueError('Provider folder changed while installation was prepared')
            if target.exists():
                backup.mkdir(exist_ok=True)
                old = backup / provider['name']
                os.rename(target, old)
                originals.append((old, target))
            os.rename(work / provider['name'], target)
            moved.append((target, work / provider['name']))
        return {'installed': [p['name'] for p in report['providers']],
                'backup': str(backup) if originals else None, 'folder': str(root)}
    except BaseException:
        # Preserve both package and old installation. No recursive deletion of
        # caller-selected paths, including during rollback.
        for target, previous_stage in reversed(moved):
            if target.exists():
                os.rename(target, previous_stage)
        for old, target in reversed(originals):
            if old.exists():
                os.rename(old, target)
        raise
    finally:
        snapshot.unlink(missing_ok=True)
        # Successful work directories are empty; failed staging is kept for diagnosis.
        try:
            work.rmdir()
        except OSError:
            pass


def public_report(report, root):
    if not str(root).strip() or not Path(root).is_absolute():
        raise ValueError('Choose an absolute Provider folder before reviewing a package')
    targets = installed_targets(Path(root), report['providers'])
    return {'sha256': report['sha256'], 'expanded_bytes': report['expanded_bytes'], 'providers': [
        {k: p[k] for k in ('name', 'description', 'hosts', 'runtime', 'file_count')}
        | {'installed': target.exists()} for p, target in zip(report['providers'], targets)]}


if __name__ == '__main__':
    try:
        request = json.loads(sys.stdin.readline(65537))
        if request['action'] == 'inspect':
            result = public_report(inspect_archive(request['archive']), request['root'])
        elif request['action'] == 'install':
            result = install_archive(request['archive'], request['root'], request['python'],
                                     request['sha256'], request.get('replace') is True)
        else:
            raise ValueError('Unknown package action')
        print(json.dumps({'ok': True, 'result': result}))
    except Exception as error:
        print(json.dumps({'ok': False, 'error': str(error)[:2000]}))
        sys.exit(1)
