import type { DigiSettings } from '../api/client';
import { onDigi } from './digiBus';
import { pcPowerful } from './themeEffects';

/** Il risparmio energia di BIGScan: automatico (di base), acceso, spento. */
export type PowerSave = 'auto' | 'on' | 'off';
/** Lo stato mandato dal motore (evento `band_power`): come sempre, ridotto (impostazione o PC debole), ridotto dalla guardia. */
export type PowerState = 'normal' | 'reduced' | 'guard';

/**
 * Il giudizio sul PC da mandare al motore: solo in automatico e solo dalla pagina aperta sul PC di Aurora (un telefono o un altro PC in
 * rete descriverebbero se stessi). `null` se non c'e' niente da cambiare.
 */
export function weakPcPatch(s: Pick<DigiSettings, 'power_save' | 'power_save_weak_pc'>, remote: boolean, powerful: boolean = pcPowerful()): Partial<DigiSettings> | null {
  if (remote || (s.power_save ?? 'auto') !== 'auto') return null;
  const weak = !powerful;
  return (s.power_save_weak_pc ?? false) === weak ? null : { power_save_weak_pc: weak };
}

let state: PowerState = 'normal';
const listeners = new Set<() => void>();

onDigi((ev) => {
  if (ev.kind !== 'band_power') return;
  const next: PowerState = ev.state === 'reduced' || ev.state === 'guard' ? ev.state : 'normal';
  if (next === state) return;
  state = next;
  for (const l of listeners) l();
});

export function getPowerState(): PowerState {
  return state;
}

export function onPowerState(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
