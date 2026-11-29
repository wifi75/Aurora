import { describe, expect, it } from 'vitest';
import { runMacro, type MacroContext } from './macroLang';
import { planMacro } from './macroPlan';

const ctx: MacroContext = {
  mycall: 'iu3abc',
  myname: 'Gianni',
  myqth: 'Verona',
  mywwloc: 'io91wm',
  call: 'dl1xyz',
  name: 'Hans',
  qth: 'Berlin',
  wwloc: 'jo62',
  rstr: '579',
  rsts: '599',
  notes: '',
  nrr: '012',
  nrs: '007',
  startTime: null,
  now: new Date(Date.UTC(2026, 10, 14, 14, 5)),
  dialHz: 14_070_000,
  band: '20m',
  modeName: 'RTTY',
  qsoNumber: 7,
};

const plan = (script: string, sending = false) => planMacro(runMacro(script, ctx).steps, sending);

describe('<ESCAPE> ferma la macro nel punto in cui compare', () => {
  it('il resto della macro non si esegue e il <TX> finale non parte', () => {
    const p = plan('CQ <ESCAPE><TX>DE <MYCALL><RX>');
    expect(p.escaped).toBe(true);
    expect(p.tx).toBe('none');
    expect(p.rxAfter).toBe(false);
    expect(p.text).toBe('CQ');
    expect(p.after).toBe('');
  });

  it('i comandi dopo <ESCAPE> non si eseguono, quelli prima si', () => {
    const p = plan('<FIXSTARTTIME><ESCAPE><SAVEQSO>');
    expect(p.actions.map((a) => a.type)).toEqual(['fixStartTime', 'cmd']);
    expect(p.actions[1]).toMatchObject({ type: 'cmd', tag: 'ESCAPE' });
  });

  it('anche in trasmissione: nessuna ripartenza dopo <ESCAPE>', () => {
    const p = plan('<ESCAPE><TXTOGGLE>', true);
    expect(p.escaped).toBe(true);
    expect(p.tx).toBe('none');
  });

  it('senza <ESCAPE> il piano non e\' fermato', () => {
    expect(plan('<TX>CQ').escaped).toBe(false);
  });
});

describe('<CLEARNRR> svuota il numero ricevuto e fissa l\'ora d\'inizio', () => {
  it('numero vuoto e ora d\'inizio adesso', () => {
    const r = runMacro('<CLEARNRR>', ctx);
    expect(r.actions).toEqual([{ type: 'setField', field: 'nrr', value: '' }, { type: 'fixStartTime' }]);
  });
});

describe('<PTTON>, <PTTOFF>: solo il PTT, non finiscono nel testo', () => {
  it('sono comandi PTT', () => {
    const r = runMacro('<PTTON><PTTOFF>', ctx);
    expect(r.text).toBe('');
    expect(r.actions).toEqual([{ type: 'cmd', tag: 'PTT', arg: 'ON' }, { type: 'cmd', tag: 'PTT', arg: 'OFF' }]);
  });
});

describe('<WPM:RX>: la velocita\' di trasmissione uguale a quella ricevuta', () => {
  it('e\' un comando, non testo', () => {
    const r = runMacro('<WPM:RX>CQ', ctx);
    expect(r.text).toBe('CQ');
    expect(r.actions).toEqual([{ type: 'cmd', tag: 'WPM', arg: 'RX' }]);
  });
});
