export type MarkdownContext = {kind:'plain'|'fence'|'math'|'table'|'unknown';opener?:string;header?:string;delimiter?:string;previous?:string|null};
export type PagedText = {text:string;offset:number;next_offset:number|null;markdown_context?:MarkdownContext};

// Keep page boundaries on line boundaries without dropping text. Long single
// lines remain intact and use the explicit source-text fallback.
export function alignMarkdownPage<T extends PagedText>(page:T,highlight?:{start:number;end:number}|null):T {
 if(page.next_offset===null)return page;
 const boundary=page.text.lastIndexOf('\n')+1;
 if(boundary<1||boundary===page.text.length)return page;
 const text=page.text.slice(0,boundary),end=page.offset+Array.from(text).length;
 if(highlight&&highlight.start<page.next_offset&&highlight.end>page.offset&&Math.min(highlight.end,page.next_offset)>end)return page;
 return {...page,text,next_offset:end};
}
function fence(line:string){const m=line.match(/^ {0,3}(`{3,}|~{3,})(.*)$/);return m?{mark:m[1][0],width:m[1].length,tail:m[2],opener:line}:null}
function delimiter(line:string){const cells=line.trim().replace(/^\||\|$/g,'').split('|');return cells.length>0&&cells.every(c=>/^:?-{3,}:?$/.test(c.trim()))}
function isList(line:string){return /^ {0,3}(?:[-+*]|\d{1,9}[.)])\s/.test(line)}
function unsupported(line:string){return /^\s*</.test(line)||/\[[^\]]+\]\[[^\]]*\]|\[\^[^\]]+\]/.test(line)}

/** Prefix/suffix only affect rendering, never saved source offsets. */
export function markdownPage(text:string,offset:number,nextOffset:number|null,context?:MarkdownContext):{safe:boolean;prefix:string;suffix:string} {
 const fallback={safe:false,prefix:'',suffix:''};
 if(offset===0&&!context)context={kind:'plain'};
 if(!context||context.kind==='unknown'||(offset>0&&!context.kind))return fallback;
 if(nextOffset!==null&&!text.endsWith('\n'))return fallback;
 let state=context.kind,open=context.opener||'',header=context.header||'',separator=context.delimiter||'',previous=context.previous||'';
 let prefix='',complex=false,blank=false;
 if(state==='fence'){const f=fence(open);if(!f)return fallback;prefix=open+'\n'}
 else if(state==='math')prefix='$$\n';
 else if(state==='table'){if(!header||!separator)return fallback;prefix=header+'\n'+separator+'\n'}
 else if(state==='plain'&&delimiter(text.split('\n')[0])){if(!previous)return fallback;prefix=previous+'\n'}
 const lines=text.split('\n');if(text.endsWith('\n'))lines.pop();
 for(const line of lines){
  const mark=fence(line);
  if(state==='fence'){const current=fence(open);if(!current)return fallback;if(mark&&mark.mark===current.mark&&mark.width>=current.width&&!mark.tail.trim())state='plain';continue}
  if(state==='math'){if(line.trim()==='$$')state='plain';continue}
  if(complex){if(blank&&line.trim()&&!/^\s/.test(line)&&!line.startsWith('>')&&!isList(line)){complex=false;blank=false}else{blank=!line.trim();continue}}
  if(/^\s*>/.test(line)||isList(line)){complex=true;blank=false;continue}
  if(unsupported(line))return fallback;
  if(mark){state='fence';open=line;previous='';continue}
  if(line.trim()==='$$'){state='math';previous='';continue}
  if(line.includes('$$'))return fallback;
  if(state==='table'){if(line.includes('|')&&line.trim())continue;state='plain'}
  if(delimiter(line)){if(previous){state='table';header=previous;separator=line;previous='';continue}return fallback}
  previous=line.includes('|')&&line.trim()?line:'';
 }
 // An unconfirmed table header might have its separator on the next page.
 if(nextOffset!==null&&(complex||(state==='plain'&&previous)))return fallback;
 let suffix='';if(state==='fence'){const current=fence(open);if(!current)return fallback;suffix=(text.endsWith('\n')?'':'\n')+current.mark.repeat(current.width)+'\n'}else if(state==='math')suffix=(text.endsWith('\n')?'':'\n')+'$$\n';
 return {safe:true,prefix,suffix};
}
