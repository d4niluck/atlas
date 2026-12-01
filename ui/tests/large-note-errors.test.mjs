import {test} from 'node:test';
import assert from 'node:assert/strict';
import {build} from 'esbuild';
import {mkdtemp,rm} from 'node:fs/promises';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
test('only a definite size rejection unlocks the editor',async()=>{const dir=await mkdtemp(join(process.cwd(),'.atlas-large-errors-'));try{const out=join(dir,'errors.mjs');await build({entryPoints:['src/large-note-errors.ts'],outfile:out,bundle:true,platform:'node',format:'esm',logLevel:'silent'});const {isNoteSizeRejection,validNoteTitle}=await import(pathToFileURL(out).href);assert.equal(validNoteTitle('  '),false);assert.equal(validNoteTitle('а'.repeat(500)),true);assert.equal(validNoteTitle('а'.repeat(501)),false);assert.equal(validNoteTitle('Hello'),true);assert.equal(isNoteSizeRejection(Object.assign(Error('too large'),{status:413})),true);assert.equal(isNoteSizeRejection(Object.assign(Error('conflict'),{status:409})),false);assert.equal(isNoteSizeRejection(Error('network')),false);assert.equal(isNoteSizeRejection(null),false)}finally{await rm(dir,{recursive:true,force:true})}});
