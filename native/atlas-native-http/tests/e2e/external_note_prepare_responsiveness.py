"""Exercise board edits and permission revocation during external note preparation.

Usage: python3 script.py BACKEND CLI. Uses temporary workspaces and credentials.
"""
import json, os, pathlib, subprocess, sys, tempfile, time, threading, urllib.error, urllib.request
urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
backend, cli = map(lambda p: str(pathlib.Path(p).resolve()),sys.argv[1:3])
with tempfile.TemporaryDirectory(prefix='atlas-external-prep-',dir='/tmp') as tmp:
 root=pathlib.Path(tmp); sock=root/'sock';sock.mkdir(mode=0o700);barrier=root/'barrier';barrier.mkdir();(barrier/'enabled').touch();patch_barrier=root/'patch-barrier';patch_barrier.mkdir();(patch_barrier/'enabled').touch();cancel_barrier=root/'cancel-barrier';cancel_barrier.mkdir();(cancel_barrier/'enabled').touch()
 index_barrier=root/'index-barrier';index_barrier.mkdir();(index_barrier/'enabled').touch()
 env=dict(os.environ,ATLAS_TEST_LARGE_INDEX_EXCLUSIVE_BARRIER=str(index_barrier),ATLAS_TEST_AGENT_SOCKET_DIR=str(sock),ATLAS_TEST_AGENT_UPLOAD='1',ATLAS_TEST_REQUIRE_NOTE_LEASE='1',ATLAS_TEST_EXTERNAL_NOTE_PREP_BARRIER=str(barrier),ATLAS_TEST_EXTERNAL_PATCH_PREP_BARRIER=str(patch_barrier),ATLAS_TEST_EXTERNAL_CANCEL_BARRIER=str(cancel_barrier))
 proc=subprocess.Popen([backend,'--root',str(root/'data'),'--port','0','--enable-agent-socket'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
 try:
  proc.stdin.write('test-owner\n');proc.stdin.flush();port=proc.stdout.readline().strip();assert port.isdigit()
  def call(path,payload=None,method=None,timeout=10):
   body=None if payload is None else json.dumps(payload).encode();request=urllib.request.Request('http://127.0.0.1:'+port+path,data=body,method=method,headers={'X-Atlas-Token':'test-owner','Content-Type':'application/json'})
   try:
    with urllib.request.urlopen(request,timeout=timeout) as response:return response.status,json.load(response)
   except urllib.error.HTTPError as error:return error.code,json.load(error)
  def ok(response,expected=200):
   code,data=response;assert code==expected,(code,data);return data
  for _ in range(200):
   if (sock/'agent.sock').exists():break
   time.sleep(.05)
  else:raise AssertionError('socket unavailable')
  profile=ok(call('/api/agents',{'name':'test-agent'}),201);key=root/'key';key.write_text(profile['token']);key.chmod(0o600)
  path=root/'external';path.mkdir();cap=ok(call('/api/workspaces/authorize',{'operation':'export','path':str(path)}))['capability'];made=ok(call('/api/workspaces/create-external',{'capability':cap,'name':'external','protected':False}),201);wid=ok(call('/api/workspaces/attach',{'capability':made['capability']}))['id']
  def permissions(add):return {'name':'test-agent','permissions':{wid:{'read':True,'add':add,'edit':True}}}
  ok(call('/api/agents/'+profile['id'],permissions(True),'PUT'))
  source=root/'note.md';source.write_text('Данные для тестирования.\n'*30000)
  def launch(request):return subprocess.Popen([cli,'--key-file',str(key),'--json','create',wid,'Большая заметка',str(source),request],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
  def wait_ready(p):
   deadline=time.monotonic()+30
   while not (barrier/'ready').exists():
    if p.poll() is not None:raise AssertionError(('creation ended early',p.communicate()))
    if time.monotonic()>deadline:raise AssertionError('preparation barrier not reached')
    time.sleep(.05)
  p=launch('one');wait_ready(p)
  t=time.monotonic();board=ok(call('/api/w/'+wid+'/board',timeout=3));print('board GET seconds',round(time.monotonic()-t,3),flush=True)
  t=time.monotonic();ok(call('/api/w/'+wid+'/board',board,'PUT',timeout=3));print('board PUT seconds',round(time.monotonic()-t,3),flush=True)
  assert p.poll() is None
  (barrier/'resume').touch();out,err=p.communicate(timeout=120);assert p.returncode==0,(out,err);note=json.loads(out)['id']
  deadline=time.monotonic()+20
  while not (index_barrier/'ready').exists():
   assert time.monotonic()<deadline,'EXCLUSIVE barrier not reached';time.sleep(.02)
  t=time.monotonic();board=ok(call('/api/w/'+wid+'/board',timeout=2));elapsed=time.monotonic()-t;assert elapsed<1,elapsed
  assert any(o['id']==note for o in board['objects']),board
  print('PASS external board during EXCLUSIVE seconds',round(elapsed,3),flush=True)
  (index_barrier/'resume').touch()
  base='/api/w/'+wid+'/notes/'+note;page=ok(call(base+'/page?offset=0&limit=100'));lease=ok(call(base+'/edit-lease',{'action':'acquire'}))['lease'];payload={'lease':lease,'request_id':'page-1','revision':page['revision'],'start':0,'end':6,'text':'НОВАЯ '};result=[]
  thread=threading.Thread(target=lambda:result.append(call(base+'/page',payload,'PATCH',timeout=30)));thread.start();deadline=time.monotonic()+15
  while not (patch_barrier/'ready').exists():
   assert thread.is_alive(),'patch stopped before barrier'
   assert time.monotonic()<deadline,'patch barrier not reached'
   time.sleep(.05)
  t=time.monotonic();board=ok(call('/api/w/'+wid+'/board',timeout=3));ok(call('/api/w/'+wid+'/board',board,'PUT',timeout=3));print('board GET+PUT during patch seconds',round(time.monotonic()-t,3),flush=True)
  (patch_barrier/'resume').touch();thread.join(30);assert not thread.is_alive();saved=ok(result[0]);assert ok(call(base+'/page?offset=0&limit=20'))['text'].startswith('НОВАЯ ');replay=ok(call(base+'/page',payload,'PATCH'));assert replay['replayed'] and replay['revision']==saved['revision'];ok(call(base+'/edit-lease',{'action':'release','lease':lease}))
  (barrier/'ready').unlink();(barrier/'resume').unlink();lease_result=subprocess.run([cli,'--key-file',str(key),'--json','edit',wid,note,'acquire'],capture_output=True,text=True,env=env,timeout=10);assert lease_result.returncode==0,lease_result.stderr;agent_lease=json.loads(lease_result.stdout)['lease'];replacement=root/'replacement.md';replacement.write_text('Абсолютно новая заметка.\n'*30000)
  p=subprocess.Popen([cli,'--key-file',str(key),'--json','edit',wid,note,'commit',agent_lease,'Обновлённая заметка',str(replacement)],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env);wait_ready(p);t=time.monotonic();board=ok(call('/api/w/'+wid+'/board',timeout=3));ok(call('/api/w/'+wid+'/board',board,'PUT',timeout=3));print('board GET+PUT during agent edit seconds',round(time.monotonic()-t,3),flush=True);(barrier/'resume').touch();out,err=p.communicate(timeout=120);assert p.returncode==0,(out,err);page=ok(call(base+'/page?offset=0&limit=100'));assert page['text'].startswith('Абсолютно новая заметка.');assert page['title']=='Обновлённая заметка';release=subprocess.run([cli,'--key-file',str(key),'--json','edit',wid,note,'release',agent_lease],capture_output=True,text=True,env=env,timeout=10);assert release.returncode==0,release.stderr
  (barrier/'ready').unlink();(barrier/'resume').unlink();p=launch('two');wait_ready(p)
  t=time.monotonic();ok(call('/api/agents/'+profile['id'],permissions(False),'PUT',timeout=5));print('revocation seconds',round(time.monotonic()-t,3),flush=True)
  deadline=time.monotonic()+15
  while not (cancel_barrier/'ready').exists():
   assert time.monotonic()<deadline,'cancel barrier not reached';time.sleep(.02)
  export=root/'export';export.mkdir()
  def try_export():
   cap=ok(call('/api/workspaces/authorize',{'operation':'export','path':str(export)}))['capability']
   return call('/api/workspaces/export',{'capability':cap,'ids':[wid]},timeout=10)
  code,data=try_export();assert code!=200,('export succeeded before canceled worker stopped',data)
  (cancel_barrier/'resume').touch();out,err=p.communicate(timeout=30);assert p.returncode!=0,(out,err)
  deadline=time.monotonic()+30
  while True:
   code,data=try_export()
   if code==200:break
   assert time.monotonic()<deadline,(code,data);time.sleep(.1)
  folder=pathlib.Path(data.get('path') or export/data['folder']);copy=folder/'workspace-1';assert (copy/'atlas.sqlite3').is_file()
  import sqlite3
  with sqlite3.connect(copy/'atlas.sqlite3') as db:
   rows=db.execute("SELECT id FROM objects WHERE kind='note' AND id NOT IN (SELECT id FROM trash)").fetchall()
  assert rows==[(note,)],rows
  board=ok(call('/api/w/'+wid+'/board'));notes=[o for o in board['objects'] if o['kind']=='note'];assert len(notes)==1 and notes[0]['id']==note,notes
  print('PASS cancellation blocks export until stage cleanup; exported workspace contains only committed note',flush=True)
  print('PASS board reads, moves and access revocation during preparation',flush=True)
 finally:
  (barrier/'resume').touch();(patch_barrier/'resume').touch();(cancel_barrier/'resume').touch();(index_barrier/'resume').touch();proc.terminate()
  try:proc.wait(timeout=10)
  except subprocess.TimeoutExpired:proc.kill();proc.wait()
