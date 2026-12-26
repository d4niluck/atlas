import concurrent.futures,json,os,pathlib,signal,subprocess,sys,tempfile,time,urllib.request,urllib.error
urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
for mode in ('local',):
 with tempfile.TemporaryDirectory(prefix='atlas-commit-crash-') as tmp:
  root=pathlib.Path(tmp);barrier=root/'barrier';barrier.mkdir();proc=None
  def start(use_barrier):
   global proc,base
   env={**os.environ,'ATLAS_TEST_REQUIRE_NOTE_LEASE':'1'}
   if use_barrier:env['ATLAS_TEST_EDIT_COMMIT_BARRIER']=str(barrier)
   proc=subprocess.Popen([sys.argv[1],'--root',str(root/'data'),'--port','0'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env,start_new_session=True);proc.stdin.write('owner-test-secret\n');proc.stdin.flush();port=proc.stdout.readline().strip();assert port.isdigit();base='http://127.0.0.1:'+port
  def req(path,body=None,method=None):
   data=None if body is None else json.dumps(body).encode();r=urllib.request.Request(base+path,data=data,headers={'X-Atlas-Token':'owner-test-secret','Content-Type':'application/json'},method=method)
   try:
    with urllib.request.urlopen(r,timeout=10) as x:return x.status,json.load(x)
   except urllib.error.HTTPError as x:return x.code,json.load(x)
  def kill():
   try:os.killpg(proc.pid,signal.SIGKILL)
   except ProcessLookupError:pass
   proc.wait(timeout=10)
  try:
   start(True);wid='default'
   prefix='/api/w/'+wid;status,opened=req(prefix+'/board-rescue',{'action':'open'});assert status==200,(mode,status,opened)
   draft={'objects':[{'id':'unique-board-crash-61744','x':123,'y':456}],'edges':[],'stacks':[],'_atlasRevision':'f'*64}
   status,r=req(prefix+'/board-rescue',{'action':'save','session':opened['session'],'board':draft});assert status==200,(mode,status,r)
   kill();start(False)
   status,r=req(prefix+'/board-rescue',{'action':'list'});assert status==200 and any(x['board']==draft for x in r['drafts']),(mode,status,r)
  finally:
   if proc and proc.poll() is None:kill()
