import {test} from 'node:test';
import assert from 'node:assert/strict';
import {restorePosition} from '../src/boardRecovery.ts';

test('restore changes only the chosen existing card position and keeps new objects and layout',()=>{
 const current={objects:[{id:'a',x:10,y:20,title:'new',imageWidth:80},{id:'new',x:2,y:3,title:'added',imageWidth:12}],edges:[{id:'edge'}],stacks:[{id:'group'}]};
 const draft={objects:[{id:'a',x:1,y:2,title:'old',imageWidth:30},{id:'deleted',x:4,y:5,title:'gone',imageWidth:10}],edges:[],stacks:[]};
 const result=restorePosition(current,draft,'a');
 assert.deepEqual(result,{...current,objects:[{...current.objects[0],x:1,y:2},current.objects[1]]});
 assert.equal(restorePosition(current,draft,'deleted'),null);
 assert.equal(restorePosition(current,draft,'new'),null);
 assert.equal(current.objects[0].x,10);
});

test('three-way merge preserves independent movement, metadata, cards, links and groups',async()=>{
 const {mergeBoards}=await import('../src/boardRecovery.ts');
 const base={objects:[{id:'a',x:0,y:0,title:'before'},{id:'b',x:1,y:1,title:'b'}],edges:[],stacks:[],_atlasRevision:'base'};
 const ours={...base,objects:[{...base.objects[0],x:20},base.objects[1]]};
 const theirs={...base,objects:[{...base.objects[0],title:'after'},base.objects[1],{id:'c',x:3,y:3,title:'new'}],edges:[{id:'e',from:'a',to:'c'}],stacks:[{id:'s',ids:['a','c']}],_atlasRevision:'remote'};
 const merged=mergeBoards(base,ours,theirs);assert.ok(merged);assert.equal(merged.objects[0].x,20);assert.equal(merged.objects[0].title,'after');assert.equal(merged.objects.length,3);assert.deepEqual(merged.edges,theirs.edges);assert.deepEqual(merged.stacks,theirs.stacks);assert.equal(merged._atlasRevision,'remote');
});
test('three-way merge refuses conflicting changes and dangling references',async()=>{
 const {mergeBoards}=await import('../src/boardRecovery.ts');const base={objects:[{id:'a',x:0,y:0}],edges:[],stacks:[]};
 assert.equal(mergeBoards(base,{...base,objects:[{id:'a',x:1,y:0}]},{...base,objects:[{id:'a',x:2,y:0}]}),null);
 assert.equal(mergeBoards(base,{...base,objects:[]},{...base,edges:[{id:'e',from:'a',to:'a'}]}),null);
 assert.equal(mergeBoards(base,{...base,objects:[]},{...base,objects:[{id:'a',x:5,y:0}]}),null);
});

test('three-way merge rejects a card in two concurrent groups',async()=>{
 const {mergeBoards}=await import('../src/boardRecovery.ts');
 const base={objects:[{id:'a'},{id:'b'},{id:'c'}],edges:[],stacks:[]};
 const left={...base,stacks:[{id:'one',ids:['a','b']}]};const right={...base,stacks:[{id:'two',ids:['a','c']}]};
 assert.equal(mergeBoards(base,left,right),null);
});

test('three-way merge rejects duplicate connections',async()=>{
 const {mergeBoards}=await import('../src/boardRecovery.ts');
 const base={objects:[{id:'a'},{id:'b'}],edges:[],stacks:[]};
 assert.equal(mergeBoards(base,{...base,edges:[{id:'e1',from:'a',to:'b'}]},{...base,edges:[{id:'e2',from:'b',to:'a'}]}),null);
});

test('backup includes only a matching base that fits the request limit',async()=>{
 const {recoverySnapshot}=await import('../src/boardRecovery.ts');
 const snapshot={_atlasRevision:'r',text:'abc'};const base={_atlasRevision:'r',text:'before'};
 assert.deepEqual(recoverySnapshot(snapshot,base,'secret')._atlasBase,base);
 assert.equal(recoverySnapshot(snapshot,{...base,_atlasRevision:'other'},'secret')._atlasBase,undefined);
 const large={_atlasRevision:'r',text:'x'.repeat(4_800_000)};assert.equal(recoverySnapshot(large,large,'secret')._atlasBase,undefined);
});
