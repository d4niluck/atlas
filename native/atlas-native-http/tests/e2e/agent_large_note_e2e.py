"""CLI create/read against an isolated Atlas; pass backend and CLI binaries.

Set ATLAS_LARGE_TEST=1 to additionally verify the 100 MiB boundary on local storage.
No user workspace or credentials are used.
"""
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request

urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
backend, cli = map(lambda p: str(pathlib.Path(p).resolve()), sys.argv[1:3])
with tempfile.TemporaryDirectory(prefix='atlas-note-', dir='/tmp') as tmp:
    root = pathlib.Path(tmp)
    socket_dir = root / 'socket'
    socket_dir.mkdir(mode=0o700)
    env = dict(os.environ, ATLAS_TEST_AGENT_SOCKET_DIR=str(socket_dir), ATLAS_TEST_AGENT_UPLOAD='1')
    proc = subprocess.Popen([backend, '--root', str(root / 'data'), '--port', '0', '--enable-agent-socket'],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
    try:
        proc.stdin.write('test-owner\n')
        proc.stdin.flush()
        port = proc.stdout.readline().strip()
        assert port.isdigit(), proc.stderr.read()

        def owner(path, value=None, method=None):
            data = None if value is None else json.dumps(value).encode()
            request = urllib.request.Request(f'http://127.0.0.1:{port}{path}', data=data, method=method,
                                             headers={'X-Atlas-Token': 'test-owner', 'Content-Type': 'application/json'})
            try:
                with urllib.request.urlopen(request, timeout=30) as response:
                    return response.status, json.load(response)
            except urllib.error.HTTPError as error:
                return error.code, json.load(error)

        def require(response, code=200):
            status, value = response
            assert status == code, (status, value)
            return value

        for _ in range(200):
            if (socket_dir / 'agent.sock').exists():
                break
            time.sleep(.05)
        else:
            raise AssertionError('agent socket did not start')
        profile = require(owner('/api/agents', {'name': 'test-agent'}), 201)
        key = root / 'key'
        key.write_text(profile['token'])
        key.chmod(0o600)
        spaces = [('local', 'default')]
        protected = require(owner('/api/workspaces', {'name': 'protected', 'protected': True, 'password': 'test-password'}), 201)
        spaces.append(('protected', protected['id']))
        for encrypted in (False, True):
            path = root / ('external-protected' if encrypted else 'external')
            path.mkdir()
            cap = require(owner('/api/workspaces/authorize', {'operation': 'export', 'path': str(path)}))['capability']
            payload = {'capability': cap, 'name': path.name, 'protected': encrypted}
            if encrypted:
                payload['password'] = 'test-password'
            made = require(owner('/api/workspaces/create-external', payload), 201)
            attach = {'capability': made['capability']}
            if encrypted:
                attach.update(password='test-password', test_protected=True)
            spaces.append((path.name, require(owner('/api/workspaces/attach', attach))['id']))
        permissions = {wid: {'read': True, 'add': True, 'edit': True} for _, wid in spaces}
        require(owner('/api/agents/' + profile['id'], {'name': 'test-agent', 'permissions': permissions}, 'PUT'))

        def invoke(*args, timeout=60):
            return subprocess.run([cli, '--key-file', str(key), '--json', *args], env=env,
                                  capture_output=True, text=True, timeout=timeout)

        text = ('Русский текст 😀\n' * 8000) + '\nКонец заметки ✓'
        assert 200_000 < len(text.encode()) < 400_000
        source = root / 'large-note.md'
        source.write_text(text, encoding='utf-8')
        for label, wid in spaces:
            result = invoke('create', wid, 'Большая заметка', str(source), 'large-note-' + label)
            assert result.returncode == 0, (label, result.stderr)
            note_id = json.loads(result.stdout)['id']
            replay = invoke('create', wid, 'Большая заметка', str(source), 'large-note-' + label)
            assert replay.returncode == 0 and json.loads(replay.stdout)['id'] == note_id, (label, replay.stderr, replay.stdout)
            board = require(owner('/api/w/' + wid + '/board'))
            cards = [item for item in board['objects'] if item['id'] == note_id]
            assert len(cards) == 1 and cards[0]['kind'] == 'note' and cards[0]['title'] == 'Большая заметка', (label, cards)
            collected = []
            offset = 0
            while True:
                result = invoke('--offset', str(offset), '--limit', '10000', 'read', wid, note_id)
                assert result.returncode == 0, (label, offset, result.stderr)
                page = json.loads(result.stdout)
                collected.append(page['text'])
                next_offset = page.get('next_offset')
                if next_offset is None:
                    break
                assert next_offset > offset, (label, offset, next_offset)
                offset = next_offset
            assert ''.join(collected) == text, (label, len(''.join(collected)), len(text))
            print('PASS UTF-8 create/read', label, flush=True)

        if os.getenv('ATLAS_LARGE_TEST') == '1':
            limit = 100 * 1024 * 1024
            exact = root / '100m.md'
            with exact.open('wb') as f:
                block = b'x' * (1024 * 1024)
                for _ in range(100):
                    f.write(block)
            result = invoke('create', 'default', '100 MiB', str(exact), 'exact-limit', timeout=600)
            assert result.returncode == 0, ('exact limit', result.stderr)
            note_id = json.loads(result.stdout)['id']
            for offset in (0, limit // 2, limit - 100):
                page = invoke('--offset', str(offset), '--limit', '100', 'read', 'default', note_id, timeout=120)
                assert page.returncode == 0 and json.loads(page.stdout)['text'] == 'x' * 100, (offset, page.stderr)
            with exact.open('ab') as f:
                f.write(b'x')
            result = invoke('create', 'default', 'Over limit', str(exact), 'over-limit', timeout=120)
            assert result.returncode != 0 and ('100' in result.stderr or 'больш' in result.stderr.lower()), result.stderr
            print('PASS exact 100 MiB and over limit', flush=True)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
