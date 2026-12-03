"""Run with test-hook backend and CLI; all spaces and keys are disposable."""
import json
import os
import pathlib
import sqlite3
import threading
import signal
import socket
import time
import subprocess
import sys
import tempfile
import urllib.request

urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
backend, cli = sys.argv[1:]
with tempfile.TemporaryDirectory(prefix='atlas-agent-download-', dir='/private/tmp') as temp:
    root = pathlib.Path(temp)
    env = dict(os.environ, ATLAS_TEST_AGENT_SOCKET_DIR=str(root / 'socket'),
               ATLAS_TEST_REQUIRE_NOTE_LEASE='1', ATLAS_TEST_AGENT_UPLOAD='1')
    process = subprocess.Popen([backend, '--root', str(root / 'data'), '--port', '0', '--enable-agent-socket'],
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                               text=True, env=env, start_new_session=True)
    try:
        process.stdin.write('test-owner\n')
        process.stdin.flush()
        port = process.stdout.readline().strip()
        assert port.isdigit()
        def owner(path, value=None, method=None):
            request = urllib.request.Request('http://127.0.0.1:' + port + path,
                data=None if value is None else json.dumps(value).encode(), method=method,
                headers={'X-Atlas-Token':'test-owner', 'Content-Type':'application/json'})
            with urllib.request.urlopen(request, timeout=30) as response:
                return json.load(response)
        profile = owner('/api/agents', {'name':'test'})
        key = root / 'key'
        key.write_text(profile['token'])
        key.chmod(0o600)
        spaces = ['default', owner('/api/workspaces', {'name':'protected', 'protected':True, 'password':'temporary'})['id']]
        for protected in (False, True):
            disk = root / ('disk-' + str(protected))
            disk.mkdir()
            capability = owner('/api/workspaces/authorize', {'operation':'export', 'path':str(disk)})['capability']
            made = owner('/api/workspaces/create-external', {'capability':capability, 'name':'external', 'protected':protected, 'password':'temporary'})
            spaces.append(owner('/api/workspaces/attach', {'capability':made['capability'], 'password':'temporary', 'test_protected':protected})['id'])
        grants = {wid:{'read':True, 'add':True} for wid in spaces}
        owner('/api/agents/' + profile['id'], {'name':'test', 'permissions':grants}, 'PUT')
        data = bytes(range(256)) * 600
        source = root / 'source.bin'
        source.write_bytes(data)
        def agent(*args):
            return subprocess.run([cli, '--key-file', str(key), '--json', *args], env=env, capture_output=True, text=True, timeout=90)
        for i, wid in enumerate(spaces):
            upload = agent('upload', wid, str(source), 'upload-' + str(i))
            assert upload.returncode == 0, upload.stderr
            object_id = json.loads(upload.stdout)['id']
            output = root / ('download-' + str(i))
            result = agent('download', wid, object_id, str(output))
            assert result.returncode == 0, result.stderr
            assert output.read_bytes() == data and output.stat().st_mode & 0o777 == 0o600
            assert agent('download', wid, object_id, str(output)).returncode != 0
            assert output.read_bytes() == data
            empty = root / ('empty-' + str(i))
            empty.write_bytes(b'')
            uploaded_empty = agent('upload', wid, str(empty), 'empty-' + str(i))
            assert uploaded_empty.returncode == 0, uploaded_empty.stderr
            empty_output = root / ('empty-output-' + str(i))
            result = agent('download', wid, json.loads(uploaded_empty.stdout)['id'], str(empty_output))
            assert result.returncode == 0 and empty_output.read_bytes() == b''
            if i == 0:
                db_path = root / 'data' / '.default' / 'atlas.sqlite3'
                with sqlite3.connect('file:' + str(db_path) + '?mode=ro', uri=True) as db:
                    relative = db.execute('SELECT path FROM objects WHERE id=?', (object_id,)).fetchone()[0]
                directory = (root / 'data' / '.default' / relative).parent
                moved = directory.with_name(directory.name + '-saved')
                outside = root / 'outside'
                outside.mkdir()
                (outside / pathlib.Path(relative).name).write_bytes(b'outside')
                directory.rename(moved)
                directory.symlink_to(outside, target_is_directory=True)
                unsafe_output = root / 'unsafe-output'
                try:
                    assert agent('download', wid, object_id, str(unsafe_output)).returncode != 0 and not unsafe_output.exists()
                finally:
                    directory.unlink()
                    moved.rename(directory)
                slow_input = root / 'slow-input'
                slow_input.write_bytes(bytes(range(256)) * 16384)
                slow_upload = agent('upload', wid, str(slow_input), 'slow-upload')
                assert slow_upload.returncode == 0, slow_upload.stderr
                slow_id = json.loads(slow_upload.stdout)['id']
                slow = socket.socket(socket.AF_UNIX)
                slow.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
                slow.connect(str(root / 'socket' / 'agent.sock'))
                request = ('GET /api/agent/' + wid + '/files/' + slow_id + '/download HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Atlas-Agent-Token: ' + profile['token'] + '\r\nContent-Length: 0\r\nConnection: close\r\n\r\n')
                slow.sendall(request.encode())
                assert slow.recv(1) == b'H'
                time.sleep(0.3)
                grants[wid]['read'] = False
                started = time.monotonic()
                owner('/api/agents/' + profile['id'], {'name':'test', 'permissions':grants}, 'PUT')
                assert time.monotonic() - started < 3, 'Slow download blocked revocation'
                slow.close()
            grants[wid]['read'] = False
            owner('/api/agents/' + profile['id'], {'name':'test', 'permissions':grants}, 'PUT')
            denied = root / ('denied-' + str(i))
            assert agent('download', wid, object_id, str(denied)).returncode != 0 and not denied.exists()
        print('Agent download: four workspace types, integrity, permissions and no overwrite passed')
    finally:
        os.killpg(process.pid, signal.SIGTERM)
        process.wait(timeout=10)

    fake_dir = root / 'fake-socket'
    fake_dir.mkdir(mode=0o700)
    server = socket.socket(socket.AF_UNIX)
    server.bind(str(fake_dir / 'agent.sock'))
    (fake_dir / 'agent.sock').chmod(0o600)
    server.listen()
    def respond_corrupt():
        conn, _ = server.accept()
        with conn:
            request = b''
            while b'\r\n\r\n' not in request:
                request += conn.recv(4096)
            conn.sendall(b'HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nabc\x00')
    thread = threading.Thread(target=respond_corrupt, daemon=True)
    thread.start()
    bad = root / 'unverified-output'
    result = subprocess.run([cli, '--key-file', str(key), 'download', 'default', 'abcd', str(bad)],
                            env=dict(env, ATLAS_TEST_AGENT_SOCKET_DIR=str(fake_dir)), capture_output=True, timeout=10)
    thread.join(timeout=5)
    server.close()
    assert result.returncode != 0 and not bad.exists(), 'Unverified bytes were published'
    assert not list(root.glob('.atlas-download-*')), 'Temporary file remains after failed verification'
    print('Agent download: unsafe source and failed confirmation rejected')
