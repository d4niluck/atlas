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
    barrier = root / 'finish-reply-barrier'
    barrier.mkdir()
    env = dict(os.environ, ATLAS_TEST_AGENT_SOCKET_DIR=str(socket_dir), ATLAS_TEST_AGENT_UPLOAD='1', ATLAS_TEST_REQUIRE_NOTE_LEASE='1', ATLAS_TEST_AGENT_FINISH_REPLY_BARRIER=str(barrier))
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
        code, migration = owner('/api/w/' + protected['id'] + '/search-migration/start', {'password': 'test-password'})
        assert code in (200, 202, 409), (code, migration)
        for _ in range(1200):
            state = require(owner('/api/w/' + protected['id'] + '/search-migration/status'))
            if state['status'] == 'completed': break
            assert state['status'] != 'failed', state
            time.sleep(.05)
        else: raise AssertionError('protected search migration timed out')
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

        source = root / 'edit-note.md'
        source.write_text('initial\n' * 10000, encoding='utf-8')
        text = 'Большой редактируемый текст.\n' * 6000
        assert len(text.encode()) > 80000
        for label, wid in spaces:
            created = invoke('create', wid, 'Initial', str(source), 'edit-create-' + label)
            assert created.returncode == 0, (label, created.stderr)
            note_id = json.loads(created.stdout)['id']
            permissions[wid]['add'] = False
            require(owner('/api/agents/' + profile['id'], {'name': 'test-agent', 'permissions': permissions}, 'PUT'))
            lease = invoke('edit', wid, note_id, 'acquire')
            assert lease.returncode == 0, (label, lease.stderr)
            lease_id = json.loads(lease.stdout)['lease']
            source.write_text(text, encoding='utf-8')
            request_id = 'edit-replay-' + label
            changed = invoke('--request-id', request_id, 'edit', wid, note_id, 'commit', lease_id, 'Edited', str(source), timeout=600)
            assert changed.returncode == 0, (label, changed.stderr)
            repeated = invoke('--request-id', request_id, 'edit', wid, note_id, 'commit', lease_id, 'Edited', str(source), timeout=600)
            assert repeated.returncode == 0 and json.loads(repeated.stdout).get('replayed') is True, (label, repeated.stderr)
            text_b = 'Другой текст.\n' * 10000
            source.write_text(text_b, encoding='utf-8')
            changed_b = invoke('edit', wid, note_id, 'commit', lease_id, 'Edited', str(source), timeout=600)
            assert changed_b.returncode == 0, (label, changed_b.stderr)
            source.write_text(text, encoding='utf-8')
            changed_a = invoke('edit', wid, note_id, 'commit', lease_id, 'Edited', str(source), timeout=600)
            assert changed_a.returncode == 0, (label, changed_a.stderr)
            after_a = invoke('--offset', '0', '--limit', '100', 'read', wid, note_id)
            assert after_a.returncode == 0 and json.loads(after_a.stdout)['text'] == text[:100], (label, after_a.stderr, after_a.stdout)
            board = require(owner('/api/w/' + wid + '/board'))
            cards = [item for item in board['objects'] if item['id'] == note_id]
            assert len(cards) == 1 and cards[0]['title'] == 'Edited', (label, cards)
            # Drop the response after commit, recover the generated ID, and replay it.
            (barrier / 'enabled').touch()
            pending = subprocess.Popen([cli, '--key-file', str(key), '--json', 'edit', wid, note_id, 'commit', lease_id, 'Edited', str(source)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            id_line = pending.stderr.readline().strip()
            import re
            match = re.search(r'ID операции: ([0-9a-f]{32})', id_line)
            assert match, (label, id_line)
            for _ in range(1200):
                if (barrier / 'ready').exists(): break
                if pending.poll() is not None: raise AssertionError((label, pending.stderr.read()))
                time.sleep(.05)
            else: raise AssertionError((label, 'commit barrier timed out'))
            pending.kill()
            pending.wait(timeout=10)
            (barrier / 'resume').touch()
            (barrier / 'enabled').unlink()
            time.sleep(.2)
            resumed = invoke('--request-id', match.group(1), 'edit', wid, note_id, 'commit', lease_id, 'Edited', str(source), timeout=600)
            assert resumed.returncode == 0 and json.loads(resumed.stdout).get('replayed') is True, (label, resumed.stderr, resumed.stdout)
            (barrier / 'ready').unlink(missing_ok=True)
            (barrier / 'resume').unlink(missing_ok=True)
            result = invoke('--offset', '0', '--limit', '100', 'read', wid, note_id)
            assert result.returncode == 0, (label, result.stderr)
            assert json.loads(result.stdout)['text'] == text[:100]
            release = invoke('edit', wid, note_id, 'release', lease_id)
            assert release.returncode == 0, (label, release.stderr)
            permissions[wid]['add'] = True
            require(owner('/api/agents/' + profile['id'], {'name': 'test-agent', 'permissions': permissions}, 'PUT'))
            source.write_text('initial\n' * 10000, encoding='utf-8')
            print('PASS edit', label, flush=True)

        if os.getenv('ATLAS_LARGE_TEST') == '1':
            huge = root / 'edit-100m.md'
            with huge.open('wb') as f:
                for _ in range(100): f.write(b'x' * (1024*1024))
            for label, wid in spaces:
                if 'protected' in label:
                    for _ in range(2400):
                        code, state = owner('/api/w/' + wid + '/search-migration/status')
                        if code == 200 and state.get('status') == 'completed': break
                        assert state.get('status') != 'failed', (label, state)
                        time.sleep(.05)
                    else: raise AssertionError((label, 'migration timed out'))
                source.write_text('initial\n' * 10000, encoding='utf-8')
                made = invoke('create', wid, 'Initial 100 MiB', str(source), 'edit-boundary-' + label, timeout=300)
                assert made.returncode == 0, (label, made.stderr)
                note_id = json.loads(made.stdout)['id']
                lease = invoke('edit', wid, note_id, 'acquire', timeout=120)
                assert lease.returncode == 0, (label, lease.stderr)
                lease_id = json.loads(lease.stdout)['lease']
                started = time.monotonic()
                result = invoke('--request-id', 'full-100m-' + label, 'edit', wid, note_id, 'commit', lease_id, 'Full', str(huge), timeout=900)
                assert result.returncode == 0, (label, result.stderr)
                print('PASS 100 MiB commit',label,'seconds',round(time.monotonic()-started,1),flush=True)
                for offset in (0, 100*1024*1024-100):
                    page = invoke('--offset',str(offset),'--limit','100','read',wid,note_id,timeout=300)
                    assert page.returncode == 0 and json.loads(page.stdout)['text'] == 'x'*100, (label,offset,page.stderr)
                print('PASS 100 MiB read',label,flush=True)
                released = invoke('edit', wid, note_id, 'release', lease_id, timeout=120)
                assert released.returncode == 0, (label, released.stderr)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
