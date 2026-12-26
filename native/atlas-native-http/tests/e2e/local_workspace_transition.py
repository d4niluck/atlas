"""Run against the production backend. Optional second executable creates a pre-update database."""
import hashlib
import json
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from contextlib import contextmanager

@contextmanager
def backend(binary, root, blocked=False):
    key = secrets.token_hex(32)
    process = subprocess.Popen([binary, '--root', root, '--port', '0', '--token-stdin'],
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        process.stdin.write(key + '\n')
        process.stdin.flush()
        port = process.stdout.readline().strip()
        if blocked:
            assert port == 'ATLAS_LEGACY_WORKSPACE' and process.wait(timeout=10) != 0
            yield None
            return
        assert port.isdigit()
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        def api(path, body=None, method=None, fail=False):
            binary = isinstance(body, bytes)
            data = body if binary or body is None else json.dumps(body).encode()
            request = urllib.request.Request('http://127.0.0.1:' + port + '/api/' + path,
                data=data, method=method, headers={'X-Atlas-Token':key, 'Content-Type':
                    'application/octet-stream' if binary else 'application/json'})
            try:
                with opener.open(request,timeout=30) as response:
                    assert not fail, path
                    return response.read() if path.endswith('/content') else json.load(response)
            except urllib.error.HTTPError as error:
                assert fail and 400 <= error.code < 600, (path, error.code, error.read()[:180])
        yield api
    finally:
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=10)

def fingerprint(folder):
    return {str(p.relative_to(folder)): (p.lstat().st_mtime_ns,
            hashlib.sha256(p.read_bytes()).digest() if p.is_file() and not p.is_symlink() else None)
            for p in folder.rglob('*')}

def run(current, previous):
    with tempfile.TemporaryDirectory() as tmp:
        base=Path(tmp).resolve()
        root=base/'registry'
        out=base/'copies'
        out.mkdir()
        payload=b'%PDF-1.4\n% isolated test\n%%EOF'
        with backend(previous,root) as api:
            note=api('w/default/notes',{'title':'Before','text':'Сохранить'})['id']
            fid=api('w/default/files?filename=fixture.pdf',payload)['id']
            retired=api('workspaces',{'name':'Old'})['id']
            registered=api('workspaces',{'name':'Collision'})['id']
        # No prior operation lock on the hidden source. Even a failed
        # cross-space copy must leave this directory unchanged.
        (root/registered/'.atlas-operation.lock').unlink(missing_ok=True)
        old=root/retired
        (old/'workspace.atlas').write_bytes(b'old')
        nested=old/'folder'
        nested.mkdir()
        (root/'.atlas-external-workspaces.json').write_text(json.dumps([{'id':registered,'path':str(nested)}]))
        before=[fingerprint(d) for d in (old,root/registered)]
        with backend(current,root) as api:
            def grant(op,d):
                return api('workspaces/authorize',{'operation':op,'path':str(d)})['capability']
            def export(d, fail=False, **extra):
                return api('workspaces/export',{'ids':['default'],'capability':grant('export',d),**extra},fail=fail)
            data=api('workspaces')
            assert data['legacy_skipped'] and [v['id'] for v in data['workspaces']]==['default']
            for wid in [retired,registered,registered.upper()]:
                api('w/'+wid+'/board',fail=True)
                api('w/default/files/copy',{'source_workspace':wid,'source_id':fid,'expected_revision':'0'*64},fail=True)
                api('workspaces/'+wid+'/duplicate',{},fail=True)
                api('workspaces/'+wid,method='DELETE',fail=True)
            api('workspaces',{'protected':True,'name':'Denied'},fail=True)
            api('workspaces/authorize',{'operation':'attach','path':str(out)},fail=True)
            api('workspaces/import',{'capability':grant('import',old)},fail=True)
            export(out,True,move=True)
            export(nested,True)
            assert not list(out.iterdir())
            name=export(out)['folder']
            dup=api('workspaces/default/duplicate',{})['workspaces'][0]['id']
            imp=api('workspaces/import',{'capability':grant('import',out/name)})['workspaces'][0]['id']
            assert len({'default',dup,imp})==3
            new=api('workspaces',{'name':'New'})['id']
            api('workspaces/'+new,{'name':'Renamed'},'PATCH')
            api('workspaces/'+new,method='DELETE')
            api('workspaces/default/close',{})
        with backend(current,root) as api:
            assert {v['id'] for v in api('workspaces')['workspaces']}=={'default',dup,imp}
            for wid in ('default',dup,imp):
                prefix='w/'+wid+'/'
                assert {x['id'] for x in api(prefix+'board')['objects']}=={note,fid}
                assert api(prefix+'files/'+fid+'/content')==payload
        assert before==[fingerprint(d) for d in (old,root/registered)]
        for marker in ('.atlas-protected','workspace.atlas'):
            path=root/'.default'/marker
            path.symlink_to('missing')
            initial=fingerprint(root)
            with backend(current,root,True): pass
            assert fingerprint(root)==initial
            path.unlink()

if __name__=='__main__':
    run(sys.argv[1],sys.argv[-1])
    print('PASS local workspace transition')
