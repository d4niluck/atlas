import {WordsIcon,MeaningIcon,AnswerIcon,ChatIcon} from './SearchModeIcons';
import {selectSearchMode,type SearchMode,type SimpleSearchMode} from './searchMode';
import {watchRagEvents} from './ragEvents';
import {chatReadiness} from './chatReadiness';
import {appendVoiceText} from './voiceText';
import React,{useEffect,useMemo,useRef,useState} from 'react';
import {WorkspaceAccessDialog} from './WorkspaceAccessDialog';
import {SearchResults,type SearchResult} from './SearchResults';
import {VoiceInput} from './VoiceInput';
import {ChatPanel} from './ChatPanel';
import {searchWithRetry} from './searchRetry';
import './folder-search.css';

type Item={id:string;path:string;size:number;text:boolean};
type Folder={id:string;name:string;folder:boolean;temporary?:boolean};
type Estimate={ram:number;files:number;content:number;path:string;skipped:number;disk:number;seconds:number;semanticSeconds:number|null;capability:string};
type Snapshot={version?:string;unchanged?:boolean;files?:Item[];offline?:boolean;busy?:boolean;pending?:number};
const post=(data:unknown)=>({method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});
async function request<T>(url:string,options?:RequestInit):Promise<T>{
 const res=await fetch(url,options),data=await res.json().catch(()=>{throw Error('Не удалось получить ответ Atlas. Повторите попытку.')});
 if(!res.ok)throw Error(data.error||'Папка недоступна');
 return data;
}
const duration=(n:number)=>n<60?n+' с':Math.ceil(n/60)+' мин';
export function ConnectFolder({onOpen,choosing,onDismiss,onEmpty}:{onOpen:(folder:Folder)=>void;choosing:boolean;onDismiss:()=>void;onEmpty:()=>void}){
 const [estimate,setEstimate]=useState<Estimate>(),[busy,setBusy]=useState(false),[error,setError]=useState('');
 const [exclude,setExclude]=useState(''),[previous,setPrevious]=useState(''),[temporary,setTemporary]=useState(false);
 const [pending,setPending]=useState('');
 useEffect(()=>{
  const t=(window as any).__TAURI__;
  if(!t?.event)return;
  let live=true,off:(()=>void)|undefined;
  const receive=()=>void t.core.invoke('pending_folder').then((v:string)=>{if(live&&v)setPending(v)}).catch(()=>{});
  void t.event.listen('atlas-finder-folder',receive).then((f:()=>void)=>{if(live){off=f;receive()}else f()});
  return()=>{live=false;off?.()};
 },[]);
 const close=()=>{setPending('');setEstimate(undefined);setError('');setTemporary(false);setExclude('');setPrevious('')};
 async function run(){
  if(busy)return;
  setBusy(true);setError('');
  try{
   const capability=estimate?.capability??await (window as any).__TAURI__.core.invoke('select_workspace_directory',pending?{operation:'finder',expected:pending}:{operation:'folder'});
   if(!capability)return;
   if(!estimate||previous!==exclude){
    const value=await request<Estimate>('/api/workspaces/estimate-folder',post({capability,exclude}));
    setEstimate(value);setPrevious(exclude);
   }else{
    const folder=await request<Folder>('/api/workspaces/connect-folder',post({capability,exclude,temporary}));
    close();onOpen(folder);
   }
  }catch(e){setError(String(e).replace(/^Error: /,''));setEstimate(undefined)}
  finally{setBusy(false)}
 }
 if(pending&&!estimate&&!error)return <WorkspaceAccessDialog title="Поиск из Finder" busy={busy} onClose={close} onSubmit={e=>{e.preventDefault();void run()}}><div className="folder-path">{pending}</div><p>Проверить содержимое папки и оценить размер индекса?</p><div className="access-actions"><button type="button" disabled={busy} onClick={close}>Отмена</button><button type="submit" disabled={busy}>Оценить</button></div></WorkspaceAccessDialog>;
 return <>{choosing&&!estimate&&!error&&<WorkspaceAccessDialog title="Создать пространство" busy={busy} onClose={onDismiss} onSubmit={e=>{e.preventDefault();if(!busy)onEmpty()}}>
 <div className="space-options">
 <button type="submit" disabled={busy}>Создать пустое пространство</button>
 <button type="button" disabled={busy} onClick={()=>{onDismiss();void run()}}>Подключить папку</button>
 </div><div className="access-actions"><button type="button" disabled={busy} onClick={onDismiss}>Отмена</button></div>
 </WorkspaceAccessDialog>}
 {busy&&!estimate&&!pending&&<WorkspaceAccessDialog title="Проверяем папку…" busy onClose={()=>{}} onSubmit={e=>e.preventDefault()}><progress aria-label="Оценка папки"/></WorkspaceAccessDialog>}
 {(estimate||error)&&<WorkspaceAccessDialog title="Подключить папку" busy={busy} onClose={close} onSubmit={e=>{e.preventDefault();void run()}}>
 {error&&<p role="alert">{error}</p>}
 {estimate&&<>
 <div className="folder-path">{estimate.path}</div>
 <dl className="folder-estimate">
 <dt>Файлы</dt><dd>{estimate.files}</dd>
 <dt>Проверим содержимое</dt><dd>{estimate.content}</dd>
 <dt>Поиск по словам</dt><dd>≈ {duration(estimate.seconds)} – {duration(estimate.seconds*4)}</dd>
 {estimate.semanticSeconds && <><dt>Поиск по смыслу</dt><dd>ещё ≈ {duration(estimate.semanticSeconds)} – {duration(estimate.semanticSeconds*4)}</dd></>}
 <dt>Индекс на диске</dt><dd>≈ {estimate.disk}–{estimate.disk*3} МБ</dd>
 <dt>Рабочая память обхода</dt><dd>≈ {estimate.ram} МБ</dd>
 </dl>
 <small>Приблизительно, без учёта загрузки моделей и распаковки документов.</small>
 <small>Оригиналы останутся на месте. Atlas сохранит индекс и будет обновлять его автоматически.</small>
 <label>Исключить из поиска<input placeholder="*.log, archive, drafts" value={exclude} disabled={busy} onChange={e=>setExclude(e.target.value)}/></label>
 <label className="folder-check"><input type="checkbox" checked={temporary} disabled={busy} onChange={e=>setTemporary(e.target.checked)}/>Удалить индекс при закрытии вкладки</label>
 </>}
 <div className="access-actions"><button type="button" disabled={busy} onClick={close}>{error?'Закрыть':'Отмена'}</button>
 {estimate&&<button type="submit" disabled={busy}>{busy?'Подготовка…':previous!==exclude?'Пересчитать':'Подключить'}</button>}</div>
 </WorkspaceAccessDialog>}</>
}
type Node={path:string;name:string;file?:Item;children:Map<string,Node>};
function tree(files:Item[]){
 const root:Node={path:'',name:'',children:new Map()};
 for(const file of files){
  let current=root;
  for(const name of file.path.split('/')){
   const path=current.path?current.path+'/'+name:name;
   if(!current.children.has(name))current.children.set(name,{name,path,children:new Map()});
   current=current.children.get(name)!;
  }
  current.file=file;
 }
 return root;
}
const inside=(path:string,scope:string)=>path===scope||path.startsWith(scope+'/');
type Handle={prepare:()=>Promise<void>;cancel:()=>void;flushDescription:()=>Promise<void>};
export function FolderSearch({id,name,active,register,onSettings}:{id:string;name:string;active:boolean;register:(h:Handle)=>void;onSettings:()=>void}){
 const prefix='/api/w/'+id;
 const [snapshot,setSnapshot]=useState<Snapshot>({busy:true}),[expanded,setExpanded]=useState(new Set<string>()),[scope,setScope]=useState<string[]>([]);
 const [query,setQuery]=useState(''),[mode,setMode]=useState<SearchMode|'chat'>('lexical'),[results,setResults]=useState<SearchResult[]|null>(null),[answer,setAnswer]=useState('');
 const [error,setError]=useState(''),[busy,setBusy]=useState(false),[hidden,setHidden]=useState(false),[preview,setPreview]=useState<{item:Item;text:string}>();
 const [limit,setLimit]=useState(300);
 const controller=useRef<AbortController|null>(null),anchor=useRef(''),revision=useRef(0),last=useRef('');
 const previous=useRef<SimpleSearchMode>('lexical'),streamId=useRef('');
 const [chatStarted,setChatStarted]=useState(false);
 const [phase,setPhase]=useState('');
 const [semantic,setSemantic]=useState<{available:boolean;message:string;indexing?:boolean;progress?:{phase?:string;completed?:number;total?:number}}>({available:false,message:'Проверяем индекс…'});
 const [rag,setRag]=useState<Parameters<typeof chatReadiness>[1]>({available:false,message:'Проверяем модель ответа…'});
 const [settings,setSettings]=useState({semantic_enabled:true,rag_enabled:true,chat_enabled:true,agentic:false});
 useEffect(()=>{
  if(!active)return;
  let live=true,timer=0;
  async function poll(){
   try{
    const state=await request<typeof semantic>(prefix+'/semantic/status');
    if(live)setSemantic(state);
   }catch{if(live)setSemantic({available:false,message:'Не удалось проверить индекс'})}
   if(live)timer=window.setTimeout(poll,1200);
  }
  void poll();
  const update=()=>void request<typeof settings>('/api/settings/app').then(v=>{if(live)setSettings(v)}).catch(()=>{});
  update();window.addEventListener('atlas-search-settings',update);
  return()=>{live=false;clearTimeout(timer);window.removeEventListener('atlas-search-settings',update)};
 },[active,prefix]);
 useEffect(()=>{
  if(!active||(mode!=='chat'&&mode!=='rag'))return;
  let live=true,timer=0;
  async function poll(){
   try{const state=await request<typeof rag>(prefix+'/rag/status');if(live)setRag(state)}
   catch{if(live)setRag({available:false,message:'Не удалось проверить модель ответа'})}
   if(live)timer=window.setTimeout(poll,2500);
  }
  void poll();return()=>{live=false;clearTimeout(timer)};
 },[active,prefix,mode]);
 useEffect(()=>{
  if(!settings.chat_enabled){setChatStarted(false);if(mode==='chat')setMode(previous.current)}
 },[settings.chat_enabled,mode]);
 const stop=()=>{
  if(streamId.current)void fetch(prefix+'/rag/cancel/'+streamId.current,{method:'POST',keepalive:true}).catch(()=>{});
  streamId.current='';setPhase('');controller.current?.abort();controller.current=null;setBusy(false)};
 const clear=()=>{stop();setAnswer('');setResults(null);setError('')};
 useEffect(()=>{register({prepare:async()=>{stop()},cancel:()=>{},flushDescription:async()=>{}})});
 useEffect(()=>{
  if(!active)return;
  let live=true,timer=0,version='';
  async function poll(){
   try{
    const data=await request<Snapshot>(prefix+'/folder'+(version?'?version='+version:''));
    if(!live)return;
    const signature=JSON.stringify(data);
    if(data.version)version=data.version;
    if(!data.unchanged&&last.current!==signature){
     if(last.current){const interrupted=!!controller.current;clear();if(interrupted)setError('Содержимое папки обновилось. Повторите поиск.');revision.current++;setPreview(undefined)}
     version=data.version??'';last.current=signature;setSnapshot(data);
    }
   }catch{if(live){version='';last.current='';clear();setSnapshot({offline:true})}}
   if(live)timer=window.setTimeout(poll,2500);
  }
  void poll();return()=>{live=false;clearTimeout(timer);stop();revision.current++}
 },[active,prefix]);
 const files=snapshot.files??[];
 const rows=useMemo(()=>{
  const list:{node:Node;depth:number}[]=[];
  function walk(n:Node,depth:number){
   const sorted=[...n.children.values()].sort((a,b)=>Number(!!a.file)-Number(!!b.file)||a.name.localeCompare(b.name));
   for(const node of sorted){list.push({node,depth});if(expanded.has(node.path))walk(node,depth+1)}
  }
  walk(tree(files),0);return list;
 },[files,expanded]);
 const selected=useMemo(()=>files.filter(f=>scope.some(p=>inside(f.path,p))).map(f=>f.id),[scope,files]);
 const empty=scope.length>0&&!selected.length;
 function choose(paths:string[]){clear();setScope(paths);setPreview(undefined);revision.current++}
 function select(node:Node,event:React.MouseEvent){
  const pos=rows.findIndex(r=>r.node.path===anchor.current),end=rows.findIndex(r=>r.node===node);
  if(event.shiftKey&&pos>=0){choose(rows.slice(Math.min(pos,end),Math.max(pos,end)+1).map(r=>r.node.path));return}
  anchor.current=node.path;
  if(event.metaKey||event.ctrlKey){choose(scope.includes(node.path)?scope.filter(p=>p!==node.path):scope.concat(node.path));return}
  choose([node.path]);
  if(node.file)void show(node.file.id);
  else toggle(node.path);
 }
 function toggle(path:string){const next=new Set(expanded);if(next.has(path))next.delete(path);else next.add(path);setExpanded(next)}
 async function show(fileId:string){
  const item=files.find(f=>f.id===fileId);if(!item)return;
  const n=++revision.current;
  try{
   const data=item.text?await request<{text:string}>(prefix+'/objects/'+item.id+'/search-text'):{text:'Доступен поиск по имени файла.'};
   if(n===revision.current)setPreview({item,text:data.text});
  }catch(e){if(n===revision.current)setError(String(e))}
 }
 async function reveal(item:Item,copy:boolean,open=false){
  try{const data=await request<{path:string}>(prefix+'/folder/reveal',post({id:item.id,copy,open}));if(copy)await navigator.clipboard.writeText(data.path)}
  catch(e){setError(String(e))}
 }
 function switchMode(next:'lexical'|'semantic'|'rag'|'chat'){
  clear();setPreview(undefined);
  if(next==='chat')setChatStarted(true);
  if(next==='chat'||next==='rag'){setMode(next);return}
  const choice=mode==='chat'?next:selectSearchMode(mode,previous.current,next);
  previous.current=choice;setMode(choice);
 }
 async function search(e:React.FormEvent){
  e.preventDefault();if(!query.trim()||empty||busy||snapshot.busy||missing)return;
  clear();revision.current++;setPreview(undefined);setBusy(true);
  const c=new AbortController();controller.current=c;
  const options:RequestInit={...post({}),signal:c.signal};
  let poll:AbortController|undefined;
  function attempt(){
   setPhase(mode==='rag'?'Ищем источники и готовим ответ…':'Ищем…');
   const id=mode==='rag'?crypto.randomUUID():'';
   streamId.current=id;
   options.body=JSON.stringify({query:query.trim(),mode,object_ids:scope.length?selected:undefined,...(id?{request_id:id,agentic:settings.agentic}:{})});
   if(!id)return;
   const watcher=new AbortController();poll=watcher;
   void watchRagEvents(prefix,id,watcher.signal,event=>{
    if(c.signal.aborted||watcher.signal.aborted)return;
    if(event.type==='progress')setPhase(event.text);
    if(event.type==='token')setAnswer(a=>a+event.text);
    if(event.type==='reset')setAnswer('');
   }).catch(()=>{});
  }
  try{
   attempt();
   const response=await searchWithRetry(prefix+(mode==='rag'?'/rag/search':'/search'),options,()=>{
    poll?.abort();streamId.current='';setPhase('Ждём готовности индекса…');
   },attempt);
   const data=await response.json().catch(()=>{throw Error('Сервер не ответил. Повторите поиск.')});
   if(c.signal.aborted)return;
   poll?.abort();
   if(!response.ok)throw Error(data.error==='Invalid request'?'Не удалось выполнить поиск. Повторите запрос.':data.error||'Поиск недоступен');
   if(data.error)setError(data.error);setResults(data.results??[]);setAnswer(data.answer??'');
  }catch(e){if(!c.signal.aborted)setError(e instanceof Error?e.message:'Поиск недоступен')}
  finally{poll?.abort();if(controller.current===c){streamId.current='';stop()}}
 }
 const progress=semantic.progress;
 const missing=mode!=='lexical'&&!settings.semantic_enabled?'Поиск по смыслу выключен в настройках':
  mode==='rag'&&!settings.rag_enabled?'Поиск с ответом выключен в настройках':mode==='rag'&&!rag.available?rag.message:'';
 const status=snapshot.busy?'Индексируем файлы…'+(snapshot.pending?' Осталось '+snapshot.pending:''):
  missing||(semantic.indexing?(progress?.phase?'Смысловая индексация · '+progress.phase:'Подготавливаем смысловой индекс…'):!semantic.available&&settings.semantic_enabled?semantic.message:'');
 function modeButton(value:'lexical'|'semantic'|'rag'|'chat',label:string,icon:React.ReactNode){
  const pressed=mode===value||(mode==='hybrid'&&(value==='lexical'||value==='semantic'));
  return <button type="button" key={value} className={pressed?'active':''} aria-label={label} title={label} aria-pressed={pressed} onClick={()=>switchMode(value)}>{icon}</button>
 }
 return <main className="folder-layout">
 {!hidden&&<aside aria-label="Дерево файлов"><div className="folder-row"><strong title={name}>{name}</strong><button title="Обновить" onClick={()=>{void request(prefix+'/folder/refresh',post({})).catch(e=>setError(String(e)))}}>↻</button></div>
 <div className="folder-tree">{rows.slice(0,limit).map(({node,depth})=><button key={node.path} title={node.path} style={{paddingLeft:10+depth*14}} aria-pressed={scope.includes(node.path)} onClick={e=>select(node,e)}><span>{node.file?'·':expanded.has(node.path)?'▾':'▸'}</span>{node.name}</button>)}
 {rows.length>limit&&<button onClick={()=>setLimit(limit+300)}>Показать ещё</button>}</div>
 <small role="status">{snapshot.offline?'Папка недоступна':snapshot.busy?'Индексация… '+(snapshot.pending??''):'Файлов в индексе · '+files.length}</small></aside>}
 <section className="folder-main"><div className="folder-tools modes">
 <button aria-label="Дерево файлов" title="Дерево файлов" onClick={()=>setHidden(!hidden)}>☰</button>
 {modeButton('lexical','Поиск по словам',<WordsIcon/>)}
 {modeButton('semantic','Поиск по смыслу',<MeaningIcon/>)}
 {modeButton('rag','Поиск с ответом',<AnswerIcon/>)}
 {settings.chat_enabled&&modeButton('chat','Чат',<ChatIcon/>)}
 <button title="Настройки поиска" aria-label="Настройки поиска" onClick={onSettings}>⚙</button></div>
 {snapshot.offline?<p role="alert">Проверьте доступ к папке. Atlas повторит подключение автоматически.</p>:<>
 {scope.length>0&&<div className="folder-row folder-scope"><button onClick={()=>choose([])}>Все файлы</button><span>{selected.length} выбрано</span>{scope.slice(0,5).map(p=><button key={p} title={p} onClick={()=>choose(scope.filter(v=>v!==p))}>{p} ×</button>)}</div>}
 {(status||phase)&&<div className="folder-progress" role="status">
 <span>{status||phase}</span>
 {semantic.indexing&&!!progress?.total&&!snapshot.busy&&<span>{progress.completed??0} / {progress.total}</span>}
 {(snapshot.busy||semantic.indexing||busy)&&<progress aria-label="Ход поиска" value={!snapshot.busy&&semantic.indexing&&progress?.total?progress.completed??0:undefined} max={progress?.total||1}/>}
 </div>}
 {error&&<p role="alert">{error}</p>}
 {empty&&<p>В выбранной области нет файлов.</p>}
 {!empty&&chatStarted&&settings.chat_enabled&&<div className="chat-wrapper" hidden={mode!=='chat'}><ChatPanel prefix={prefix} objectIds={selected} visible={active&&mode==='chat'} readiness={snapshot.busy?'Подготавливаем файлы…':chatReadiness(settings,rag,semantic.message)} onOpen={show} onOpenSettings={onSettings}/></div>}
 {!empty&&mode!=='chat'&&
 <><form className="search-form" onSubmit={search}><div className="voice-field"><VoiceInput active={active} onText={t=>setQuery(q=>appendVoiceText(q,t))}/><input aria-label="Поиск по папке" value={query} onChange={e=>setQuery(e.target.value)} placeholder="Что вы хотите найти?"/></div>
 {busy?<button className="search-stop" type="button" onClick={e=>{e.preventDefault();stop()}}>Остановить</button>:<button className="primary" type="submit" disabled={snapshot.busy||!!missing||!query.trim()}>Найти</button>}</form>
 {answer&&<p className="folder-answer">{answer}</p>}
 <SearchResults results={results} onOpen={show}/></>}
 {preview&&<article className="folder-preview"><div className="folder-row"><strong>{preview.item.path}</strong>{/\.(pdf|docx|txt|md|png|jpg|jpeg|webp|gif)$/i.test(preview.item.path)&&<button onClick={()=>void reveal(preview.item,false,true)}>Открыть</button>}<button onClick={()=>void reveal(preview.item,true)}>Скопировать путь</button><button onClick={()=>void reveal(preview.item,false)}>В Finder</button><button onClick={()=>setPreview(undefined)}>Закрыть</button></div><pre>{preview.text}</pre></article>}
 </>}
 </section></main>
}
