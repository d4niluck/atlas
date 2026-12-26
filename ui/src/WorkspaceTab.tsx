import React from 'react';
import {WorkspaceTitle} from './WorkspaceTitle';

type Props = {name:string; active:boolean; busy:boolean; onSelect:()=>void; onRename:(name:string)=>Promise<void>; onClose:()=>void};
export function WorkspaceTab({name, active, busy, onSelect, onClose, onRename}:Props){
 const tab=React.useRef<HTMLSpanElement>(null);
 React.useLayoutEffect(()=>{
  const item=tab.current,strip=item?.parentElement;
  if(!active||!item||!strip)return;
  const reveal=()=>item.scrollIntoView({block:'nearest',inline:'nearest'});
  reveal();
  const observer=new ResizeObserver(reveal);
  observer.observe(strip);
  observer.observe(item);
  return ()=>observer.disconnect();
 },[active,name]);
 return <span ref={tab} className={'workspace-tab '+(active?'active':'')}>
  {active?<WorkspaceTitle name={name} onRename={onRename}/>:<button type="button" title={name} onClick={onSelect}>{name}</button>}
  <button type="button" className="workspace-tab-close" aria-label={`Закрыть вкладку ${name}`} title="Закрыть вкладку" disabled={busy} onClick={onClose}>×</button>
 </span>;
}
