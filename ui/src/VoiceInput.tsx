import React,{useEffect,useRef,useState} from 'react';
import {createVoiceSession} from './voiceSession';
import {encodeWav} from './voiceWav';
import {createSilenceDetector,signalLevel} from './voiceSignal';
import './voice.css';
type Device='cpu'|'gpu'|'ane';
const encoderSize={base:38,small:163,medium:568};
const devices:Device[]=['cpu','gpu','ane'];
async function selectedDevice():Promise<Device>{
 const device=await invoke('voice_get_device');
 if(!devices.includes(device))throw Error('Неизвестный режим Whisper');
 return device;
}
async function statusFor(quality:Quality,device:Device){
 const status=await invoke('voice_model_status',{quality});
 return status==='installed'&&device==='ane'?invoke('voice_encoder_status',{quality}):status;
}
async function install(quality:Quality,status:string){
 if(status==='corrupt')await invoke('voice_repair_model',{quality});
 await invoke('voice_download_model',{quality,encoder:status==='encoder'});
}
type Quality='base'|'small'|'medium';
const choices:readonly [Quality,string,string][]=[['base','Низкое','60 МБ'],['small','Среднее','190 МБ'],['medium','Высокое','539 МБ']];
const invoke=(name:string,args?:object):Promise<any> => (window as any).__TAURI__.core.invoke(name,args);
async function selected():Promise<Quality>{const q=await invoke('voice_get_quality');if(q==='base'||q==='small'||q==='medium')return q;throw Error('Неизвестная модель распознавания')}
export async function requestMicrophone(pending:{current:string|null}={current:null}){
 const id=crypto.randomUUID();pending.current=id;let started=false;
 try{await invoke('voice_microphone_prompt',{active:true,id});started=true;if(pending.current!==id)throw Error('Запись отменена');return await navigator.mediaDevices.getUserMedia({audio:true})}
 finally{if(pending.current===id)pending.current=null;if(started)await invoke('voice_microphone_prompt',{active:false,id}).catch(()=>{})}
}

export function VoiceSettings(){
 const [quality,setQuality]=useState<Quality|null>(null),[status,setStatus]=useState(''),[error,setError]=useState(''),[saving,setSaving]=useState(false);const localDownload=useRef(false);
 const [device,setDevice]=useState<Device|null>(null);
 useEffect(()=>{
  let live=true;
  Promise.all([selected(),selectedDevice()]).then(([q,d])=>{if(live){setQuality(q);setDevice(d)}}).catch(e=>{if(live)setError(String(e))});
  return()=>{live=false};
 },[]);
 useEffect(()=>{
  if(!quality||!device)return;
  let live=true;
  const refresh=async()=>{
   if(localDownload.current)return;
   try{const value=await statusFor(quality,device);if(live)setStatus(value)}
   catch(e){if(live){setStatus('');setError(String(e))}}
  };
  void refresh();
  const timer=status==='downloading'?setInterval(refresh,2000):undefined;
  return()=>{live=false;if(timer)clearInterval(timer)};
 },[quality,device,status==='downloading']);
 async function changeDevice(next:Device){
  if(next===device)return;
  setSaving(true);setError('');
  try{await invoke('voice_set_device',{device:next});setDevice(next);setStatus('')}
  catch(e){setError('Не удалось сохранить режим Whisper. '+String(e))}
  finally{setSaving(false)}
 }
 async function choose(id:Quality){if(id===quality)return;setSaving(true);setError('');try{await invoke('voice_set_quality',{quality:id});setQuality(id);setStatus('')}catch(e){setError('Не удалось сохранить настройку: '+String(e))}finally{setSaving(false)}}
 async function download(){
  if(!quality||!device)return;
  localDownload.current=true;setStatus('downloading');setError('');
  try{await install(quality,status);setStatus(await statusFor(quality,device))}
  catch(e){setStatus(status);setError(String(e))}
  finally{localDownload.current=false}
 }
 if(!/Mac/.test(navigator.platform))return null;
 const disabled=!quality||saving||status==='downloading';
 return <section className="search-settings-block">
  <h3>Голосовой ввод</h3>
  <div className="rag-models" role="group" aria-label="Качество распознавания">
   {choices.map(([id,label,size])=><button type="button" key={id} className="rag-model-option" disabled={disabled} aria-pressed={quality===id} onClick={()=>void choose(id)}><span className="rag-model-copy"><strong>{label}</strong><small>{size}</small></span>{quality===id&&<span>✓</span>}</button>)}
  </div>
  <div className="voice-devices" role="group" aria-label="Процессор Whisper">
   {devices.map(id=><button key={id} type="button" disabled={disabled||!device} aria-pressed={device===id} onClick={()=>void changeDevice(id)}>{id.toUpperCase()}</button>)}
  </div>
  <p className="voice-device-info">{device==='ane'?'Звук обрабатывают ANE и CPU. Текст формирует CPU. Первая подготовка может занять до минуты.':device==='gpu'?'Ускорение через Metal. Дополнительная модель не нужна.':device==='cpu'?'Распознавание на центральном процессоре.':''}</p>
  {status==='installed'?<p role="status">Модель готова</p>:status&&<button className="rag-model-option voice-install" type="button" disabled={disabled} onClick={download}>
   {status==='downloading'?'Загрузка…':status==='encoder'&&quality?'Загрузить кодировщик ANE · '+encoderSize[quality]+' МБ':status==='corrupt'?'Переустановить модель':'Загрузить модель Whisper'}
  </button>}
  {status==='corrupt'&&<p role="alert">Файл модели повреждён. Переустановите его.</p>}
  {error&&<p role="alert">{error}</p>}
 </section>
}

async function capture(stream:MediaStream,onLevel:(level:number)=>void,onSilence:()=>void){
 const context=new AudioContext(),input=context.createMediaStreamSource(stream),processor=context.createScriptProcessor(4096,1,1),chunks:Float32Array[]=[];let length=0;
 const silence=createSilenceDetector(context.sampleRate);
 let lastLevel=0;
 processor.onaudioprocess=e=>{if(length>=context.sampleRate*60)return;const data=e.inputBuffer.getChannelData(0);const remaining=Math.max(0,Math.min(data.length,context.sampleRate*60-length));const chunk=data.slice(0,remaining);chunks.push(chunk);length+=remaining;const now=performance.now();if(now-lastLevel>=100){lastLevel=now;onLevel(signalLevel(data))}if(silence.feed(chunk))onSilence()};
 const mute=context.createGain();mute.gain.value=0;input.connect(processor);processor.connect(mute);mute.connect(context.destination);
 const close=()=>{processor.disconnect();input.disconnect();mute.disconnect();processor.onaudioprocess=null;void context.close()};
 let timer:ReturnType<typeof setTimeout>|undefined;
 try{if(context.state==='suspended')await Promise.race([context.resume(),new Promise<never>((_,reject)=>{timer=setTimeout(()=>reject(Error('Не удалось запустить запись звука')),5000)})]);if(context.state!=='running')throw Error('Не удалось начать запись звука');}catch(error){close();throw error}finally{if(timer)clearTimeout(timer)}
 return {cancel:close,async stop(){close();if(!length)throw Error('Микрофон не передал звук. Проверьте его в настройках macOS.');const source=new Float32Array(length);let offset=0;for(const chunk of chunks){source.set(chunk,offset);offset+=chunk.length}return encodeWav(source,context.sampleRate)}};
}

export function VoiceInput({onText,active=true}:{onText:(text:string)=>void;active?:boolean}){
 const [state,setState]=useState<'idle'|'starting'|'recording'|'thinking'|'missing'|'encoder'|'corrupt'|'downloading'>('idle'),[error,setError]=useState('');
 const [level,setLevel]=useState(0);
 const device=useRef<Device>('gpu'),quality=useRef<Quality>('small'),session=useRef<ReturnType<typeof createVoiceSession>|null>(null),generation=useRef(0),permission=useRef<string|null>(null),stopping=useRef(false);
 if(!session.current)session.current=createVoiceSession({getUserMedia:()=>requestMicrophone(permission),cancelPermission:async()=>{const id=permission.current;permission.current=null;if(id)await invoke('voice_microphone_prompt',{active:false,id})},capture:stream=>capture(stream,setLevel,()=>void stop()),prepare:id=>invoke('voice_prepare',{quality:quality.current,device:device.current,id}),transcribe:(wav,id)=>invoke('voice_transcribe',{quality:quality.current,device:device.current,id,wav:Array.from(wav)}),cancel:id=>invoke('voice_cancel',{id})});
 useEffect(()=>()=>{void session.current?.cancel()},[]);
 useEffect(()=>{if(!active){generation.current++;void session.current?.cancel();setState('idle')}},[active]);
 useEffect(()=>{if(state!=='recording')return;const timer=setTimeout(()=>void stop(),60000);return()=>clearTimeout(timer)},[state]);
 useEffect(()=>{if(state!=='recording'&&state!=='thinking')return;const cancelOnBlur=()=>void cancel();window.addEventListener('blur',cancelOnBlur);return()=>window.removeEventListener('blur',cancelOnBlur)},[state]);
 useEffect(()=>{if(state!=='starting'&&state!=='recording'&&state!=='thinking')return;const onVisibility=()=>{if(document.hidden)void cancel()};document.addEventListener('visibilitychange',onVisibility);return()=>document.removeEventListener('visibilitychange',onVisibility)},[state]);
 async function start(){const n=++generation.current;stopping.current=false;setError('');setLevel(0);setState('starting');try{const q=await selected();if(n!==generation.current)return;
  const status=await invoke('voice_model_status',{quality:q});
  if(n!==generation.current)return;
  quality.current=q;
  if(status==='downloading'){setState('idle');setError('Дождитесь загрузки модели.');return}
  if(status!=='installed'){setState(status==='corrupt'?'corrupt':'missing');return}
  const d=await selectedDevice();
  if(n!==generation.current)return;
  if(d==='ane'){
   const encoder=await invoke('voice_encoder_status',{quality:q});
   if(n!==generation.current)return;
   if(encoder==='downloading'){setState('idle');setError('Дождитесь загрузки кодировщика.');return}
   if(encoder!=='installed'){setState('encoder');return}
  }
  device.current=d;
  await session.current!.start();if(n===generation.current)setState('recording')}catch(e){if(n===generation.current){setState('idle');setError('Не удалось включить микрофон: '+String(e))}}}
 async function stop(){if(stopping.current)return;stopping.current=true;const n=generation.current;setState('thinking');try{const text=await session.current!.stop();if(n===generation.current){if(text)onText(text);else if(text==='')setError('Речь не распознана. Проверьте микрофон и попробуйте ещё раз.')}}catch(e){if(n===generation.current)setError('Не удалось распознать речь: '+String(e))}finally{if(n===generation.current)setState('idle')}}
 async function cancel(){generation.current++;await session.current!.cancel().catch(()=>{});setState('idle')}
 async function download(){
  const n=++generation.current;
  setState('downloading');setError('');
  try{await install(quality.current,state);if(n===generation.current)setState('idle')}
  catch(e){if(n===generation.current){setState(state);setError(String(e))}}
 }
 if(!/Mac/.test(navigator.platform))return null;
 return <span className="voice-control"><button type="button" title={state==='recording'?'Завершить запись':state==='thinking'||state==='starting'?'Отменить голосовой ввод':'Голосовой ввод'} aria-label={state==='recording'?'Завершить запись':state==='thinking'||state==='starting'?'Отменить голосовой ввод':'Голосовой ввод'} disabled={state==='downloading'} onClick={()=>void(state==='recording'?stop():state==='thinking'||state==='starting'?cancel():start())}>{state==='recording'?'■':state==='thinking'||state==='starting'?'×':<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" aria-hidden="true"><rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 11a7 7 0 0014 0M12 18v4m-4 0h8"/></svg>}</button>{state==='recording'&&<span className="voice-wave" role="status" aria-label="Идёт запись">{Array.from({length:48},(_,i)=><i key={i} style={{height:`${4+level*(8+i*7%13)}px`}}/>)}</span>}{(state==='starting'||state==='thinking')&&<span className="voice-feedback" role="status"><span className="voice-spinner" aria-hidden="true"/>{state==='starting'?'Подготовка микрофона…':'Распознаём речь…'}</span>}{(state==='missing'||state==='corrupt'||state==='encoder')&&<span className="voice-message">{state==='encoder'?'Кодировщик ANE · '+encoderSize[quality.current]+' МБ':(state==='corrupt'?'Повреждена модель ':'Нужна модель ')+choices.find(x=>x[0]===quality.current)?.[2]} <button type="button" onClick={()=>void download()}>{state==='corrupt'?'Переустановить':'Загрузить'}</button><button type="button" onClick={()=>setState('idle')}>×</button></span>}{state==='downloading'&&<span className="voice-message">Загрузка модели…</span>}{error&&<span className="voice-message" role="alert">{error}</span>}</span>
}
