"""External note-publication handshake failure tests on isolated workspaces.

Usage: python3 agent_large_note_worker_handshake_e2e.py TEST_BACKEND
Uses only temporary folders and test passwords. Tests N, EOF, timeout, Y and replay.
"""
import hashlib, json, os, pathlib, select, subprocess, sys, tempfile, time, urllib.error, urllib.request

urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
backend = str(pathlib.Path(sys.argv[1]).resolve())
with tempfile.TemporaryDirectory(prefix='atlas-handshake-', dir='/tmp') as temp:
    root = pathlib.Path(temp)
    proc = subprocess.Popen([backend, '--root', str(root/'data'), '--port', '0'],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    worker = None
    try:
        proc.stdin.write('test-owner\n'); proc.stdin.flush()
        port = proc.stdout.readline().strip(); assert port.isdigit(), proc.stderr.read()
        def owner(path, value=None):
            request = urllib.request.Request('http://127.0.0.1:'+port+path, data=json.dumps(value).encode(),
                                            headers={'X-Atlas-Token':'test-owner','Content-Type':'application/json'})
            try:
                with urllib.request.urlopen(request,timeout=30) as response:return response.status,json.load(response)
            except urllib.error.HTTPError as error:return error.code,json.load(error)
        def require(response, status=200):
            code,value=response;assert code==status,(code,value);return value
        for protected in (False,True):
            label='external-protected' if protected else 'external'
            base=root/label;base.mkdir()
            cap=require(owner('/api/workspaces/authorize',{'operation':'export','path':str(base)}))['capability']
            payload={'capability':cap,'name':'fixture','protected':protected}
            if protected:payload['password']='test-password'
            made=require(owner('/api/workspaces/create-external',payload),201)
            path=pathlib.Path(made['path'])
            def spawn():
                args=[backend,'--protected-workspace-worker',str(path)] if protected else [backend,'--workspace-worker']
                child=subprocess.Popen(args,cwd=path,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
                if protected:
                    write(child,{'action':'unlock','password':'test-password'})
                    assert 'ok' in read(child), 'protected unlock failed'
                return child
            def write(child,command):
                child.stdin.write(json.dumps(command,ensure_ascii=False).encode()+b'\n');child.stdin.flush()
            def read(child,timeout=20):
                ready,_,_=select.select([child.stdout],[],[],timeout)
                if not ready:raise AssertionError((label,'worker read timed out'))
                line=child.stdout.readline()
                assert line,(label,'worker exited',child.poll(),child.stderr.read().decode(errors='replace'))
                return json.loads(line)
            text=('Первоначальный текст 😀\n'*6000).encode();assert len(text)>100000
            def prepare(child,req,title):
                begin={'action':'agent-upload-begin','kind':'note','name':title,'size':len(text),
                       'actor':'agent:test','request_id':req,'digest':hashlib.sha256(text).hexdigest()}
                write(child,begin);started=read(child);assert 'ok' in started,(label,started);stream=started['ok']['stream']
                for i in range(0,len(text),16000):
                    write(child,{'action':'upload-chunk','stream':stream,'bytes':list(text[i:i+16000])})
                    chunk=read(child);assert 'ok' in chunk,(label,chunk)
                write(child,{'action':'agent-note-upload-finish','stream':stream})
                ready=read(child);assert ready=={'prepared':True},(label,ready)
            def board(child):
                write(child,{'action':'get-board','args':[]});value=read(child);assert 'ok' in value,(label,value);return value['ok']
            def assert_preserved(child,existing_id,forbidden):
                cards=board(child)['objects'];matches=[x for x in cards if x['id']==existing_id]
                assert len(matches)==1 and matches[0]['title']=='SENTINEL', (label,cards)
                assert all(x.get('title')!=forbidden for x in cards),(label,cards)
                write(child,{'action':'agent-read-page','args':[existing_id,'0','100']})
                page=read(child);assert page['ok']['text']==text.decode()[:100],(label,page)
                write(child,{'action':'ping'});assert read(child)['ok'] is True,label
            worker=spawn()
            prepare(worker,'success','SENTINEL');worker.stdin.write(b'Y');worker.stdin.flush();created=read(worker)
            assert 'ok' in created,(label,created);existing_id=created['ok']['id']
            prepare(worker,'denied','DENIED');worker.stdin.write(b'N');worker.stdin.flush();denied=read(worker)
            assert 'error' in denied,(label,denied);assert_preserved(worker,existing_id,'DENIED')
            print('PASS denied and normal worker',label,flush=True)
            prepare(worker,'timeout','TIMED OUT');start=time.monotonic();timed=read(worker,20)
            assert 'error' in timed and time.monotonic()-start>=8,(label,timed)
            assert_preserved(worker,existing_id,'TIMED OUT');print('PASS timeout and normal worker',label,flush=True)
            prepare(worker,'eof','EOF');worker.stdin.close();worker.wait(timeout=20);worker.stdout.close();worker.stderr.close()
            worker=spawn();assert_preserved(worker,existing_id,'EOF');print('PASS parent EOF',label,flush=True)
            prepare(worker,'success','SENTINEL');worker.stdin.write(b'Y');worker.stdin.flush();replay=read(worker)
            assert replay['ok']['id']==existing_id and replay['ok']['replayed'] is True,(label,replay)
            assert_preserved(worker,existing_id,'EOF');print('PASS replay and normal worker',label,flush=True)
            worker.stdin.close();worker.wait(timeout=10);worker.stdout.close();worker.stderr.close();worker=None
    finally:
        if worker is not None and worker.poll() is None:worker.kill();worker.wait()
        proc.terminate()
        try:proc.wait(timeout=10)
        except subprocess.TimeoutExpired:proc.kill();proc.wait()
