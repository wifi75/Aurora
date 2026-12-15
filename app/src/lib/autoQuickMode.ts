import type { AutomationRules } from '../api/automation';

/**
 * La scelta rapida del tasto Auto (#200, Pere): due modi che commutano soltanto le voci gia' presenti nel riquadro del CQ delle
 * Automazioni, senza stato nuovo.
 * - «Rispondere ai CQ»: Aurora non chiama CQ da sola (`auto_cq_after_min` 0) e risponde ai CQ interessanti anche mentre si chiama CQ
 *   (`reply_while_calling_cq` acceso).
 * - «Chiamare CQ»: Aurora chiama CQ da sola quando non c'e' nessun CQ a cui rispondere (i minuti gia' scelti, 5 se era spento) e, mentre
 *   chiama, risponde solo a chi risponde a lei (`reply_while_calling_cq` spento, come WSJT-X).
 */
export type AutoQuickMode = 'reply' | 'cq';

/** Il modo che corrisponde alle regole attuali, o null se le due voci sono miste (nessuna spunta nel menu). */
export function autoQuickModeOf(rules: Pick<AutomationRules, 'auto_cq_after_min' | 'reply_while_calling_cq'>): AutoQuickMode | null {
  const calls = rules.auto_cq_after_min > 0;
  if (!calls && rules.reply_while_calling_cq) return 'reply';
  if (calls && !rules.reply_while_calling_cq) return 'cq';
  return null;
}

/** Le regole con il modo scelto: cambiano solo le due voci, tutto il resto resta com'e'. */
export function withAutoQuickMode(rules: AutomationRules, mode: AutoQuickMode): AutomationRules {
  if (mode === 'reply') return { ...rules, auto_cq_after_min: 0, reply_while_calling_cq: true };
  return { ...rules, auto_cq_after_min: rules.auto_cq_after_min > 0 ? rules.auto_cq_after_min : 5, reply_while_calling_cq: false };
}
