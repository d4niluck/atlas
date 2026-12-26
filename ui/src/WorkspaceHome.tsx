import {ConnectFolder} from './FolderSearch';
import appConfig from "../src-tauri/tauri.conf.json";
import React, {useState} from 'react';
import {AgentSettings} from './AgentSettings';
import './workspace-portability.css';
type Workspace={id:string;name:string;folder?:boolean;temporary?:boolean};
type Transfer=Promise<{warning:string|null}|null>;
type Props={
 onFolder:(item:Workspace)=>void;
 themeButton:React.ReactNode;
 onSearchSettings:()=>void;
 legacySkipped:boolean;
 workspaces:Workspace[];
 onOpen:(id:string)=>void;
 onCreate:()=>void;
 onDelete:(id:string)=>Promise<void>;
 onRename:(id:string,name:string)=>Promise<void>;
 onDuplicate:(id:string)=>Promise<void>;
 onImport:()=>Transfer;
 onExport:(ids:string[])=>Transfer;
};
export function WorkspaceHome({onFolder,themeButton,onSearchSettings,legacySkipped,workspaces,onOpen,onCreate,onDelete,onRename,onDuplicate,onImport,onExport}:Props){
 const [agentSettings,setAgentSettings]=useState(false);
 const [editing,setEditing]=useState<Workspace|null>(null),[editName,setEditName]=useState('');
 const [confirm,setConfirm]=useState<Workspace|null>(null),[busy,setBusy]=useState(false);
 const [error,setError]=useState(''),[notice,setNotice]=useState(''),[warning,setWarning]=useState('');
 async function transfer(ids?:string[]){
  if(busy)return;
  setBusy(true);setError('');setNotice('');setWarning('');
  try{
   const result=await (ids?onExport(ids):onImport());
   if(result?.warning)setWarning(result.warning);
   else if(result)setNotice(ids?'Копия сохранена.':'Импорт завершён.');
  }catch(e){setError(e instanceof Error?e.message:'Не удалось скопировать пространство.')}
  finally{setBusy(false)}
 }
 async function remove(){if(!confirm||busy)return;setBusy(true);setError('');try{await onDelete(confirm.id);setConfirm(null)}catch(e){setError(e instanceof Error?e.message:'Не удалось удалить пространство.')}finally{setBusy(false)}}
 return <main className="workspace-home"><header className="portable-header"><h1>Ваши пространства</h1><div className="portable-header-actions"><div className="home-tools"><button type="button" className="portable-header-icon" disabled={busy} title="Импортировать пространство" aria-label="Импортировать пространство" onClick={()=>{setError('');void transfer()}}><svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M12 3v12m-4-4 4 4 4-4M4 17v3h16v-3"/></svg></button>
<button type="button" className="portable-header-icon" disabled={busy||!workspaces.some(w=>!w.folder)} title="Сохранить копии всех доступных пространств" aria-label="Сохранить копии всех пространств" onClick={()=>{setError('');void transfer(workspaces.filter(w=>!w.folder).map(w=>w.id))}}><svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M12 16V4m-4 4 4-4 4 4M4 17v3h16v-3"/></svg></button>
<button type="button" className="portable-header-icon" title="Настройки агентов" aria-label="Настройки агентов" onClick={()=>setAgentSettings(true)}><svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><rect x="4" y="7" width="16" height="12" rx="4"/><path d="M12 3v4M9 13h.01M15 13h.01M9 16h6M2 12v3M22 12v3"/></svg></button>
<button type="button" className="portable-header-icon" title="Настройки поиска" aria-label="Настройки поиска" aria-haspopup="dialog" onClick={onSearchSettings}>
 <svg aria-hidden="true" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round">
  <path d="M10 2h4l.6 2.5 2.6 1.5 2.5-.7 2 3.4-1.9 1.8v3l1.9 1.8-2 3.4-2.5-.7-2.6 1.5L14 22h-4l-.6-2.5L6.8 18l-2.5.7-2-3.4 1.9-1.8v-3L2.3 8.7l2-3.4 2.5.7 2.6-1.5Z"/>
  <circle cx="12" cy="12" r="3.5"/>
 </svg>
</button>
{themeButton}
</div>
<ConnectFolder onOpen={onFolder}/>
<button className="primary" onClick={onCreate} disabled={busy}>＋ Создать пространство</button>
</div></header>
 {legacySkipped&&<p role="alert" className="recovery-warning">Некоторые пространства недоступны в этой версии. Откройте их в Atlas 0.0.47. Исходные данные сохранены.</p>}{notice&&<p role="status">{notice}</p>}{warning&&<p role="alert" className="portable-error">{warning}</p>}{error&&!confirm&&!editing&&<p role="alert">{error}</p>}<section className="portable-list" aria-label="Список пространств">{workspaces.map(item=><div className="workspace-home-row" key={item.id}><div className="portable-workspace"><button className="portable-name" onClick={()=>onOpen(item.id)} disabled={busy}>{item.name}</button>{item.folder&&<small>{item.temporary?'Временная папка':'Папка · только чтение'}</small>}
</div><div className="portable-row-actions">{!item.folder&&<button type="button" disabled={busy} title="Дублировать" aria-label={`Дублировать пространство ${item.name}`} onClick={async()=>{setBusy(true);setError('');try{await onDuplicate(item.id);setNotice('Копия пространства создана.')}catch(e){setError(e instanceof Error?e.message:'Не удалось дублировать пространство.')}finally{setBusy(false)}}}><svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2M14 11v6m-3-3h6"/></svg></button>}
<button type="button" disabled={busy} title="Переименовать" aria-label={`Переименовать пространство ${item.name}`} onClick={()=>{setError('');setEditing(item);setEditName(item.name);}}><svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="m4 20 4-1L19 8l-3-3L5 16l-1 4ZM14 7l3 3"/></svg></button>
{!item.folder&&<button type="button" disabled={busy} title="Сохранить копию" aria-label={`Сохранить копию пространства ${item.name}`} onClick={()=>{setError('');void transfer([item.id])}}><svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M12 16V4m-4 4 4-4 4 4M4 17v3h16v-3"/></svg></button>}
<button type="button" disabled={busy} aria-label={`Удалить пространство ${item.name}`} onClick={()=>{setConfirm(item);setError('')}} title="Удалить"><svg aria-hidden="true" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d="M4 7h16M10 4h4M6 7l1 13h10l1-13M10 11v5m4-5v5"/></svg></button>
</div></div>)}</section>
 {editing&&<div className="overlay"><form className="editor workspace-delete" role="dialog" aria-modal="true" aria-label="Переименовать пространство" onSubmit={async e=>{e.preventDefault();if(!editName.trim()||busy)return;setBusy(true);setError('');try{await onRename(editing.id,editName.trim());setEditing(null)}catch(e){setError(e instanceof Error?e.message:'Не удалось переименовать пространство')}finally{setBusy(false)}}}><h2>Переименовать пространство</h2><input autoFocus aria-label="Название пространства" value={editName} onChange={e=>setEditName(e.target.value)}/>{error&&<p role="alert">{error}</p>}<div><button type="button" disabled={busy} onClick={()=>{setEditing(null)}}>Отмена</button><button type="submit" disabled={busy||!editName.trim()}>Сохранить</button></div></form></div>}
 {confirm&&<div className="overlay"><section className="editor workspace-delete" role="dialog" aria-modal="true" aria-label="Подтверждение удаления"><h2>{confirm.folder?'Отключить':'Удалить'} «{confirm.name}»?</h2><p>{confirm.folder?'Atlas удалит индекс и историю поиска. Все исходные файлы останутся на месте.':'Все заметки и файлы этого пространства будут удалены.'}</p>{error&&<p role="alert">{error}</p>}<div><button onClick={()=>setConfirm(null)} disabled={busy}>Отмена</button><button onClick={()=>void remove()} disabled={busy}>Удалить пространство</button></div></section></div>}{agentSettings&&<AgentSettings spaces={workspaces} onClose={()=>setAgentSettings(false)}/>}<footer className="atlas-version">v{appConfig.version}</footer></main>
}
