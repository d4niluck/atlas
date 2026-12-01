// A legacy backup has no base snapshot: apply only the position explicitly selected.
export function restorePosition<T extends {objects:{id:string;x:number;y:number}[]}>(board:T,draft:T,id:string):T|null{
 const saved=draft.objects.find(item=>item.id===id);
 if(!saved||!board.objects.some(item=>item.id===id))return null;
 return {...board,objects:board.objects.map(item=>item.id===id?{...item,x:saved.x,y:saved.y}:item)};
}

type Entity={id:string};
type MergeBoard={objects:Entity[];edges:Entity[];stacks:Entity[];_atlasRevision?:string};
const same=(a:unknown,b:unknown):boolean=>JSON.stringify(a)===JSON.stringify(b);
// Return null instead of guessing when both sides change the same field.
export function mergeBoards<T extends MergeBoard>(base:T,local:T,remote:T):T|null{
 const result={...remote};
 for(const field of ['objects','edges','stacks'] as const){
  const maps=[base,local,remote].map(board=>new Map(board[field].map(item=>[item.id,item])));
  if(maps.some((m,i)=>m.size!==[base,local,remote][i][field].length))return null;
  const [b,l,r]=maps;const order=[...remote[field].map(item=>item.id),...local[field].map(item=>item.id).filter(id=>!r.has(id))];const merged:Entity[]=[];
  for(const id of new Set([...order,...base[field].map(item=>item.id)])){
   const before=b.get(id),ours=l.get(id),theirs=r.get(id);
   if(same(ours,before)){if(theirs)merged.push(theirs);continue}
   if(same(theirs,before)){if(ours)merged.push(ours);continue}
   if(same(ours,theirs)){if(ours)merged.push(ours);continue}
   if(!before||!ours||!theirs)return null;
   const next:Entity={id};
   for(const key of new Set([...Object.keys(before),...Object.keys(ours),...Object.keys(theirs)])){
    const baseValue=(before as Record<string,unknown>)[key],localValue=(ours as Record<string,unknown>)[key],remoteValue=(theirs as Record<string,unknown>)[key];
    if(same(localValue,baseValue))(next as Record<string,unknown>)[key]=remoteValue;
    else if(same(remoteValue,baseValue)||same(localValue,remoteValue))(next as Record<string,unknown>)[key]=localValue;
    else return null;
   }
   merged.push(next);
  }
  result[field]=merged as T[typeof field];
 }
 const ids=new Set(result.objects.map(item=>item.id));
 const pairs=new Set<string>();if(result.edges.some(edge=>{const e=edge as Record<string,unknown>;if(typeof e.from!=='string'||typeof e.to!=='string'||!ids.has(e.from)||!ids.has(e.to)||e.from===e.to)return true;const pair=JSON.stringify([e.from,e.to].sort());if(pairs.has(pair))return true;pairs.add(pair);return false}))return null;
 const members=new Set<string>();if(result.stacks.some(stack=>{const v=(stack as Record<string,unknown>).ids;return !Array.isArray(v)||v.some(id=>{if(typeof id!=='string'||!ids.has(id)||members.has(id))return true;members.add(id);return false})}))return null;
 return result;
}

export function recoverySnapshot<T extends {_atlasRevision?:string}>(snapshot:T,base:T|null,session:string):T&{_atlasBase?:T}{
 const saved=structuredClone(snapshot) as T&{_atlasBase?:T};
 if(base?._atlasRevision&&base._atlasRevision===saved._atlasRevision){
  saved._atlasBase=structuredClone(base);
  if(new TextEncoder().encode(JSON.stringify({action:'save',session,board:saved})).byteLength>9_500_000)delete saved._atlasBase;
 }
 return saved;
}
