export function pendingPasteError(active:Map<string,number>,uncertain:Set<string>):string|null{
 if(uncertain.size)return 'Не удалось подтвердить вставку. Перезапустите Atlas перед выходом.';
 if(active.size)return 'Дождитесь завершения вставки перед выходом.';
 return null;
}
