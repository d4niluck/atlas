import {test} from 'node:test';
import {strict as assert} from 'node:assert';
import {pendingPasteError} from '../src/menuWorkspaceSafety.ts';

test('exit refuses pending or unconfirmed pastes',()=>{
 assert.match(pendingPasteError(new Map([['a',1]]),new Set())!,/Дождитесь/);
 assert.match(pendingPasteError(new Map(),new Set(['a']))!,/подтвердить/);
 assert.equal(pendingPasteError(new Map(),new Set()),null);
});
