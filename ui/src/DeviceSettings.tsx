import React from 'react';
import {DeviceSwitch} from './DeviceSwitch';
import {availableDevices, type Device} from './deviceOptions';
export type {Device} from './deviceOptions';
export type DeviceChoice = {device:Device; active_device:Device|null; restart_required:boolean; message:string};
export type DeviceStatus = {embedding:DeviceChoice;llm:DeviceChoice;startup_complete:boolean;restart_only:boolean;available_devices?:string[];ane_available?:boolean};

type Props = {
  which: 'embedding' | 'llm';
  status: DeviceStatus | null;
  embedding: Device;
  llm: Device;
  onChange: (which: 'embedding' | 'llm', device: Device) => void;
};
const names = {cpu:'CPU', metal:'GPU', ane:'ANE'};

export function DeviceSettings({status,embedding,llm,onChange,which}:Props) {
  if (!status) return <p role="status">Проверяем доступные устройства…</p>;
  const choice = status[which];
  const selected = which === 'embedding' ? embedding : llm;
  const label = which === 'embedding' ? 'Поиск по смыслу' : 'Модель ответа';
  const devices = availableDevices(status.available_devices);
  if (which === 'embedding' && status.ane_available) devices.push('ane');
  const current = choice.active_device
    ? choice.active_device === selected
      ? 'Сейчас работает '+names[choice.active_device]
      : 'Сейчас работает '+names[choice.active_device]+'. Выбрано '+names[selected]+'.'
    : choice.message || (status.startup_complete ? 'Модель не загружена' : 'Подготовка модели');
  return <div className="device-settings-group">
    <DeviceSwitch label={'Устройство: '+label} devices={devices} selected={selected}
      onSelect={device=>onChange(which,device)}/>
    {selected==='ane'&&<p>ANE использует BF16 только для текста. Для поиска по изображениям выберите GPU или CPU. Первая подготовка может занять несколько минут.</p>}
    <p role="status">{current}</p>
    {choice.active_device&&choice.message&&<p>{choice.message}</p>}
  </div>;
}
