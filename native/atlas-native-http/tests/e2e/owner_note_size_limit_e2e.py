import json,os,pathlib,subprocess,sys,tempfile,urllib.request,urllib.error
urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
with tempfile.TemporaryDirectory(prefix='atlas-owner-limit-') as name:
 root=pathlib.Path(name);env=dict(os.environ,ATLAS_TEST_REQUIRE_NOTE_LEASE='1');p=subprocess.Popen([sys.argv[1],'--root',str(root/'data'),'--port','0'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
 try:
  p.stdin.write('test-owner\n');p.stdin.flush();port=p.stdout.readline().strip();assert port.isdigit()
  def req(path,value=None,method=None):
   data=None if value is None else json.dumps(value).encode();request=urllib.request.Request('http://127.0.0.1:'+port+path,data=data,method=method,headers={'X-Atlas-Token':'test-owner','Content-Type':'application/json'})
   try:
    with urllib.request.urlopen(request,timeout=180) as r:return r.status,json.load(r)
   except urllib.error.HTTPError as e:return e.code,json.load(e)
  status,note=req('/api/w/default/notes',{'title':'test','text':'small'});assert status==201,(status,note);nid=note['id'];files=list(root.rglob(nid+'.md'));assert len(files)==1,files
  with files[0].open('wb') as f:
   data=b'a'*(1024*1024)
   for _ in range(100):f.write(data)
  base='/api/w/default/notes/'+nid;status,page=req(base+'/page?offset=0&limit=1');assert status==200,(status,page);status,lock=req(base+'/edit-lease',{'action':'acquire'});assert status==200,(status,lock)
  payload={'lease':lock['lease'],'request_id':'size-boundary','revision':page['revision'],'start':0,'end':0,'text':'b'};status,error=req(base+'/page',payload,'PATCH');assert status==413 and '100 МиБ' in error['error'],(status,error);assert files[0].stat().st_size==100*1024*1024;print('PASS 100 MiB + one byte rejected with useful message',flush=True)
 finally:
  p.terminate()
  try:p.wait(timeout=10)
  except subprocess.TimeoutExpired:p.kill();p.wait()
