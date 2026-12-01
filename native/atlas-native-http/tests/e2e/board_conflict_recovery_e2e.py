"""Verify conflict snapshots and guarded board saves on four isolated workspace types."""
import json, os, pathlib, socket, subprocess, sys, tempfile, time, urllib.error, urllib.request
urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
with tempfile.TemporaryDirectory(prefix='atlas-board-recovery-') as name:
 root=pathlib.Path(name);sockdir=root/'socket';sockdir.mkdir(mode=0o700);barrier=root/'probe';barrier.mkdir();(barrier/'resume').touch();env={**os.environ,'ATLAS_TEST_REQUIRE_NOTE_LEASE':'1','ATLAS_TEST_AGENT_SOCKET_DIR':str(sockdir),'ATLAS_TEST_SETTINGS_SERIAL_BARRIER':str(barrier)}
 # Production builds ignore the test socket override; verify the hook before enabling a socket.
 probe=subprocess.Popen([sys.argv[1],'--root',str(root/'probe-data'),'--port','0'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
 try:
  probe.stdin.write('isolated-probe\n');probe.stdin.flush();probe_port=probe.stdout.readline().strip();assert probe_port.isdigit(),'probe backend unavailable'
  request=urllib.request.Request('http://127.0.0.1:'+probe_port+'/api/test/hold-serial',data=b'{}',headers={'X-Atlas-Token':'isolated-probe','Content-Type':'application/json'})
  try:
   with urllib.request.urlopen(request,timeout=10) as response:assert response.status==200,'test-hook backend required'
  except urllib.error.HTTPError:raise RuntimeError('test-hook backend required; agent socket was not started')
 finally:
  probe.terminate();probe.wait(timeout=15)
 proc=subprocess.Popen([sys.argv[1],'--root',str(root/'data'),'--port','0','--enable-agent-socket'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
 try:
  proc.stdin.write('isolated-owner\n');proc.stdin.flush();port=proc.stdout.readline().strip();assert port.isdigit()
  def req(path,value=None,method=None):
   payload=None if value is None else json.dumps(value).encode();request=urllib.request.Request('http://127.0.0.1:'+port+path,data=payload,method=method,headers={'X-Atlas-Token':'isolated-owner','Content-Type':'application/json'})
   try:
    with urllib.request.urlopen(request,timeout=30) as response:return response.status,json.load(response)
   except urllib.error.HTTPError as error:return error.code,json.load(error)
  def agent(path,key,value):
   payload=json.dumps(value).encode();sock=socket.socket(socket.AF_UNIX);sock.settimeout(20);sock.connect(str(sockdir/'agent.sock'));sock.sendall(b'POST '+path.encode()+b' HTTP/1.1\r\nHost: localhost\r\nX-Atlas-Agent-Token: '+key.encode()+b'\r\nContent-Type: application/json\r\nContent-Length: '+str(len(payload)).encode()+b'\r\n\r\n'+payload);raw=b''
   while True:
    chunk=sock.recv(65536)
    if not chunk:break
    raw+=chunk
   sock.close();head,body=raw.split(b'\r\n\r\n',1);return int(head.split()[1]),json.loads(body)
  def ok(response,expected=200):
   status,value=response;assert status==expected,('unexpected HTTP status',status,expected);return value
  spaces=[('local','default')];spaces.append(('protected',ok(req('/api/workspaces',{'name':'protected','protected':True,'password':'test-pass'}),201)['id']))
  for encrypted in (False,True):
   disk=root/('protected-external' if encrypted else 'external');disk.mkdir();cap=ok(req('/api/workspaces/authorize',{'operation':'export','path':str(disk)}))['capability'];payload={'capability':cap,'name':disk.name,'protected':encrypted}
   if encrypted:payload['password']='test-pass'
   created=ok(req('/api/workspaces/create-external',payload),201);attach={'capability':created['capability']}
   if encrypted:attach.update(password='test-pass',test_protected=True)
   spaces.append((disk.name,ok(req('/api/workspaces/attach',attach))['id']))
  for label,wid in spaces:
   profile=ok(req('/api/agents',{'name':'synthetic-'+label}),201);ok(req('/api/agents/'+profile['id'],{'name':'synthetic-'+label,'permissions':{wid:{'read':True,'add':True,'edit':True}}},'PUT'))
   prefix='/api/w/'+wid;note=ok(req(prefix+'/notes',{'title':'synthetic','text':'fixture'}),201);board=ok(req(prefix+'/board'));local=json.loads(json.dumps(board));local['objects'][0]['x']=321;local['_atlasBase']=board
   session=ok(req(prefix+'/board-rescue',{'action':'open'}))['session'];ok(req(prefix+'/board-rescue',{'action':'save','session':session,'board':local}))
   status,added=agent('/api/agent/'+wid+'/notes',profile['token'],{'title':'agent fixture','text':'fixture','request_id':'request-'+label});assert status==201,(label,status)
   agent_board=ok(req(prefix+'/board'));assert any(item['id']==added['id'] for item in agent_board['objects']),label
   remote=json.loads(json.dumps(agent_board));remote['objects'][0]['y']=123;current=ok(req(prefix+'/board',remote,'PUT'))
   status,_=req(prefix+'/board',local,'PUT');assert status==409,(label,status)
   drafts=ok(req(prefix+'/board-rescue',{'action':'list'}))['drafts'];assert any(x['board']==local for x in drafts),label
   other=ok(req(prefix+'/board-rescue',{'action':'open'}))['session'];ok(req(prefix+'/board-rescue',{'action':'save','session':other,'board':current}))
   drafts=ok(req(prefix+'/board-rescue',{'action':'list'}))['drafts'];assert len(drafts)>=2 and any(x['board']==local for x in drafts),label
   print('PASS',label,flush=True)
 finally:
  proc.terminate();proc.wait(timeout=15)
