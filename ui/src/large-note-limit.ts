// Rescue and page write endpoints accept at most one million UTF-8 bytes.
export const PAGE_TEXT_LIMIT=1_000_000;
export function pageTextFits(text:string):boolean{
 if(text.length>PAGE_TEXT_LIMIT)return false;
 return new TextEncoder().encode(text).byteLength<=PAGE_TEXT_LIMIT;
}
