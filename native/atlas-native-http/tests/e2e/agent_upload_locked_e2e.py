import json,os,pathlib,socket,sqlite3,subprocess,sys,tempfile,time,urllib.request,hashlib
urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
backend=sys.argv[1]
with tempfile.TemporaryDirectory(prefix='atlas-locked-',dir='/tmp') as tmp:
 root=pathlib.Path(tmp); sd=root/'socket'; sd.mkdir(mode=0o700)
 env=dict(os.environ,ATLAS_TEST_AGENT_SOCKET_DIR=str(sd),ATLAS_TEST_AGENT_UPLOAD='1')
 proc=subprocess.Popen([backend,'--root',str(root/'data'),'--port','0','--enable-agent-socket'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
 try:
  proc.stdin.write('test-owner\n');proc.stdin.flush();port=proc.stdout.readline().strip()
  def owner(path,value=None,method=None):
   data=None if value is None else json.dumps(value).encode();req=urllib.request.Request('http://127.0.0.1:'+port+path,data=data,method=method,headers={'X-Atlas-Token':'test-owner','Content-Type':'application/json'})
   with urllib.request.urlopen(req,timeout=10) as r:return json.load(r)
  for i in range(100):
   if (sd/'agent.sock').exists(): break
   time.sleep(.05)
  profile=owner('/api/agents',{'name':'test'})
  owner('/api/agents/'+profile['id'],{'name':'test','permissions':{'default':{'read':True,'add':True}}},'PUT')
  def send(payload):
   data=json.dumps(payload).encode();sock=socket.socket(socket.AF_UNIX);sock.connect(str(sd/'agent.sock'));sock.sendall(b'POST /api/agent/default/uploads HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Atlas-Agent-Token: '+profile['token'].encode()+b'\r\nContent-Type: application/json\r\nContent-Length: '+str(len(data)).encode()+b'\r\nConnection: close\r\n\r\n'+data);out=b''
   while True:
    data=sock.recv(65536)
    if not data:break
    out+=data
   sock.close();head,body=out.split(b'\r\n\r\n',1);return int(head.split()[1]),json.loads(body)
  data=b'a'*2048
  status,start=send({'action':'begin','name':'Locked','kind':'note','size':len(data),'request_id':'lock-check','digest':hashlib.sha256(data).hexdigest()});assert status==201,(status,start)
  conn=sqlite3.connect(root/'data'/'.default'/'atlas.sqlite3',timeout=10);conn.execute('BEGIN EXCLUSIVE')
  try:
   status,chunk=send({'action':'chunk','upload':start['upload'],'offset':0,'bytes':list(data[:1024])})
   print('locked chunk response:',status,chunk,flush=True)
   assert status==200,(status,chunk)
  finally:conn.rollback();conn.close()
  status,chunk=send({'action':'chunk','upload':start['upload'],'offset':1024,'bytes':list(data[1024:])})
  assert status==200 and chunk['offset']==2048, (status,chunk)
  status,finish=send({'action':'finish','upload':start['upload']})
  assert status==201, (status,finish)
  result=owner('/api/w/default/notes/'+finish['id'])
  assert result['text']==data.decode()
  print('PASS upload completes after database unlock',flush=True)
 finally:
  proc.terminate();proc.wait(timeout=10)
