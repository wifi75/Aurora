import { useCallback, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { getAutomation, putAutomation } from '../api/client';
import { useT } from '../i18n';
import { toast } from '../lib/toast';
import { openSettingsWindow } from '../lib/settingsWindow';
import { useStationView } from '../lib/phone';
import { autoQuickModeOf, withAutoQuickMode, type AutoQuickMode } from '../lib/autoQuickMode';
import { askConfirm } from './ConfirmHost';
import { PopupMenu } from './PopupMenu';
import '../styles/call-menu.css';

/**
 * Le Automazioni a portata di mano nella barra in alto (richiesta di ON7KEC): un clic le accende in modo reale o le spegne, senza aprire
 * le Impostazioni. Acceso = verde; in prova a vuoto = arancio. Se il modo reale non e' consentito (trasmissione chiusa) resta la prova a vuoto.
 * Tasto destro (solo sul PC, #200 Pere): «Rispondere ai CQ» o «Chiamare CQ», che commutano le stesse voci del riquadro del CQ, e la casella
 * «Anche a chi chiude (73 / RR73)» (#214, spenta di fabbrica).
 */
export function AutoSwitch() {
  const t = useT();
  const qc = useQueryClient();
  const phone = useStationView() === 'phone';
  const [menuAt, setMenuAt] = useState<{ x: number; y: number } | null>(null);
  const closeMenu = useCallback(() => setMenuAt(null), []);
  const auto = useQuery({ queryKey: ['automation'], queryFn: getAutomation, refetchInterval: 5000, retry: false });
  const a = auto.data;
  if (!a) return null;
  const live = a.enabled && a.mode === 'live';
  const dry = a.enabled && a.mode !== 'live';
  const toggle = async () => {
    // acceso: si spegne subito. Spento in prova a vuoto: la stessa domanda di sicurezza delle Impostazioni direttamente qui, «Si'» accende in
    // modo reale, altrimenti resta la prova a vuoto; data la conferma, i clic dopo accendono e spengono il modo reale senza domande
    // (richiesta di Luc ON7KEC: non passare dal menu). Senza trasmissione consentita resta la prova a vuoto.
    let change: Parameters<typeof putAutomation>[0] = { enabled: !a.enabled };
    if (!a.enabled && a.mode !== 'live' && a.live_allowed) {
      change = (await askConfirm(t('auto.liveNotice'))) ? { enabled: true, mode: 'live', accept_license_notice: true } : { enabled: true };
    }
    void putAutomation(change)
      .then((next) => qc.setQueryData(['automation'], next))
      .catch(() => {
        toast(t('autoSwitch.failed'), 'error');
        openSettingsWindow('automation');
      });
  };
  // la scelta rapida cambia solo le regole (le stesse chiavi delle Impostazioni): non accende ne' spegne le Automazioni
  const current = autoQuickModeOf(a.rules);
  const choose = (mode: AutoQuickMode) => {
    void getAutomation()
      .then((fresh) => putAutomation({ rules: withAutoQuickMode(fresh.rules, mode) }))
      .then((next) => qc.setQueryData(['automation'], next))
      .catch(() => toast(t('auto.rejected'), 'error'));
  };
  // «anche a chi chiude (73 / RR73)» (#214): una casella a parte, non cambia il modo scelto sopra
  const toggleClosings = () => {
    void getAutomation()
      .then((fresh) => putAutomation({ rules: { ...fresh.rules, reply_to_closings: !fresh.rules.reply_to_closings } }))
      .then((next) => qc.setQueryData(['automation'], next))
      .catch(() => toast(t('auto.rejected'), 'error'));
  };
  // solo il pulsante: sta in fondo alla barra di Ferma e Decodifica (RxControls)
  return (
    <>
      <button
        type="button"
        role="switch"
        aria-checked={a.enabled}
        aria-haspopup={phone ? undefined : 'menu'}
        className={`rx-seg-item auto-switch${live ? ' auto-switch--live' : dry ? ' auto-switch--dry' : ''}`}
        title={phone ? t('tip.autoSwitch') : `${t('tip.autoSwitch')}\n${t('tip.autoSwitch.menu')}`}
        onClick={() => void toggle()}
        onContextMenu={
          phone
            ? undefined
            : (e) => {
                e.preventDefault();
                setMenuAt({ x: e.clientX, y: e.clientY });
              }
        }
      >
        {live ? t('autoSwitch.live') : dry ? t('autoSwitch.dry') : t('autoSwitch.off')}
      </button>
      {phone ? null : <AutoQuickMenu at={menuAt} current={current} closings={a.rules.reply_to_closings} onChoose={choose} onToggleClosings={toggleClosings} onClose={closeMenu} />}
    </>
  );
}

function AutoQuickMenu({
  at,
  current,
  closings,
  onChoose,
  onToggleClosings,
  onClose,
}: {
  at: { x: number; y: number } | null;
  current: AutoQuickMode | null;
  closings: boolean;
  onChoose(m: AutoQuickMode): void;
  onToggleClosings(): void;
  onClose(): void;
}) {
  const t = useT();
  const item = (mode: AutoQuickMode, label: string) => (
    <button
      type="button"
      role="menuitemradio"
      aria-checked={current === mode}
      onClick={() => {
        onChoose(mode);
        onClose();
      }}
    >
      <span className="auto-quick-check" aria-hidden="true">{current === mode ? '✓' : ''}</span>
      {label}
    </button>
  );
  return (
    <PopupMenu at={at} onClose={onClose} className="call-menu" width={260} height={120} label={t('autoSwitch.menu')}>
      {item('reply', t('autoSwitch.reply'))}
      {item('cq', t('autoSwitch.cq'))}
      <hr />
      <button
        type="button"
        role="menuitemcheckbox"
        aria-checked={closings}
        title={t('tip.auto.replyToClosings')}
        onClick={() => {
          onToggleClosings();
          onClose();
        }}
      >
        <span className="auto-quick-check" aria-hidden="true">{closings ? '✓' : ''}</span>
        {t('autoSwitch.closings')}
      </button>
    </PopupMenu>
  );
}
