import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useRef, useState } from 'react';
import { getSstv, getSstvImageBlob, getSstvImages, postFrequency, sstvRx, sstvRxPage, sstvTune, type SstvImageEntry } from '../api/client';
import { FreqPicker } from '../components/FreqPicker';
import { REMOTE_HOST } from '../lib/phone';
import { useListenWhileOpen } from '../lib/listenWhileOpen';
import { gotoTextMode } from '../lib/digiGoto';
import { bandPlanRows } from '../lib/bandplan';
import { useBandFilter, visibleBands } from '../lib/bandFilter';
import { bandOf } from '../lib/format';
import { useStation } from '../state/station';
import { DetachedNote } from '../components/DetachedNote';
import { Composer, type IncomingImage } from '../components/sstv/Composer';
import { SstvLogCard } from '../components/sstv/LogCard';
import { History } from '../components/sstv/History';
import { ReceiveView } from '../components/sstv/ReceiveView';
import { SstvTuning } from '../components/sstv/SstvTuning';
import { DigitalTuning } from '../components/sstv/DigitalTuning';
import { DigitalRxStatus, familyOf } from '../components/sstv/Digital';
import { SstvMenu } from '../components/sstv/SstvMenu';
import { DetachButton } from '../components/DetachButton';
import { useT } from '../i18n';
import { useGroups } from '../lib/detached';
import { rememberSstvDial, retuneForSstv } from '../lib/modeRetune';
import { toast } from '../lib/toast';
import { onSstv, takeToneOnly } from '../lib/sstvBus';
import '../styles/sstv.css';

const TEXT_MODES: [string, string][] = [
  ['psk31', 'PSK31'],
  ['psk63', 'PSK63'],
  ['qpsk31', 'QPSK31'],
  ['throb', 'Throb'],
  ['mt63', 'MT63'],
  ['jtty', 'JTTY'],
  ['amtor', 'Amtor'],
  ['navtex', 'NAVTEX'],
  ['rtty', 'RTTY'],
  ['cw', 'CW'],
  ['olivia', 'Olivia'],
  ['contestia', 'Contestia'],
  ['ssb', 'SSB'],
  ['sstv', 'SSTV'],
  ['wefax', 'WEFAX'],
];

/** La pagina SSTV: menu laterale a sinistra; a destra ricezione o compositore, sotto le cronologie delle ricevute e delle trasmesse. */
export function SstvPage({ solo = false }: { solo?: boolean } = {}) {
  const t = useT();
  const groups = useGroups();
  const elsewhere = groups.some((g) => g.open && g.items.includes('sstv'));
  const client = useQueryClient();
  // entrando nella pagina SSTV la radio va sulla frequenza SSTV della banda in uso (piano IARU); non in una finestra a parte ne' dal telefono
  const wasElsewhere = useRef(false);
  useEffect(() => {
    if (solo || REMOTE_HOST || elsewhere || wasElsewhere.current) return;
    wasElsewhere.current = true;
    void retuneForSstv(client).catch(() => toast(t('mode.retuneFail', { mode: 'SSTV' }), 'error'));
  }, [solo, elsewhere, t, client]);
  // la frequenza SSTV su cui la radio sta (anche scelta a mano) si ricorda per la prossima volta che si apre la pagina (#242)
  const dial = useStation((s) => s.status?.dial_hz ?? 0);
  useEffect(() => {
    if (!REMOTE_HOST) rememberSstvDial(dial);
  }, [dial]);
  if (elsewhere && !solo) return <DetachedNote item="sstv" />;
  return <SstvBody solo={solo} />;
}

function SstvBody({ solo }: { solo: boolean }) {
  const t = useT();
  const client = useQueryClient();
  const snap = useQuery({ queryKey: ['sstv'], queryFn: getSstv, retry: false, refetchInterval: 1000 });
  const images = useQuery({ queryKey: ['sstv-images'], queryFn: getSstvImages, retry: false });
  const [view, setView] = useState<'rx' | 'tx'>('rx');
  // il modo analogico e i comandi di trasmissione stanno nel menu laterale: la vista attiva li disegna in questi tre posti
  const [modeSlot, setModeSlot] = useState<HTMLElement | null>(null);
  const [viewSlot, setViewSlot] = useState<HTMLElement | null>(null);
  const [txSlot, setTxSlot] = useState<HTMLElement | null>(null);
  const [editSlot, setEditSlot] = useState<HTMLElement | null>(null);
  const [incoming, setIncoming] = useState<IncomingImage | null>(null);
  const seq = useRef(0);

  const refresh = useCallback(() => void client.invalidateQueries({ queryKey: ['sstv'] }), [client]);
  const refreshImages = useCallback(() => void client.invalidateQueries({ queryKey: ['sstv-images'] }), [client]);

  // aprire la pagina accende l'ascolto; lasciandola (per esempio tornando all'FT8) si spegne, cosi' il motore non consuma in secondo piano,
  // salvo «Ascolto acceso all'avvio di Aurora»
  const keepListening = useRef(false);
  keepListening.current = snap.data?.settings.auto_receive === true;
  useListenWhileOpen(sstvRx, () => keepListening.current, refresh, sstvRxPage, true);

  // con la pagina aperta l'ascolto resta sempre acceso (non c'e' un interruttore), anche mentre compone (la ricezione vive
  // nel motore e continua in sottofondo). L'accensione mandata una volta sola all'apertura poteva perdersi: motore non ancora pronto
  // quando la finestra si apre gia' sulla pagina SSTV, oppure un'altra vista (finestra staccata, telefono) che lasciando la pagina spegne
  // l'ascolto. Allora l'ascolto restava spento fino alla visita successiva: ora, se lo stato dice spento, si riaccende.
  const wantListen = useRef(true);
  const lastStart = useRef(0);
  const listening = snap.data?.rx.listening;
  const txState = snap.data?.tx.state;
  useEffect(() => {
    if (listening !== false || !wantListen.current || txState === 'sending') return;
    if (Date.now() - lastStart.current < 2500) return;
    lastStart.current = Date.now();
    void sstvRx('start').then(refresh, refresh);
  }, [listening, txState, refresh]);
  const onListen = useCallback((on: boolean) => {
    wantListen.current = on;
    if (on) {
      lastStart.current = Date.now();
    }
  }, []);

  // a fine trasmissione la cronologia delle trasmesse si aggiorna
  useEffect(
    () =>
      onSstv((ev) => {
        if (ev.kind === 'tx') {
          refresh();
          if (ev.state === 'sending' || ev.state === 'done') refreshImages();
          // finita la trasmissione (anche fermata o in errore) si torna subito alla ricezione, che non si e' mai fermata;
          // dopo il solo tono del ripetitore si resta in trasmissione: l'immagine parte subito dopo (#235)
          if (ev.state === 'done' || ev.state === 'aborted' || ev.state === 'error') {
            if (!takeToneOnly()) setView('rx');
            wantListen.current = true;
            void sstvRx('start').then(refresh, refresh);
          }
        }
      }),
    [refresh, refreshImages],
  );

  const reuse = (entry: SstvImageEntry) => {
    void getSstvImageBlob(entry.id).then((blob) => {
      seq.current += 1;
      setIncoming({ blob, call: entry.direction === 'tx' ? null : entry.call ?? null, seq: seq.current });
      setView('tx');
    });
  };

  // «Rispondi con la sua foto»: la foto ricevuta va nel compositore come riquadro sopra l'immagine da trasmettere
  const replyWithPicture = (entry: SstvImageEntry) => {
    void getSstvImageBlob(entry.id).then((blob) => {
      seq.current += 1;
      setIncoming({ blob, call: entry.call ?? null, seq: seq.current, asPicture: true });
      setView('tx');
    });
  };
  // l'ultima immagine ricevuta (non trasmessa) per «+ Foto ricevuta» nel compositore
  const imageList = images.data;
  const lastReceived = useCallback(async () => {
    const last = (imageList ?? []).filter((i) => i.direction !== 'tx').sort((a, b) => b.time_ms - a.time_ms)[0];
    return last ? getSstvImageBlob(last.id).catch(() => null) : null;
  }, [imageList]);

  // l'immagine ricevuta trascinata dalla cronologia sul compositore
  const loadReceived = useCallback((id: string) => getSstvImageBlob(id).catch(() => null), []);

  const data = snap.data;
  const rx = data?.rx;
  const sending = data?.tx.state === 'sending';
  const dialHz = useStation((x) => x.status?.dial_hz ?? 0);
  // solo le bande accese nelle Impostazioni (piu' quella in uso), come nella barra dell'FT8
  const chosenBands = useBandFilter((x) => x.bands);
  // una frequenza nuova della radio riporta a 0 la correzione di sintonia a mano: il segnale nuovo si guarda da capo
  const lastDial = useRef(0);
  const tuneHz = rx?.tune_hz ?? 0;
  useEffect(() => {
    const before = lastDial.current;
    lastDial.current = dialHz;
    if (before > 0 && dialHz > 0 && before !== dialHz && tuneHz !== 0) void sstvTune(0).then(refresh, refresh);
  }, [dialHz, tuneHz, refresh]);
  const freqPicker = (
    <FreqPicker
      bands={visibleBands(chosenBands, dialHz > 0 ? bandOf(dialHz) : null)}
      dialHz={dialHz}
      mode="SSTV"
      khz
      rows={data && familyOf(data) === 'digital' ? bandPlanRows('DSSTV').map((r) => ({ ...r, mode: 'SSTV' })) : bandPlanRows('SSTV')}
      locked={sending}
      onPick={(hz) => void postFrequency(hz).catch(() => undefined)}
    />
  );

  // la striscia di sintonia: in Ricevi sotto l'immagine, in Trasmetti sotto l'anteprima (stessa disposizione, #189)
  const tuningFor = () =>
    !data ? null : familyOf(data) === 'digital' ? (data.digital_rx_available ? <DigitalTuning snap={data} /> : null) : rx ? <SstvTuning rx={rx} onChanged={refresh} /> : null;

  const top = (
    <>
        <select
          className="sstv-modesel"
          value="sstv"
          aria-label={t('digi.menu.mode')}
          onChange={(e) => {
            if (e.target.value === 'wefax') window.location.hash = '#/wefax';
            else void gotoTextMode(e.target.value as Parameters<typeof gotoTextMode>[0]);
          }}
        >
          {TEXT_MODES.map(([id, label]) => (
            <option key={id} value={id}>
              {label}
            </option>
          ))}
        </select>
      {solo ? null : <DetachButton item="sstv" />}
    </>
  );

  // finestra larga: il blocco menu + contenuto sta al centro. Il contenuto si centra da se' (justify-content), il menu segue con --sstv-shift:
  // meta' dello spazio che il contenuto (immagine 4:3 + colonna destra da 400 px) lascia libero nel riquadro principale. Le misure interne non cambiano.
  const layoutRef = useRef<HTMLDivElement | null>(null);
  const loaded = Boolean(data);
  useEffect(() => {
    const layout = layoutRef.current;
    const main = layout?.querySelector<HTMLElement>('.sstv-main');
    if (!layout || !main || typeof ResizeObserver === 'undefined') return;
    const update = () => {
      const wide = window.matchMedia('(min-width: 1180px) and (min-height: 640px)').matches;
      if (solo || !wide) {
        layout.style.removeProperty('--sstv-shift');
        return;
      }
      const rem = parseFloat(getComputedStyle(main).fontSize) || 16;
      const gap = 0.8 * rem;
      const w = main.clientWidth;
      const h = main.clientHeight;
      const imgW = Math.max(12 * rem, Math.min(w - 400 - gap, ((h - 8.5 * rem) * 4) / 3));
      const free = Math.max(0, w - imgW - 400 - gap);
      layout.style.setProperty('--sstv-shift', `${Math.round(free / 2)}px`);
    };
    update();
    const ro = new ResizeObserver(update);
    ro.observe(main);
    return () => ro.disconnect();
  }, [solo, loaded]);

  return (
    <div className={`sstv-page${solo ? ' sstv-page--solo' : ''}`}>
      <h1 className="sstv-title-sr">{t('sstv.title')}</h1>

      {snap.isError ? <p className="notice">{t('set.loadError')}</p> : null}
      <div className="sstv-layout" ref={layoutRef}>
        <SstvMenu snap={data} view={view} onView={setView} onChanged={refresh} sending={sending} freq={freqPicker} setModeSlot={setModeSlot} setViewSlot={setViewSlot} setTxSlot={setTxSlot} setEditSlot={setEditSlot} top={top} />
        {data ? (
          <div className="sstv-body">
            <div className="sstv-main">
              <div hidden={view !== 'rx'}>
                {/* sotto il visore il riquadro di sintonia, largo quanto la scheda; a destra della scheda del modo il log del QSO */}
                <ReceiveView
                  snap={data}
                  onChanged={refresh}
                  onSaved={refreshImages}
                  onListen={onListen}
                  modeSlot={view === 'rx' ? modeSlot : null}
                  viewSlot={view === 'rx' ? viewSlot : null}
                  tuning={tuningFor()}
                  digitalStatus={familyOf(data) === 'digital' ? <DigitalRxStatus snap={data} onChanged={refresh} /> : null}
                  log={<SstvLogCard dialHz={dialHz} />}
                />
              </div>
              {/* il compositore resta montato: il lavoro non si perde passando a Ricevi */}
              <div hidden={view !== 'tx'}>
                <Composer barSlots={{ mode: modeSlot, tx: txSlot, edit: editSlot }} barActive={view === 'tx'} tuning={tuningFor()} snap={data} incoming={incoming} onChanged={refresh} lastReceived={lastReceived} loadReceived={loadReceived} />
              </div>
            </div>
            {/* le immagini ricevute e trasmesse stanno sotto: tutto resta in una pagina; le impostazioni sono nel menu laterale (rotella) */}
            <aside className="sstv-side-col">
              <History images={images.data ?? []} modes={data.modes} onChanged={refreshImages} onReuse={reuse} onReplyPicture={replyWithPicture} />
            </aside>
          </div>
        ) : null}
      </div>
    </div>
  );
}
