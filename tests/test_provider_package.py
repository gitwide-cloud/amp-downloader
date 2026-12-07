"""Provider ZIP fixtures; never contacts a source or modifies a household installation."""
import importlib.util
import json
import os
from pathlib import Path
import stat
import struct
import subprocess
import sys
import tempfile
import tracemalloc
import unittest
from unittest.mock import patch
import zipfile
import zlib

SPEC = importlib.util.spec_from_file_location('provider_package', Path(__file__).resolve().parents[1] / 'src/provider_package.py')
package = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(package)


def metadata(name='sample', run=None):
    return json.dumps({'name': name, 'hosts': ['audio.example.invalid'], 'run': run or ['python', 'main.py'], 'timeout_secs': 10})


class ProviderPackages(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.providers = self.root / 'providers'
        self.archive = self.root / 'package.zip'

    def zip(self, files):
        with zipfile.ZipFile(self.archive, 'w', zipfile.ZIP_DEFLATED) as archive:
            for name, data in files:
                archive.writestr(name, data)
        return package.inspect_archive(self.archive)

    def normal(self, prefix='', name='sample', program='print("unused")'):
        return self.zip([(prefix + 'provider.json', metadata(name)), (prefix + 'main.py', program)])

    def install(self, report, replace=False):
        return package.install_archive(self.archive, self.providers, sys.executable, report['sha256'], replace)

    def test_wrapped_provider_vendor_and_arguments_work_after_import(self):
        marker = self.root / 'executed.txt'
        program = f'import json,sys\nfrom extra import VALUE\nfrom pathlib import Path\nPath({str(marker)!r}).write_text("ran")\nrequest=json.loads(sys.stdin.readline())\nprint(json.dumps({{"ok":request["verb"]=="ping","value":VALUE,"args":sys.argv[1:]}}))'
        report = self.zip([
            ('my-provider/provider.json', metadata(run=['python', 'main.py', 'an argument with spaces'])),
            ('my-provider/main.py', program), ('my-provider/vendor/extra.py', 'VALUE=42'),
        ])
        self.assertFalse(marker.exists())
        result = self.install(report)
        self.assertEqual(result['installed'], ['sample'])
        self.assertFalse(marker.exists(), 'import must not execute provider code')
        installed = self.providers / 'sample'
        saved_manifest = json.loads((installed / 'provider.json').read_text())
        self.assertEqual(saved_manifest['amp_runtime'], 'python')
        command = saved_manifest['run']
        reply = subprocess.run(command, cwd=installed, input='{"verb":"ping"}\n', text=True, capture_output=True, timeout=10)
        self.assertEqual(reply.returncode, 0, reply.stderr)
        self.assertEqual(json.loads(reply.stdout), {'ok': True, 'value': 42, 'args': ['an argument with spaces']})
        self.assertTrue(marker.exists())

    def test_multiple_providers_inside_one_outer_folder(self):
        report = self.zip([(f'collection/{name}/{file}', data)
            for name in ['one', 'two'] for file, data in [('provider.json', metadata(name)), ('main.py', 'pass')]])
        self.assertEqual([p['name'] for p in report['providers']], ['one', 'two'])
        self.assertEqual(self.install(report)['installed'], ['one', 'two'])

    def test_existing_c_command_is_preserved_with_portable_python(self):
        program = 'import json;print(json.dumps({"ok":True,"message":"quotes and spaces"}))'
        report = self.zip([('provider.json', metadata(run=['C:/OtherUser/python.exe', '-c', program]))])
        self.install(report)
        folder = self.providers / 'sample'
        command = json.loads((folder / 'provider.json').read_text())['run']
        result = subprocess.run(command, cwd=folder, capture_output=True, text=True, timeout=10)
        self.assertEqual(json.loads(result.stdout)['message'], 'quotes and spaces')

    def test_replace_keeps_backup_and_requires_explicit_action(self):
        first = self.normal(program='old program')
        self.install(first)
        original = (self.providers / 'sample/main.py').read_bytes()
        second = self.normal(program='new program')
        with self.assertRaisesRegex(ValueError, 'already installed'):
            self.install(second)
        self.assertEqual((self.providers / 'sample/main.py').read_bytes(), original)
        result = self.install(second, True)
        self.assertEqual((Path(result['backup']) / 'sample/main.py').read_bytes(), original)
        self.assertEqual((self.providers / 'sample/main.py').read_text(), 'new program')
        self.assertNotEqual(Path(result['backup']).parent, self.providers)

    def test_updates_match_declared_identity_even_when_folder_name_differs(self):
        old = self.providers / 'old manually named folder'
        old.mkdir(parents=True)
        (old / 'provider.json').write_text(metadata())
        (old / 'main.py').write_text('old')
        report = self.normal(program='new')
        self.assertTrue(package.public_report(report, self.providers)['providers'][0]['installed'])
        result = self.install(report, True)
        self.assertEqual((old / 'main.py').read_text(), 'new')
        self.assertFalse((self.providers / 'sample').exists())
        self.assertEqual((Path(result['backup']) / 'sample/main.py').read_text(), 'old')

    def test_ambiguous_existing_identities_are_not_silently_overwritten(self):
        for name in ['old-a', 'old-b']:
            folder = self.providers / name
            folder.mkdir(parents=True)
            (folder / 'provider.json').write_text(metadata())
            (folder / 'main.py').write_text(name)
        report = self.normal()
        with self.assertRaisesRegex(ValueError, 'review the duplicates'):
            self.install(report, True)
        for name in ['old-a', 'old-b']:
            self.assertEqual((self.providers / name / 'main.py').read_text(), name)

    def test_changed_zip_is_rejected_before_installation(self):
        old = self.normal(program='old')
        self.normal(program='changed')
        with self.assertRaisesRegex(ValueError, 'changed after review'):
            self.install(old)
        self.assertFalse(self.providers.exists())

    def test_empty_or_relative_destination_is_not_interpreted_as_the_app_folder(self):
        report = self.normal()
        for root in ['', 'relative-provider-folder']:
            with self.assertRaisesRegex(ValueError, 'absolute Provider folder'):
                package.install_archive(self.archive, root, sys.executable, report['sha256'])
        self.assertFalse(self.providers.exists())

    def test_second_publish_failure_restores_both_original_providers(self):
        report = self.zip([(f'{name}/{file}', data) for name in ['one', 'two']
            for file, data in [('provider.json', metadata(name)), ('main.py', 'new')]])
        for name in ['one', 'two']:
            (self.providers / name).mkdir(parents=True)
            (self.providers / name / 'provider.json').write_text(metadata(name))
            (self.providers / name / 'main.py').write_text('old-' + name)
        rename = os.rename
        failures = []
        def fail_second(source, target):
            source, target = Path(source), Path(target)
            if source.name == 'two' and source.parent.name.startswith('.amp-provider-import-') and target.parent == self.providers:
                failures.append(target)
                raise OSError('fixture publication failure')
            return rename(source, target)
        with patch.object(package.os, 'rename', side_effect=fail_second):
            with self.assertRaisesRegex(OSError, 'publication failure'):
                self.install(report, True)
        self.assertEqual(failures, [self.providers / 'two'])
        for name in ['one', 'two']:
            self.assertEqual((self.providers / name / 'main.py').read_text(), 'old-' + name)

    def test_unrelated_existing_folder_is_never_treated_as_a_replaceable_provider(self):
        folder = self.providers / 'sample'
        folder.mkdir(parents=True)
        (folder / 'my-song.mp3').write_bytes(b'original music')
        report = self.normal()
        with self.assertRaisesRegex(ValueError, 'not this installed provider'):
            self.install(report, True)
        self.assertEqual((folder / 'my-song.mp3').read_bytes(), b'original music')
        self.assertFalse(list(self.root.glob('.amp-provider-backup-*')))

    def test_a_concurrently_created_folder_is_retained_without_replace_permission(self):
        report = self.normal()
        original = package.portable_run
        def create_concurrent_folder(data, runtime):
            folder = self.providers / 'sample'
            folder.mkdir()
            (folder / 'keep.txt').write_text('created concurrently')
            return original(data, runtime)
        with patch.object(package, 'portable_run', side_effect=create_concurrent_folder):
            with self.assertRaisesRegex(ValueError, 'changed while installation was prepared'):
                self.install(report)
        self.assertEqual((self.providers / 'sample/keep.txt').read_text(), 'created concurrently')
        self.assertFalse(list(self.root.glob('.amp-provider-backup-*')))

    def test_traversing_absolute_and_nonportable_names_are_rejected(self):
        for bad in ['../escape', '/absolute', 'C:/drive', 'CON.txt', 'trailing.', 'a//b']:
            with self.subTest(path=bad):
                with self.assertRaises(ValueError):
                    self.zip([('provider.json', metadata()), ('main.py', 'pass'), (bad, 'bad')])
                self.assertFalse((self.root.parent / 'escape').exists())

    def test_raw_backslash_paths_are_rejected_before_windows_normalizes_them(self):
        self.zip([('provider.json', metadata()), ('main.py', 'pass'), ('a/b', 'bad')])
        self.archive.write_bytes(self.archive.read_bytes().replace(b'a/b', b'a\\b'))
        with self.assertRaises(ValueError):
            package.inspect_archive(self.archive)

    def test_duplicate_case_and_duplicate_provider_names_are_rejected(self):
        with self.assertRaisesRegex(ValueError, 'case-conflicting'):
            self.zip([('provider.json', metadata()), ('main.py', 'a'), ('MAIN.py', 'b')])
        with self.assertRaisesRegex(ValueError, 'same name'):
            self.zip([(f'{folder}/{file}', data) for folder in ['a', 'b']
                for file, data in [('provider.json', metadata()), ('main.py', 'pass')]])

    def test_symlinks_are_rejected(self):
        info = zipfile.ZipInfo('linked')
        info.create_system = 3
        info.external_attr = (stat.S_IFLNK | 0o777) << 16
        with zipfile.ZipFile(self.archive, 'w') as archive:
            archive.writestr('provider.json', metadata())
            archive.writestr('main.py', 'pass')
            archive.writestr(info, '../outside')
        with self.assertRaisesRegex(ValueError, 'linked'):
            package.inspect_archive(self.archive)

    def test_limits_are_checked_before_extraction(self):
        self.normal()
        with patch.object(package, 'MAX_ARCHIVE', 4):
            with self.assertRaises(ValueError):
                package.inspect_archive(self.archive)
        with patch.object(package, 'MAX_ENTRIES', 1):
            with self.assertRaises(ValueError):
                package.inspect_archive(self.archive)
        with patch.object(package, 'MAX_EXPANDED', 2):
            with self.assertRaises(ValueError):
                package.inspect_archive(self.archive)
        self.assertFalse(self.providers.exists())

    def test_manifest_size_and_missing_entry_are_rejected(self):
        with self.assertRaisesRegex(ValueError, '64 KiB'):
            self.zip([('provider.json', b'x' * 65537)])
        with self.assertRaisesRegex(ValueError, 'entry script is missing'):
            self.zip([('provider.json', metadata())])

    def test_manifest_field_types_match_the_engine_contract(self):
        for field, value in [('name', 123), ('description', {'text': 'wrong type'}), ('run', 'main.py'), ('timeout_secs', True)]:
            with self.subTest(field=field):
                data = json.loads(metadata())
                data[field] = value
                with self.assertRaises(ValueError):
                    self.zip([('provider.json', json.dumps(data)), ('main.py', 'pass')])

    def test_forged_manifest_size_does_not_force_unbounded_decompression(self):
        payload = metadata().encode()
        payload += b' ' * (16 * 1024 * 1024 - len(payload))
        with zipfile.ZipFile(self.archive, 'w', zipfile.ZIP_DEFLATED) as archive:
            archive.writestr('provider.json', payload)
            archive.writestr('main.py', 'pass')
            offset = archive.getinfo('provider.json').header_offset
            directory = archive.start_dir
        blob = bytearray(self.archive.read_bytes())
        crc = zlib.crc32(payload[:65536])
        for at in [offset + 14, directory + 16]:
            struct.pack_into('<I', blob, at, crc)
        for at in [offset + 22, directory + 24]:
            struct.pack_into('<I', blob, at, 65536)
        self.archive.write_bytes(blob)
        tracemalloc.start()
        try:
            report = package.inspect_archive(self.archive)
            _, peak = tracemalloc.get_traced_memory()
        finally:
            tracemalloc.stop()
        self.assertEqual(report['providers'][0]['name'], 'sample')
        self.assertLess(peak, 4 * 1024 * 1024, f'manifest expanded in memory: {peak} bytes')

    def test_crc_failure_preserves_existing_installation(self):
        self.install(self.normal(program='old'))
        with zipfile.ZipFile(self.archive, 'w', zipfile.ZIP_STORED) as archive:
            archive.writestr('provider.json', metadata())
            archive.writestr('main.py', 'new program')
            info = archive.getinfo('main.py')
        data = bytearray(self.archive.read_bytes())
        data[info.header_offset + 30 + len(info.filename.encode())] ^= 1
        self.archive.write_bytes(data)
        report = package.inspect_archive(self.archive)
        with self.assertRaises(zipfile.BadZipFile):
            self.install(report, True)
        self.assertEqual((self.providers / 'sample/main.py').read_text(), 'old')

    def test_native_program_stays_relative_and_is_never_executed_by_import(self):
        report = self.zip([('provider.json', metadata(run=['tools/program.exe', '--protocol'])), ('tools/program.exe', b'fixture, not executable')])
        self.install(report)
        self.assertEqual(json.loads((self.providers / 'sample/provider.json').read_text())['run'], ['tools/program.exe', '--protocol'])

    def test_guide_contains_plain_steps_full_manifest_and_ai_prompt(self):
        guide = (Path(__file__).resolve().parents[1] / 'docs/PROVIDER_ZIP_GUIDE.md').read_text(encoding='utf-8')
        for text in ['The simple version', 'Technical contract', 'Prompt to give another AI', 'vendor/', '"verb":"fetch"', 'Import provider ZIP']:
            self.assertIn(text, guide)


if __name__ == '__main__':
    unittest.main()
