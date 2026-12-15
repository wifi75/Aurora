import { describe, expect, it } from 'vitest';
import type { AutomationRules } from '../api/automation';
import { autoQuickModeOf, withAutoQuickMode } from './autoQuickMode';

const base = { auto_cq_after_min: 0, reply_while_calling_cq: false, max_replies: 7 } as unknown as AutomationRules;

describe('scelta rapida del tasto Auto', () => {
  it('di fabbrica (CQ da solo spento, solo chi risponde a me) non e nessuno dei due modi', () => {
    expect(autoQuickModeOf(base)).toBeNull();
  });
  it('Rispondere ai CQ spegne il CQ da solo e accende la risposta agli altri CQ', () => {
    const r = withAutoQuickMode({ ...base, auto_cq_after_min: 9 }, 'reply');
    expect(r.auto_cq_after_min).toBe(0);
    expect(r.reply_while_calling_cq).toBe(true);
    expect(autoQuickModeOf(r)).toBe('reply');
  });
  it('Chiamare CQ tiene i minuti scelti, 5 se era spento, e risponde solo a chi risponde', () => {
    expect(withAutoQuickMode(base, 'cq').auto_cq_after_min).toBe(5);
    const r = withAutoQuickMode({ ...base, auto_cq_after_min: 12, reply_while_calling_cq: true }, 'cq');
    expect(r.auto_cq_after_min).toBe(12);
    expect(r.reply_while_calling_cq).toBe(false);
    expect(autoQuickModeOf(r)).toBe('cq');
  });
  it('le altre regole non cambiano', () => {
    expect((withAutoQuickMode(base, 'cq') as unknown as { max_replies: number }).max_replies).toBe(7);
  });
});
