import React, {useRef} from 'react';
import {applyFormat, type Format} from './markdown-format';
import './markdown-editor.css';

type Props={readOnly?:boolean;text:string;onChange:(text:string)=>void;inputRef?:React.RefObject<HTMLTextAreaElement|null>;onScroll?:React.UIEventHandler<HTMLTextAreaElement>};
const actions:{kind:Format;label:string;symbol:string}[]=[
 {kind:'bold',label:'Жирный',symbol:'Ж'}, {kind:'italic',label:'Курсив',symbol:'К'},
 {kind:'strike',label:'Зачёркнутый',symbol:'S'}, {kind:'heading',label:'Заголовок',symbol:'H'},
 {kind:'list',label:'Маркированный список',symbol:'•'}, {kind:'ordered',label:'Нумерованный список',symbol:'1.'},
 {kind:'quote',label:'Цитата',symbol:'❞'}, {kind:'code',label:'Код',symbol:'</>'},
 {kind:'link',label:'Ссылка',symbol:'↗'},
];
export function insertTab(e:React.KeyboardEvent<HTMLTextAreaElement>,text:string,onChange:(text:string)=>void){
 if(e.key!=='Tab'||e.shiftKey||e.ctrlKey||e.metaKey||e.altKey)return;
 e.preventDefault();const element=e.currentTarget;const start=element.selectionStart;const end=element.selectionEnd;
 if(!document.execCommand('insertText',false,'  ')){onChange(text.slice(0,start)+'  '+text.slice(end));requestAnimationFrame(()=>element.setSelectionRange(start+2,start+2))}
}
export function MarkdownEditor({text,onChange,inputRef,onScroll,readOnly}:Props){
 const ownInput=useRef<HTMLTextAreaElement>(null);const input=inputRef||ownInput;
 function format(kind:Format){
  const element=input.current;if(!element)return;
  const result=applyFormat(text,element.selectionStart,element.selectionEnd,kind);
  // Use the browser's editing command so formatting participates in native undo.
  let first=0;while(first<text.length&&first<result.text.length&&text[first]===result.text[first])first++;
  let end=text.length,nextEnd=result.text.length;
  while(end>first&&nextEnd>first&&text[end-1]===result.text[nextEnd-1]){end--;nextEnd--;}
  element.focus();element.setSelectionRange(first,end);
  if(!document.execCommand('insertText',false,result.text.slice(first,nextEnd)))onChange(result.text);
  requestAnimationFrame(()=>{element.focus();element.setSelectionRange(result.start,result.end)});
 }
 return <div className="markdown-editor"><div className="markdown-toolbar" role="toolbar" aria-label="Форматирование текста">
  {actions.map(a=><button key={a.kind} type="button" disabled={readOnly} title={a.label} aria-label={a.label} onMouseDown={e=>e.preventDefault()} onClick={()=>format(a.kind)}>{a.symbol}</button>)}
 </div><textarea readOnly={readOnly} ref={input} onScroll={onScroll} onKeyDown={e=>{if(!readOnly)insertTab(e,text,onChange)}} value={text} onChange={e=>onChange(e.target.value)} placeholder="Начните писать…" aria-label="Текст заметки"/></div>;
}
