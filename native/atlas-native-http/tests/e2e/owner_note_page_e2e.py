import json, os, pathlib, subprocess, sys, tempfile, time, threading, urllib.request, urllib.error
urllib.request.install_opener(urllib.request.build_opener(urllib.request.ProxyHandler({})))
with tempfile.TemporaryDirectory(prefix='atlas-owner-page-') as name:
 root=pathlib.Path(name);barrier=root/'page-barrier';barrier.mkdir();patchbarrier=root/'patch-barrier';patchbarrier.mkdir();env=dict(os.environ,ATLAS_TEST_REQUIRE_NOTE_LEASE='1',ATLAS_TEST_OWNER_PAGE_BARRIER=str(barrier),ATLAS_TEST_OWNER_PATCH_BARRIER=str(patchbarrier));p=subprocess.Popen([sys.argv[1],'--root',str(root/'data'),'--port','0'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env=env)
 try:
  p.stdin.write('test-owner\n');p.stdin.flush();port=p.stdout.readline().strip();assert port.isdigit()
  def req(path,value=None,method=None):
   data=None if value is None else json.dumps(value).encode();request=urllib.request.Request('http://127.0.0.1:'+port+path,data=data,method=method,headers={'X-Atlas-Token':'test-owner','Content-Type':'application/json'})
   try:
    with urllib.request.urlopen(request,timeout=30) as r:return r.status,json.load(r)
   except urllib.error.HTTPError as e:return e.code,json.load(e)
  def ok(response,expected=200):
   status,data=response;assert status==expected,(status,data);return data
  spaces=[('local','default')];x=ok(req('/api/workspaces',{'name':'protected','protected':True,'password':'test-password'}),201);spaces.append(('protected',x['id']))
  for encrypted in (False,True):
   d=root/('ep' if encrypted else 'e');d.mkdir();cap=ok(req('/api/workspaces/authorize',{'operation':'export','path':str(d)}))['capability'];payload={'capability':cap,'name':d.name,'protected':encrypted}
   if encrypted:payload['password']='test-password'
   made=ok(req('/api/workspaces/create-external',payload),201);attach={'capability':made['capability']}
   if encrypted:attach.update(password='test-password',test_protected=True)
   spaces.append((d.name,ok(req('/api/workspaces/attach',attach))['id']))
  for label,wid in spaces:
   note=ok(req('/api/w/'+wid+'/notes',{'title':'title','text':'a🙂бcd'}),201);nid=note['id'];base='/api/w/'+wid+'/notes/'+nid
   if label=='local':
    (barrier/'enabled').touch();result=[];thread=threading.Thread(target=lambda:result.append(req(base+'/page?offset=1&limit=2')));thread.start();deadline=time.monotonic()+5
    while not (barrier/'ready').exists() and time.monotonic()<deadline:time.sleep(.01)
    assert (barrier/'ready').exists(),'page barrier';started=time.monotonic();ok(req('/api/w/'+wid+'/board'));assert time.monotonic()-started<2,'board blocked by page';(barrier/'resume').touch();thread.join(5);assert not thread.is_alive();ok(result[0]);(barrier/'enabled').unlink()
   page=ok(req(base+'/page?offset=1&limit=2'));assert page['text']=='🙂б',(label,page);revision=page['revision'];assert ok(req(base+'/page?offset=1&limit=2&revision='+revision))['text']=='🙂б'
   lease=ok(req(base+'/edit-lease',{'action':'acquire'}))['lease'];payload={'lease':lease,'request_id':'request-1','revision':revision,'start':1,'end':3,'text':'Привет'}
   draft={k:v for k,v in payload.items() if k not in ('lease',)};rescue=dict(draft,action='save',session=lease);draftid=ok(req(base+'/page-rescue',rescue))['id'];assert ok(req(base+'/page-rescue',{'action':'get','session':lease}))['draft']==draft
   newer=dict(draft,text='Новый черновик',request_id='request-2');ok(req(base+'/page-rescue',dict(newer,action='save',session=lease)));assert not ok(req(base+'/page-rescue',{'action':'delete','id':draftid,'draft':draft}))['deleted'];assert ok(req(base+'/page-rescue',{'action':'list'}))['drafts'][0]['text']=='Новый черновик';assert ok(req(base+'/page-rescue',{'action':'delete','id':draftid,'draft':newer}))['deleted']
   recovery=dict(newer,action='save',session=lease);draftid=ok(req(base+'/page-rescue',recovery))['id'];ok(req(base+'/edit-lease',{'action':'release','lease':lease}));assert ok(req(base+'/page-rescue',{'action':'get','session':lease}))['draft']==newer;assert ok(req(base+'/page-rescue',recovery))['ok'];assert ok(req(base+'/page-rescue',{'action':'delete','id':draftid,'draft':newer}))['deleted'];lease=ok(req(base+'/edit-lease',{'action':'acquire'}))['lease'];payload['lease']=lease
   if label=='local':
    (patchbarrier/'enabled').touch();result=[];thread=threading.Thread(target=lambda:result.append(req(base+'/page',payload,'PATCH')));thread.start();deadline=time.monotonic()+5
    while not (patchbarrier/'ready').exists() and time.monotonic()<deadline:time.sleep(.01)
    assert (patchbarrier/'ready').exists(),'patch barrier';started=time.monotonic();ok(req('/api/w/'+wid+'/board'));assert time.monotonic()-started<2,'board blocked by patch';(patchbarrier/'resume').touch();thread.join(5);assert not thread.is_alive();saved=ok(result[0]);(patchbarrier/'enabled').unlink()
   else:saved=ok(req(base+'/page',payload,'PATCH'))
   again=ok(req(base+'/page',payload,'PATCH'));assert saved['revision']==again['revision'] and again['replayed'],(label,saved,again)
   current=ok(req(base+'/page?offset=0&limit=100'));assert current['text']=='aПриветcd',(label,current)
   changed=dict(payload,request_id='request-2');assert req(base+'/page',changed,'PATCH')[0]==409,label
   title_request={'lease':lease,'request_id':'rename-1','revision':saved['revision'],'title':'Новое название'};renamed=ok(req(base+'/title',title_request));assert renamed['title']=='Новое название';assert ok(req(base+'/title',title_request))['replayed'];unchanged=ok(req(base+'/page?offset=0&limit=100'));assert unchanged['text']=='aПриветcd' and unchanged['title']=='Новое название',(label,unchanged)
   ok(req(base+'/edit-lease',{'action':'release','lease':lease}));assert req(base+'/page?offset=1&limit=2&revision='+revision)[0]==409,label
   md='```python\nprint(1)\n```\n';md_note=ok(req('/api/w/'+wid+'/notes',{'title':'markdown','text':md}),201)['id'];context=ok(req('/api/w/'+wid+'/notes/'+md_note+'/page?offset=10&limit=5'))['markdown_context'];assert context['kind']=='fence' and context['opener']=='```python',(label,context)
   for body,offset,kind in [('$$\nx^2\n$$\n',3,'math'),('|a|b|\n|---|---|\n|1|2|\n',16,'table')]:
    oid=ok(req('/api/w/'+wid+'/notes',{'title':kind,'text':body}),201)['id'];context=ok(req('/api/w/'+wid+'/notes/'+oid+'/page?offset='+str(offset)+'&limit=5'))['markdown_context'];assert context['kind']==kind,(label,kind,context)
   print('PASS',label,flush=True)
 finally:
  p.terminate()
  try:p.wait(timeout=10)
  except subprocess.TimeoutExpired:p.kill();p.wait()
