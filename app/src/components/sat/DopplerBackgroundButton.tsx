import { useT } from '../../i18n';
import '../../styles/sat-bg.css';

/**
 * Tasto con LED «Doppler in secondo piano» (#165), spento di fabbrica: LED acceso con l'opzione accesa, lampeggiante quando il Doppler sta
 * davvero muovendo la radio e continuera' anche fuori dalla pagina dei satelliti.
 */
export function DopplerBackgroundButton({ on, moving, onToggle }: { on: boolean; moving: boolean; onToggle: (on: boolean) => void }) {
  const t = useT();
  const led = !on ? '' : moving ? ' sat-bg-btn-led--moving' : ' sat-bg-btn-led--on';
  return (
    <div className="sat-bg-row">
      <button type="button" className={`sat-bg-btn${on ? ' sat-bg-btn--on' : ''}`} aria-pressed={on} title={t('sat.ctl.bgTip')} onClick={() => onToggle(!on)}>
        <span className={`sat-bg-btn-led${led}`} aria-hidden="true" data-testid="sat-bg-btn-led" />
        {t('sat.ctl.bg')}
      </button>
      {on && moving ? (
        <span className="sat-bg-note" role="status">
          {t('sat.ctl.bgActive')}
        </span>
      ) : null}
    </div>
  );
}
