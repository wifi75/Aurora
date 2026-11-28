import { describe, expect, it } from 'vitest';
import { weakPcPatch } from './powerSave';
import { pcPowerful } from './themeEffects';

describe('risparmio energia', () => {
  it('in automatico manda il giudizio del PC solo quando cambia', () => {
    expect(weakPcPatch({ power_save: 'auto', power_save_weak_pc: false }, false, false)).toEqual({ power_save_weak_pc: true });
    expect(weakPcPatch({ power_save: 'auto', power_save_weak_pc: true }, false, true)).toEqual({ power_save_weak_pc: false });
    expect(weakPcPatch({ power_save: 'auto', power_save_weak_pc: true }, false, false)).toBeNull();
    // senza impostazione salvata vale automatico
    expect(weakPcPatch({}, false, false)).toEqual({ power_save_weak_pc: true });
  });

  it('acceso, spento o da telefono non manda niente', () => {
    expect(weakPcPatch({ power_save: 'off', power_save_weak_pc: false }, false, false)).toBeNull();
    expect(weakPcPatch({ power_save: 'on', power_save_weak_pc: false }, false, false)).toBeNull();
    expect(weakPcPatch({ power_save: 'auto', power_save_weak_pc: false }, true, false)).toBeNull();
  });

  it('la potenza del PC e quella degli effetti del tema sono la stessa regola', () => {
    expect(pcPowerful({ hardwareConcurrency: 4, deviceMemory: 8 })).toBe(false);
    expect(pcPowerful({ hardwareConcurrency: 8, deviceMemory: 2 })).toBe(false);
    expect(pcPowerful({ hardwareConcurrency: 8, deviceMemory: 8 })).toBe(true);
    expect(pcPowerful({ hardwareConcurrency: 6 })).toBe(true);
  });
});
