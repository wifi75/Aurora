import { useEffect } from 'react';
import { useStation } from '../state/station';
import { playAlert } from '../lib/voice';
import { ringState, soundFor } from '../lib/soundAssign';

/**
 * Il suono «QSO a log» (Impostazioni › Suoni; di fabbrica la fanfara, «Nessun suono» lo spegne). Sta nella finestra principale,
 * sempre montato: prima suonava dal pannello del log e taceva con il pannello chiuso, con la Mappa DX al suo posto o staccato (#209, #210).
 */
export function QsoLoggedSound() {
  const lastLogged = useStation((st) => st.justLogged[0]);
  useEffect(() => {
    if (!lastLogged || Date.now() - lastLogged.at > 5000) return;
    const st = ringState(false);
    const id = soundFor('qso_logged', st);
    if (!id) {
      console.info(`[suoni] QSO registrato (${lastLogged.call}): nessun suono assegnato`);
      return;
    }
    playAlert(id, st.volume, { event: 'qso_logged', call: lastLogged.call });
  }, [lastLogged]);
  return null;
}
