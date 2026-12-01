// Only a definite size rejection guarantees the server did not commit the edit.
export function isNoteSizeRejection(error:unknown):error is Error {return error instanceof Error&&'status' in error&&error.status===413}
export function validNoteTitle(title:string):boolean{return title.trim().length>0&&new TextEncoder().encode(title).length<=1000}
