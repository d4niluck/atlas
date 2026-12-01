import {test} from 'node:test';
import assert from 'node:assert/strict';
import {build} from 'esbuild';
import {renderToStaticMarkup} from 'react-dom/server';
import React from 'react';
import {mkdtemp,rm} from 'node:fs/promises';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';

test('large note shows only current page with Unicode-aware range and navigation',async()=>{
 const dir=await mkdtemp(join(process.cwd(),'.atlas-large-note-'));
 try {
  const out=join(dir,'viewer.mjs');await build({entryPoints:['src/LargeNoteViewer.tsx'],outfile:out,bundle:true,platform:'node',format:'esm',external:['react','react-dom'],loader:{'.css':'empty'},logLevel:'silent'});
  const {LargeNoteViewer}=await import(pathToFileURL(out).href);
  const html=renderToStaticMarkup(React.createElement(LargeNoteViewer,{initial:{id:'n',title:'Большая заметка',text:'😀Тест',offset:0,next_offset:5,total:50000,revision:'r'},load:async()=>{},onClose:()=>{}}));
  assert.match(html,/Большая заметка/);assert.match(html,/1–5 \/ 50000/);assert.match(html,/Навигация по заметке/);assert.match(html,/😀Тест/);
  const marked=renderToStaticMarkup(React.createElement(LargeNoteViewer,{initial:{id:'n',title:'Заметка',text:'😀Тест',offset:100,next_offset:105,total:50000,revision:'r'},highlight:{start:101,end:105},load:async()=>{},onClose:()=>{}}));
  assert.match(marked,/<mark>Тест<\/mark>/);assert.match(marked,/101–105 \/ 50000/);
  const stale=renderToStaticMarkup(React.createElement(LargeNoteViewer,{initial:{id:'n',title:'Заметка',text:'😀Тест',offset:100,next_offset:105,total:50000,revision:'r'},highlight:{start:101,end:105,text:'другой текст'},load:async()=>{},onClose:()=>{}}));
  assert.match(stale,/Фрагмент изменился/);assert.doesNotMatch(stale,/<mark>/);
  const partial=renderToStaticMarkup(React.createElement(LargeNoteViewer,{initial:{id:'n',title:'Заметка',text:'часть\n',offset:100,next_offset:106,total:50000,revision:'r'},highlight:{start:100,end:200,text:'часть\n'+'x'.repeat(94)},load:async()=>{},onClose:()=>{}}));assert.match(partial,/Показана часть найденного фрагмента/);assert.match(partial,/<mark>часть/);
  const code=renderToStaticMarkup(React.createElement(LargeNoteViewer,{initial:{id:'n',title:'Код',text:'print(1)\n',offset:100,next_offset:109,total:50000,revision:'r',markdown_context:{kind:'fence',opener:'```python'}},load:async()=>{},onClose:()=>{}}));
  assert.match(code,/<code[^>]*>/);assert.doesNotMatch(code,/показана исходным текстом/);
  const table=renderToStaticMarkup(React.createElement(LargeNoteViewer,{initial:{id:'n',title:'Таблица',text:'| 1 | 2 |\n',offset:100,next_offset:110,total:50000,revision:'r',markdown_context:{kind:'table',header:'| x | y |',delimiter:'|---|---|'}},load:async()=>{},onClose:()=>{}}));assert.match(table,/<table>/);assert.match(table,/<td>1<\/td>/);
  const math=renderToStaticMarkup(React.createElement(LargeNoteViewer,{initial:{id:'n',title:'Формула',text:'x^2\n',offset:100,next_offset:104,total:50000,revision:'r',markdown_context:{kind:'math'}},load:async()=>{},onClose:()=>{}}));assert.match(math,/katex/);
 } finally {await rm(dir,{recursive:true,force:true})}
});
