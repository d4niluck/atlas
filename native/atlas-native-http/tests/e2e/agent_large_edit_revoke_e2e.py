"""Verify revocation wins against a pending large-note publication.

Requires test-hook backend and CLI paths; all workspaces and credentials are ephemeral.
"""
import json, os, pathlib, subprocess, sys, tempfile, time, urllib.error, urllib.request

urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
backend, cli = (str(pathlib.Path(p).resolve()) for p in sys.argv[1:3])
with tempfile.TemporaryDirectory(prefix='atlas-revoke-', dir='/tmp') as temp:
    root = pathlib.Path(temp)
    sockdir = root / 'socket'
    sockdir.mkdir(mode=0o700)
    barrier = root / 'barrier'
    barrier.mkdir()
    env = dict(os.environ, ATLAS_TEST_AGENT_SOCKET_DIR=str(sockdir), ATLAS_TEST_AGENT_UPLOAD='1', ATLAS_TEST_REQUIRE_NOTE_LEASE='1',
               ATLAS_TEST_AGENT_NOTE_BEFORE_PUBLISH_BARRIER=str(barrier))
    proc = subprocess.Popen([backend, '--root', str(root / 'data'), '--port', '0', '--enable-agent-socket'],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
    try:
        proc.stdin.write('test-owner\n')
        proc.stdin.flush()
        port = proc.stdout.readline().strip()
        assert port.isdigit(), proc.stderr.read()
        def owner(path, value=None, method=None):
            data = None if value is None else json.dumps(value).encode()
            req = urllib.request.Request(f'http://127.0.0.1:{port}{path}', data=data, method=method,
                                         headers={'X-Atlas-Token': 'test-owner', 'Content-Type': 'application/json'})
            try:
                with urllib.request.urlopen(req, timeout=30) as response:
                    return response.status, json.load(response)
            except urllib.error.HTTPError as error:
                return error.code, json.load(error)
        def require(result, code=200):
            status, value = result
            assert status == code, (status, value)
            return value
        for _ in range(200):
            if (sockdir / 'agent.sock').exists(): break
            time.sleep(.05)
        else: raise AssertionError('agent socket did not start')
        spaces = [('local', 'default')]
        external_paths = {}
        p = require(owner('/api/workspaces', {'name': 'protected', 'protected': True, 'password': 'test-password'}), 201)
        spaces.append(('protected', p['id']))
        for encrypted in (False, True):
            path = root / ('external-protected' if encrypted else 'external')
            path.mkdir()
            cap = require(owner('/api/workspaces/authorize', {'operation': 'export', 'path': str(path)}))['capability']
            payload = {'capability': cap, 'name': path.name, 'protected': encrypted}
            if encrypted: payload['password'] = 'test-password'
            made = require(owner('/api/workspaces/create-external', payload), 201)
            attach = {'capability': made['capability']}
            if encrypted: attach.update(password='test-password', test_protected=True)
            wid = require(owner('/api/workspaces/attach', attach))['id']
            spaces.append((path.name, wid))
            external_paths[wid] = made['path']
        if '--local-only' in sys.argv[3:]:
            spaces = [item for item in spaces if item[0] in ('local', 'protected')]
        source = root / 'note.md'
        source.write_text('Текст 😀\n' * 5000, encoding='utf-8')
        assert source.stat().st_size > 64000
        for label, wid in spaces:
            for name in ('ready', 'resume', 'enabled'):
                (barrier / name).unlink(missing_ok=True)
            agent_name = 'agent-' + label
            agent = require(owner('/api/agents', {'name': agent_name}), 201)
            key = root / ('key-' + label)
            key.write_text(agent['token'])
            key.chmod(0o600)
            require(owner('/api/agents/' + agent['id'], {'name': agent_name, 'permissions': {wid: {'read': True, 'add': True, 'edit': True}}}, 'PUT'))
            if 'protected' in label:
                for _ in range(1200):
                    code, state = owner('/api/w/' + wid + '/search-migration/status')
                    if code == 200 and state.get('status') == 'completed': break
                    assert state.get('status') != 'failed', (label, state)
                    time.sleep(.05)
                else: raise AssertionError((label, 'migration timed out'))
            create = subprocess.run([cli, '--key-file', str(key), '--json', 'create', wid, 'Initial', str(source), 'create-'+label], env=env, capture_output=True, text=True, timeout=60)
            assert create.returncode == 0, (label, create.stderr)
            nid = json.loads(create.stdout)['id']
            acquire = subprocess.run([cli, '--key-file', str(key), '--json', 'edit', wid, nid, 'acquire'], env=env, capture_output=True, text=True, timeout=60)
            assert acquire.returncode == 0, (label, acquire.stderr)
            lease = json.loads(acquire.stdout)['lease']
            changed = root / ('changed-'+label+'.md')
            changed.write_text('Изменение 😀\n' * 8000, encoding='utf-8')
            (barrier / 'enabled').touch()
            child = subprocess.Popen([cli, '--key-file', str(key), '--json', 'edit', wid, nid, 'commit', lease,
                                      'REVOKED NOTE ' + label, str(changed)],
                                     env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            try:
                deadline = time.monotonic() + 30
                while not (barrier / 'ready').exists() and child.poll() is None and time.monotonic() < deadline:
                    time.sleep(.02)
                if not (barrier / 'ready').exists():
                    if child.poll() is not None:
                        out, err = child.communicate(timeout=1)
                        raise AssertionError((label, 'upload ended before publish barrier', child.returncode, out, err))
                    raise AssertionError((label, 'publish barrier timed out'))
                status, reply = owner('/api/agents/' + agent['id'], {'name': agent_name, 'permissions': {}}, 'PUT')
                assert status in (200, 202), (label, 'revoke', status, reply)
                state = require(owner('/api/agents'))
                current = next(a for a in state['agents'] if a['id'] == agent['id'])
                assert not current['permissions'].get(wid, {}).get('add', False), (label, 'rights not revoked')
                (barrier / 'resume').touch()
                out, err = child.communicate(timeout=60)
                assert child.returncode != 0, (label, 'upload succeeded after revoke', out, err)
                status, board = owner('/api/w/' + wid + '/board')
                if status != 200 and wid in external_paths:
                    owner('/api/workspaces/' + wid + '/close', {})
                    cap = require(owner('/api/workspaces/authorize', {'operation': 'attach', 'path': external_paths[wid]}))['capability']
                    attach = {'capability': cap, 'id': wid}
                    if label == 'external-protected': attach.update(password='test-password', test_protected=True)
                    require(owner('/api/workspaces/attach', attach))
                    status, board = owner('/api/w/' + wid + '/board')
                assert status == 200, (label, status, board)
                cards = [card for card in board['objects'] if card.get('id') == nid]
                assert len(cards) == 1 and cards[0].get('title') == 'Initial', (label, 'edit published', cards)
                result = require(owner('/api/w/' + wid + '/notes/' + nid))
                assert result['text'] == source.read_text(encoding='utf-8'), (label, 'body changed')
                print('PASS revoked before publication', label, flush=True)
            finally:
                (barrier / 'resume').touch()
                if child.poll() is None:
                    child.terminate()
                    try: child.wait(timeout=10)
                    except subprocess.TimeoutExpired: child.kill(); child.wait()
    finally:
        proc.terminate()
        try: proc.wait(timeout=10)
        except subprocess.TimeoutExpired: proc.kill(); proc.wait()
