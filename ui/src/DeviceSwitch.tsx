import React from 'react';
import './device-switch.css';

type Processor = 'cpu' | 'gpu' | 'metal' | 'ane';
type Props<T extends Processor> = {
  label: string;
  devices: readonly T[];
  selected: T | null;
  disabled?: boolean;
  onSelect: (device: T) => void;
};

export function DeviceSwitch<T extends Processor>({label, devices, selected, disabled, onSelect}: Props<T>) {
  return <div className="device-switch" role="group" aria-label={label}>
    {devices.map(id => <button key={id} type="button" disabled={disabled}
      aria-pressed={selected === id} onClick={() => onSelect(id)}>
      {id === 'metal' ? 'GPU' : id.toUpperCase()}
    </button>)}
  </div>;
}
