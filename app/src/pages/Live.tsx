import { followReplyRequests } from '../lorenzo/model';
import type { DecodedMessage } from '../api/schemas';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { FreqPicker } from '../components/FreqPicker';
import { getContest } from '../api/contest';
import { ApiError, getAutomation, getCat, getLog4om, getControls, getOnline, getStationInfo, postBand, postBandHopNext, postControl, postFrequency, postMode, postQueueReply, postReply, postRxFrequency, postTxFrequency } from '../api/client';
import { ClusterHeadTools, ClusterPanel } from '../components/ClusterPanel';
import { useClusterOptions } from '../lib/clusterOptions';
import { CqStrip } from '../components/CqStrip';
import { DecodeList, gridOfSender } from '../components/DecodeList';
import { ActivityTagPills } from '../components/ActivityTagPills';
import { distanceKm, gridCenter } from '../lib/geo';
import { isCallToMe } from '../lib/mycall';
import { bandRowsWithRxWindow } from '../lib/bandActivity';
import { TxAlertBar } from '../components/TxAlertBar';
import { DiagnosisBar } from '../components/DiagnosisBar';
import { GridBoard, type Cell } from '../components/GridBoard';
import { fitsRx, placeRx, splitRx, validRx } from '../lib/rxPlacement';
import { DetachButton } from '../components/DetachButton';
import { detachedItems, useGroups } from '../lib/detached';
import { boardSaveTarget, useBoard, type BoardId } from '../lib/boardLayout';
import { BandsOpen } from '../components/BandsOpen';
import type { ItemId } from '../lib/detached';
import { useEditLayout } from '../lib/bottomLayout';
import { FrequencyMarkers } from '../components/FrequencyMarkers';
import { HorizontalWaterfallScale } from '../components/HorizontalWaterfallScale';
import { FrequencyRuler } from '../components/FrequencyRuler';
import { Log4omPanel, LogHeader } from '../components/Log4omPanel';
import { PotaActivatorPanel } from '../components/PotaActivatorPanel';
import { ModeSwitch, q65Parts } from '../components/ModeSwitch';
import { useModeGroup } from '../components/ModeNav';
import { MoonCard } from '../components/sat/MoonCard';
import { retuneForMode } from '../lib/modeRetune';
import { Q65Extras } from '../components/Q65Extras';
import { Jt65Extras } from '../components/Jt65Extras';
import { MskExtras } from '../components/MskExtras';
import { WsprExtras, isBeaconMode } from '../components/WsprExtras';
import { PhoneTabs } from '../components/PhoneTabs';
import { RadioDisplayHeader } from '../components/radio-display/RadioDisplayHeader';
import { TxCommands } from '../components/TxCommands';
import { RxControls } from '../components/RxControls';
import { askCallUnseen } from '../components/CallUnseenDialog';
import { needsCallConfirm } from '../lib/seenStation';
import { NewDxAlert } from '../components/NewDxAlert';
import { QsoLoggedSound } from '../components/QsoLoggedSound';
import { StatusBar } from '../components/StatusBar';
import { SpotMarkers } from '../components/SpotMarkers';
import { StopButton } from '../components/StopButton';
import { DxpedPanel } from '../components/DxpedPanel';
import { foxCalls, foxSender } from '../lib/fox';
import { usePrefs } from '../lib/prefs';
import { senderOf } from '../lib/wishlist';
import { TxPanel } from '../components/TxPanel';
import { DxccCard } from '../components/DxccCard';
import { subjectBand, subjectMode } from '../lib/dxccCard';
import { Waterfall } from '../components/Waterfall';
import { WaterfallToolbar } from '../components/WaterfallToolbar';
import { useT } from '../i18n';
import { applyActivityFilters, applyFilters, beaconFilters, callOf, hasActiveFilters, listFilters, useFilterPause, useFilters } from '../lib/filters';
import { useAlertPrefs } from '../lib/alerts';
import { pickSoundEvent, ringState, soundFor } from '../lib/soundAssign';
import { markSpecial, pickSpecialCq, specialYieldsTo } from '../lib/specialCqSound';
import { useSpecialCq } from '../lib/specialCqPrefs';
import { armAudio } from '../lib/soundBank';
import { playAlert } from '../lib/voice';
import { silencedByLorenzo } from '../lorenzo/mute';
import { loadWorkedStates, prefetchUsStations, stateTag, useUsStates } from '../lib/usStates';
import { useBandFilter, visibleBands } from '../lib/bandFilter';
import { bandOf } from '../lib/format';
import { filterWindowHz, rxWindowHz, signalBandwidthHz, signalStartOffsetHz } from '../lib/markers';
import { useLayout, type PanelId } from '../lib/layout';
import { replyErrorMessage } from '../lib/replyError';
import { usePhone, useStationView } from '../lib/phone';
import { PhoneLive } from './PhoneLive';
import { DxMapPage } from './DxMapPage';
import { useRadioDisplay } from '../lib/radioDisplay';
import { registerSpectrum, spanFromPassband, useSpectrumSpan, visibleRange } from '../lib/spectrumFeed';
import { useWfHorizontal, useWfPrefs } from '../lib/wfPrefs';
import { browserStorage } from '../lib/theme';
import { applyCqPrefs, useCqPrefs } from '../lib/cqPrefs';
import { useStation, useStatusPick } from '../state/station';
import { toast, useToasts } from '../lib/toast';
import { txAudioEdgeHz, txAudioWarning } from '../lib/txAudio';
import { stickyRxWindowRows } from '../lib/rxWindowRows';
import { useNotifyView } from '../lib/notifyView';
import { afterMark, markNow, NO_MARK, type ClearMark } from '../lib/windowClear';


/** Le decodifiche con i nostri Tx in mezzo, in ordine d'orario (le piu' recenti per prime), come nel vecchio programma. */
function withOwnTx(shown: DecodedMessage[], txLog: DecodedMessage[]): DecodedMessage[] {
  return txLog.length === 0 ? shown : [...txLog, ...shown].sort((a, b) => b.time_ms - a.time_ms);
}

const LOG_TAB_KEY = 'aurora-log-linguetta';
/** Ordine e larghezze delle colonne della Finestra RX (titoli che si trascinano, come nel DX Cluster). */
const RXW_COLS_KEY = 'aurora.rxw.cols';
/** Ordine e larghezze delle colonne di Attivita' di banda, con la sua chiave. */
const BAND_COLS_KEY = 'aurora.band.cols';

const RX_ON_KEY = 'aurora-finestra-rx';
/** La scheda Luna nella pagina dei modi VHF/EME (spenta di fabbrica). */
const MOON_ON_KEY = 'aurora.eme.moonCard';

export function Live({ soloPanel }: { soloPanel?: PanelId } = {}) {
  const t = useT();
  const EDIT_LAYOUT = useEditLayout((s) => s.on);
  const notifyView = useNotifyView((s) => s.view);
  // pannello Log a linguette «Log | Mappa»: la scelta si ricorda; con «Log» la mappa non esiste proprio (niente timer, niente disegno)
  // la finestra RX sta sempre in alto, sotto il log o la mappa; accesa di fabbrica come «Rx Frequency» di WSJT-X (segnalazione #42): si spegne
  // dal pulsante RX e la scelta si ricorda
  const [rxOn, setRxOnState] = useState<boolean>(() => {
    try {
      return browserStorage()?.getItem(RX_ON_KEY) !== '0';
    } catch {
      return true;
    }
  });
  const setRxOn = (on: boolean) => {
    setRxOnState(on);
    try {
      browserStorage()?.setItem(RX_ON_KEY, on ? '1' : '0');
    } catch {
      // senza archivio vale fino alla chiusura
    }
  };
  // la scheda Luna accanto alla coda, solo nel gruppo VHF/EME: spenta di fabbrica, si accende dal pulsante «Luna» della coda e si ricorda
  const [moonOn, setMoonOnState] = useState<boolean>(() => {
    try {
      return browserStorage()?.getItem(MOON_ON_KEY) === '1';
    } catch {
      return false;
    }
  });
  const setMoonOn = (on: boolean) => {
    setMoonOnState(on);
    try {
      browserStorage()?.setItem(MOON_ON_KEY, on ? '1' : '0');
    } catch {
      // senza archivio vale fino alla chiusura
    }
  };
  const [logTab, setLogTabState] = useState<'log' | 'map'>(() => {
    try {
      return browserStorage()?.getItem(LOG_TAB_KEY) === 'map' ? 'map' : 'log';
    } catch {
      return 'log';
    }
  });
  const setLogTab = (tab: 'log' | 'map') => {
    setLogTabState(tab);
    try {
      browserStorage()?.setItem(LOG_TAB_KEY, tab);
    } catch {
      // senza archivio vale fino alla chiusura
    }
  };
  // un QSO appena a log, con la Mappa aperta (log esterno o log interno di Aurora): si passa un attimo al Log per vedere la riga che
  // lampeggia, poi (finita l'animazione, piu' 4 secondi) si torna alla Mappa. Non cambia la scelta ricordata.
  const external = useQuery({ queryKey: ['log4om-c'], queryFn: () => getLog4om(1), refetchInterval: 60_000, retry: false }).isSuccess;
  const lastLogged = useStation((st) => st.justLogged[0]);
  useEffect(() => {
    if (!lastLogged || Date.now() - lastLogged.at > 5000 || logTab !== 'map') return;
    setLogTabState('log');
    const back = window.setTimeout(() => setLogTabState('map'), 6600 + 4000);
    return () => window.clearTimeout(back);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lastLogged, external]);
  const phone = usePhone();
  // le opzioni del DX Cluster (rotella): le stesse della pagina PSK · RTTY · CW
  const [clusterOptions, setClusterOptions] = useClusterOptions();
  const view = useStationView();
  const status = useStatusPick(['de_call', 'de_grid', 'dial_hz', 'dx_call', 'dx_grid', 'mode', 'own_continent', 'rx_df', 'transmitting', 'tx_df', 'tx_enabled', 'decode_paused_no_radio']);
  // all'inizio di ogni trasmissione con la frequenza Tx fuori da 200-2700 Hz un avviso rosso: molte radio li' tagliano la potenza
  const transmittingNow = status?.transmitting ?? false;
  useEffect(() => {
    const warn = txAudioWarning(status?.tx_df, status?.mode);
    if (transmittingNow && warn) toast(t(warn === 'high' ? 'tx.audioHigh' : 'tx.audioLow', { hz: status?.tx_df ?? 0, edge: txAudioEdgeHz(status?.tx_df, status?.mode, warn) }), 'error');
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [transmittingNow]);
  const decodes = useStation((s) => s.decodes);
  const txLog = useStation((s) => s.txLog);
  const connection = useStation((s) => s.connection);
  // «Pulisci» di Attivita' di banda e della Finestra RX: ognuna ricorda da sola fin dove e' stata pulita (Cancella svuota tutto e azzera i segni)
  const [bandMark, setBandMark] = useState<ClearMark>(NO_MARK);
  const [rxMark, setRxMark] = useState<ClearMark>(NO_MARK);
  // le righe gia' entrate nella Finestra RX restano anche se la barretta Rx si sposta, come in WSJT-X (#173)
  const rxKept = useRef<Set<number>>(new Set());
  if (decodes.length === 0) rxKept.current.clear();
  useEffect(() => {
    if (decodes.length === 0 && txLog.length === 0) {
      setBandMark(NO_MARK);
      setRxMark(NO_MARK);
    }
  }, [decodes.length, txLog.length]);
  const displayHidden = useRadioDisplay((s) => s.pref.hidden);
  const chosenBands = useBandFilter((s) => s.bands);
  // contest acceso: il menu delle frequenze mostra solo le bande del regolamento
  const contest = useQuery({ queryKey: ['contest'], queryFn: getContest, refetchInterval: 15_000, retry: false });
  const contestBands = contest.data?.attivo ? contest.data.regole?.bande.ammesse : undefined;
  const filters = useFilters((s) => s.filters);
  // «Pausa filtri»: la lista mostra tutto, i filtri salvati (e quelli delle Automazioni) restano com'erano
  const filtersPaused = useFilterPause((s) => s.paused) && hasActiveFilters(filters) && !filters.bypass;
  const beacon = isBeaconMode(status?.mode ?? '');
  const listF = useMemo(() => {
    const f = listFilters(filters, filtersPaused);
    return beacon ? beaconFilters(f) : f;
  }, [filters, filtersPaused, beacon]);
  const cqPrefs = useCqPrefs((s) => s.prefs);
  const shown = useMemo(() => applyFilters(decodes, listF, status?.own_continent), [decodes, listF, status?.own_continent]);
  // Attivita' di banda: in piu' le novita' scelte, SNR, distanza, bande e messaggi a me (ricalcolato solo quando cambia qualcosa)
  const activityBand = status?.dial_hz ? bandOf(status.dial_hz) : null;
  const deCall = status?.de_call;
  const deGrid = status?.de_grid;
  const statesVersion = useUsStates((s) => s.version + (s.loaded ? 1e9 : 0));
  const activity = useMemo(() => {
    const mine = deGrid ? gridCenter(deGrid) : null;
    return applyActivityFilters(shown, listF, {
      band: activityBand,
      isToMe: (text) => isCallToMe(text, deCall),
      distance: (text) => {
        const grid = mine ? gridOfSender(text) : null;
        const theirs = grid ? gridCenter(grid) : null;
        return mine && theirs ? distanceKm(mine, theirs) : null;
      },
      stateTag: (d) => stateTag(d, activityBand),
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown, listF, activityBand, deCall, deGrid, statesVersion]);
  // stati USA: servono solo con una delle due pillole accese
  const autoRules = useQuery({ queryKey: ['automation'], queryFn: getAutomation, refetchInterval: 30_000, retry: false }).data?.rules;
  const wantStates = filters.tags.includes('new_state') || filters.tags.includes('new_state_band') || !!autoRules?.reply_to_new_state || !!autoRules?.reply_to_new_state_band;
  useEffect(() => {
    if (!wantStates) return;
    loadWorkedStates();
    prefetchUsStations(shown);
  }, [wantStates, shown]);
  const [tagPills, setTagPills] = useState(false);
  const alerts = useAlertPrefs((s) => s.prefs);


  // avvisi gia' accesi da una visita precedente: l'audio si abilita al primo tocco sulla pagina
  useEffect(() => {
    if (!alerts.enabled) return;
    window.addEventListener('pointerdown', armAudio, { once: true });
    return () => window.removeEventListener('pointerdown', armAudio);
  }, [alerts.enabled]);

  // suona solo per i messaggi arrivati dopo l'apertura della pagina, con il suono assegnato alla funzione (senza suono assegnato tace)
  useEffect(() => {
    let lastId: number | null = null;
    let lastSpecial: number | null = null;
    const specialSeen = new Map<string, number>();
    let lastTx: number | null | undefined;
    return useStation.subscribe((state) => {
      const transmitting = state.status?.transmitting ?? false;
      const st = ringState(transmitting);
      const picked = pickSoundEvent(state.decodes, lastId, st, state.status?.de_call, state.status?.dx_call);
      lastId = picked.lastId;
      // CQ speciali (POTA, SOTA...; #115): al primo CQ di un nominativo, una volta ogni 10 minuti. Vince sulle funzioni generiche (CQ,
      // nuovo nominativo...); cede solo alle chiamate a me, al DX scelto e al DXCC nuovo, e allora non si segna e suona al CQ dopo
      const now = Date.now();
      const special = pickSpecialCq(state.decodes, lastSpecial, useSpecialCq.getState().prefs, specialSeen, now);
      lastSpecial = special.lastId;
      const specialSound = special.call && !(picked.sound && specialYieldsTo(picked.event)) ? soundFor('special_cq', st) : null;
      if (specialSound) {
        playAlert(specialSound, st.volume, { event: 'special_cq', call: special.call });
        markSpecial(specialSeen, special.keys, now);
      } else if (picked.sound && !silencedByLorenzo(picked.event)) playAlert(picked.sound, st.volume, { event: picked.event ?? undefined, call: picked.call });
      // «Mio messaggio in trasmissione»: una riga Tx nuova
      const txTop = state.txLog[0]?.id ?? null;
      if (lastTx !== undefined && txTop !== null && txTop !== lastTx) {
        const id = soundFor('tx_msg', st);
        if (id) playAlert(id, st.volume, { event: 'tx_msg' });
      }
      lastTx = txTop;
    });
  }, []);

  // finche' la radio non risulta comandabile (all'avvio si collega dopo qualche secondo, o dopo «Accendi») si richiede ogni 3 s:
  // senza, il menu delle frequenze restava senza comandi fino alla riapertura della finestra
  const info = useQuery({
    queryKey: ['station-info'],
    queryFn: getStationInfo,
    retry: false,
    refetchInterval: (query) => (query.state.data?.rig_control === true ? false : 3_000),
  });
  // la cascata mostra quello che passa dal filtro della radio (letto con il CAT), 0-3000 Hz se non si sa
  const passbandHz = useQuery({ queryKey: ['cat'], queryFn: getCat, retry: false, refetchInterval: 3000 }).data?.status.rig?.passband_hz;
  const spanHz = useSpectrumSpan((s) => s.spanHz);
  const wf = useWfPrefs((s) => s.prefs);
  // il tratto mostrato: da «Start» del Wide Graph fino all'ampiezza del filtro della radio
  const { from: F_MIN_HZ, to: F_MAX_HZ } = visibleRange(wf.startHz, spanHz);
  useEffect(() => {
    useSpectrumSpan.getState().set(spanFromPassband(passbandHz));
  }, [passbandHz]);
  const dxpedOn = useQuery({ queryKey: ['online'], queryFn: getOnline, retry: false, staleTime: 60_000 }).data?.dxped === true;
  const prefs = usePrefs((s) => s.prefs);
  // i nominativi sentiti negli ultimi messaggi: una DXpedition in onda e sentita adesso va in cima
  const heardCalls = decodes.slice(0, 300).map((d) => senderOf(d.text)?.call ?? '').filter(Boolean);
  const switches = useQuery({ queryKey: ['controls'], queryFn: getControls, refetchInterval: 3000, retry: false }).data;
  const filterWindow = switches?.filter === true ? filterWindowHz(status?.mode, switches.hound === true) : null;
  // cascata orizzontale (#202): in MSK144 il tempo scorre in orizzontale e la frequenza sta in verticale
  const wfHorizontal = useWfHorizontal(status?.mode);
  const layout = useLayout();

  const titles: Record<PanelId, string> = {
    waterfall: t('panel.waterfall'),
    station: t('panel.station'),
    tx: t('panel.tx'),
    cq: t('panel.cq'),
    all: t('panel.all'),
    log: t('panel.log'),
    cluster: t('panel.cluster'),
  };

  // dichiarato prima di renderPanel: la finestra di un pannello staccato (soloPanel) lo chiama prima della fine del corpo e `tagFilterOn` sarebbe ancora
  // «non inizializzato» (Uncaught ReferenceError nel pannello Attivita' di banda staccato)
  const tagFilterOn = filters.tags.length > 0;
  const renderPanel = (id: PanelId) => {
    switch (id) {
      case 'waterfall':
        return (
          <>
            <WaterfallToolbar />
            <div className="wf-stack">
              <Waterfall register={registerSpectrum} mode={status?.mode} band={status ? (bandOf(status.dial_hz) ?? undefined) : undefined} />
              <FrequencyMarkers
                fMinHz={F_MIN_HZ}
                fMaxHz={F_MAX_HZ}
                rxHz={status?.rx_df}
                txHz={status?.tx_df}
                bandwidthHz={signalBandwidthHz(status?.mode)} startOffsetHz={signalStartOffsetHz(status?.mode)}
                filter={filterWindow}
                showBars={wf.bars}
                showFreq={wf.freq}
                vertical={wfHorizontal}
                onRx={(hz) => void setFrequency('Rx', hz, postRxFrequency)}
                onTx={(hz) => void setFrequency('Tx', hz, postTxFrequency)}
              />
              {wfHorizontal ? <HorizontalWaterfallScale fMinHz={F_MIN_HZ} fMaxHz={F_MAX_HZ} /> : <SpotMarkers fMinHz={F_MIN_HZ} fMaxHz={F_MAX_HZ} dialHz={status?.dial_hz} onPick={(hz) => void setFrequency('Rx', hz, postRxFrequency)} />}
            </div>
            {wfHorizontal ? null : <FrequencyRuler fMinHz={F_MIN_HZ} fMaxHz={F_MAX_HZ} decodes={decodes} rxHz={status?.rx_df} txHz={status?.tx_df} bandwidthHz={signalBandwidthHz(status?.mode)} startOffsetHz={signalStartOffsetHz(status?.mode)} />}
          </>
        );
      case 'station':
        return <TxCommands txAllowed={info.data?.tx_allowed ?? false} />;
      case 'tx':
        return <TxPanel txAllowed={info.data?.tx_allowed ?? false} decodes={decodes} />;
      case 'cq':
        {
          const cqList = <CqStrip decodes={applyCqPrefs(shown, cqPrefs)} onReply={onReply} onQueue={onQueue} emptyText={t('decode.noCq')} />;
          // con il calendario NG3K acceso il pannello si divide: CQ a sinistra, DXpedition a destra
          if (!dxpedOn) return cqList;
          return (
            <div className="cq-split">
              <div className="cq-split-main">{cqList}</div>
              <DxpedPanel onCall={(id) => void onReply(id)} heardCalls={heardCalls} foxCalls={[...foxCalls(decodes.slice(0, 300))]} keepDays={prefs.dxpedDays} soonDays={120} />
            </div>
          );
        }
      case 'cluster':
        // sul telefono e nella finestra staccata non c'e' la barra del titolo: «Spot DX» e la rotella stanno sopra il pannello
        if (phone || soloPanel)
          return (
            <>
              <div className="cluster-headtools">
                <ClusterHeadTools options={clusterOptions} onChange={setClusterOptions} />
              </div>
              <ClusterPanel options={clusterOptions} />
            </>
          );
        return <ClusterPanel options={clusterOptions} />;
      case 'log': {
        // sotto: il log (con la scheda DXCC) oppure la Mappa DX
        const below =
          logTab === 'map' && !soloPanel ? (
            <div className="log-map">
              <DxMapPage inPanel />
            </div>
          ) : (
            <>
              <div className="log-dxcc-top">
                <Log4omPanel />
              </div>
              <div className="log-dxcc-bottom">
                <DxccCard panel call={status?.dx_call ?? ''} grid={status?.dx_grid ?? undefined} band={subjectBand(status?.dial_hz)} mode={subjectMode(status?.mode)} />
              </div>
            </>
          );
        return (
          <div className="log-dxcc">
            {phone ? null : <PotaActivatorPanel />}
            {below}
          </div>
        );
      }
      case 'all': {
        const pills = tagPills ? <ActivityTagPills /> : null;
        // con la finestra RX accesa (nel pannello Log) le mie trasmissioni e i messaggi a me stanno solo li': niente doppioni qui
        const rxShown = rxOn && !soloPanel && prefs.rxExclusive;
        const list = <DecodeList decodes={afterMark(rxShown ? bandRowsWithRxWindow(activity, deCall, status?.dx_call) : withOwnTx(activity, txLog), bandMark)} myGrid={status?.de_grid} myCall={status?.de_call} dxCall={status?.dx_call} dxGrid={status?.dx_grid} onReply={(id) => void onReply(id, true)} onQueue={onQueue} emptyText={tagFilterOn ? t('bfl.empty') : undefined} newestAtBottom={prefs.bandBottom} columnsKey={BAND_COLS_KEY} allColumns />;
        return pills ? <div className="activity-with-pills">{pills}{list}</div> : list;
      }
    }
  };

  const dragSend = useRef<Record<string, { busy: boolean; next: number | null }>>({});
  const attempt = async (action: () => Promise<void>, done: string | null) => {
    // l'avviso compare subito, al clic, senza aspettare la risposta del motore; se il comando fallisce diventa un errore
    const shown = done ? toast(done, 'ok') : null;
    try {
      await action();
    } catch (error) {
      if (shown !== null) useToasts.getState().dismiss(shown);
      toast(replyErrorMessage(error, t), 'error');
    }
  };

  // spostando le barre si mandano tante frequenze di fila: una sola richiesta per volta per barra (parte l'ultima posizione), la
  // frequenza resta nella banda audio ammessa dal motore (100-3000 Hz) e nessun avviso se va bene; solo gli errori veri della radio.
  // Prima ogni passo del trascinamento era una richiesta: fuori banda o in coda davano «Risposta non inviata»
  const setFrequency = (which: string, hz: number, send: (hz: number) => Promise<void>) => {
    const slot = (dragSend.current[which] ??= { busy: false, next: null });
    slot.next = Math.round(Math.min(3000, Math.max(100, hz)));
    if (slot.busy) return;
    slot.busy = true;
    void (async () => {
      while (slot.next !== null) {
        const v = slot.next;
        slot.next = null;
        try {
          await send(v);
        } catch (error) {
          if (error instanceof ApiError && (error.code === 'rig_error' || error.code === 'rig_unavailable' || error.code === 'transmitting')) toast(replyErrorMessage(error, t), 'error');
        }
      }
      slot.busy = false;
    })();
  };
  // il pulsante scelto si accende subito e resta cosi' finche' il motore non conferma; se il comando fallisce torna com'era
  const pickMode = (mode: string) => {
    const before = useStation.getState().status?.mode;
    useStation.getState().patchStatus({ mode });
    return attempt(async () => {
      try {
        await postMode(mode);
        // la radio porta con se' la frequenza del modo di prima: se non e' del nuovo modo, si sposta su una che lo e'
        await retuneForMode(client, mode).catch(() => undefined);
      } catch (error) {
        if (before !== undefined) useStation.getState().revertStatus(['mode'], { mode: before });
        throw error;
      }
    }, t('note.modeSet', { mode }));
  };
  const pickBand = (band: string) => {
    const store = useStation.getState();
    store.setPendingBand(band);
    return attempt(async () => {
      try {
        const done = await postBand(band);
        if (done.dial_hz) useStation.getState().patchStatus({ dial_hz: done.dial_hz });
      } catch (error) {
        useStation.getState().setPendingBand(null);
        throw error;
      }
    }, t('note.bandSet', { band }));
  };

  const client = useQueryClient();
  const onReply = useCallback(
    // `fromList`: doppio clic su una riga delle liste dei decode (la stazione si vede sullo schermo): nessuna conferma
    async (id: number, fromList = false) => {
      const target = useStation.getState().decodes.find((d) => d.id === id);
      // la stazione chiamata compare subito nel blocco DX e nella barra, senza aspettare che il motore la riporti
      // la riga DXpedition `A RR73; B <DX> rpt` chiama il DX che la trasmette (#193), come WSJT-X
      const call = target ? (foxSender(target.text) ?? callOf(target.text)) : null;
      // una stazione che non e' tra i decode recenti si chiama solo dopo conferma (clic o doppio clic accidentale)
      if (!fromList && call && needsCallConfirm(usePrefs.getState().prefs.confirmUnseenCall, useStation.getState().decodes, call)) {
        if (!(await askCallUnseen(call, target?.country))) return;
      }
      // doppio clic su una riga delle liste: conferma solo se l'operatore l'ha voluta (opzione spenta di fabbrica)
      if (fromList && call && usePrefs.getState().prefs.confirmListCall) {
        if (!(await askCallUnseen(call, target?.country, 'list'))) return;
      }
      if (call) useStation.getState().setPendingDx(call);
      await attempt(
        async () => {
          // la stazione e' scelta: perche' il motore la chiami serve anche Abilita Tx. Prima la risposta (il motore sceglie il messaggio e il periodo),
          // poi Abilita Tx: in parallelo poteva arrivare per primo, a stazione ancora non scelta. Se il comando fallisce lo si dice, non si ignora.
          await postReply(id);
          if (info.data?.tx_allowed !== false) {
            await postControl('enable_tx', true);
            client.setQueryData(['controls'], (old: object | undefined) => ({ ...old, enable_tx: true }));
            void client.invalidateQueries({ queryKey: ['controls'] });
          }
        },
        t('note.replySent', { call: call ?? target?.text ?? '' }),
      );
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [t, info.data?.tx_allowed, client],
  );

  // «Chiama» dalla finestra di Lorenzo: la risposta la fa questa finestra, come il doppio clic sull'elenco dei decode
  useEffect(() => followReplyRequests((id) => void onReply(id, true)), [onReply]);

  // tasto destro su una stazione: in coda per il prossimo QSO (subito, se non ce n'e' uno in corso); di nuovo la toglie
  const onQueue = useCallback(
    async (id: number) => {
      const target = useStation.getState().decodes.find((d) => d.id === id);
      await attempt(async () => {
        await postQueueReply(id);
      }, t('note.queued', { text: target?.text ?? '' }));
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [t],
  );

  // gli hook della pagina a blocchi stanno PRIMA dei `return` qui sotto (finestra staccata e vista compatta): se la vista cambia sulla stessa istanza
  // (la finestra si stringe sotto i 768 px, un tablet ruota) il numero degli hook non deve cambiare, altrimenti React lancia «Rendered fewer hooks»
  const boardCells = useBoard((st) => st.cells);
  const vhfGroup = useModeGroup(status?.mode ?? '') === 'vhf';
  const groups = useGroups();
  const [awayBoards, setAwayBoards] = useState<Record<string, Record<string, Cell>>>(readAwayBoards);
  // la Finestra RX spostata da sola (#200): la sua casella nella disposizione di sempre; `null` = sopra il Log come di fabbrica
  const [baseRx, setBaseRx] = useState<Cell | null>(readBaseRx);
  // sotto i 768 px (o su un tablet in orizzontale, a due colonne): il telecomando compatto, con gli stessi dati e comandi di questa pagina
  // finestra a parte: solo il pannello chiesto, a tutta finestra
  if (soloPanel) {
    return <div className={`solo-panel dock-panel dock-panel--${soloPanel}`}><div className="dock-body">{renderPanel(soloPanel)}</div></div>;
  }

  if (view !== 'desktop') {
    return (
      <PhoneLive
        tablet={view === 'tablet'}
        waterfall={
          <div className="wf-stack">
            <Waterfall register={registerSpectrum} mode={status?.mode} spectrumPx={22} />
            <FrequencyMarkers
              fMinHz={F_MIN_HZ}
              fMaxHz={F_MAX_HZ}
              rxHz={status?.rx_df}
              txHz={status?.tx_df}
              bandwidthHz={signalBandwidthHz(status?.mode)} startOffsetHz={signalStartOffsetHz(status?.mode)}
              filter={filterWindow}
              showBars
              showFreq={false}
              onRx={(hz) => void setFrequency('Rx', hz, postRxFrequency)}
              onTx={(hz) => void setFrequency('Tx', hz, postTxFrequency)}
            />
          </div>
        }
        decodes={withOwnTx(activity, txLog)}
        onReply={(id) => void onReply(id, true)}
        onQueue={(id) => void onQueue(id)}
        pickBand={(band) => void pickBand(band)}
        pickMode={(mode) => void pickMode(mode)}
        rigControl={info.data?.rig_control === true || info.data?.manual_dial === true}
        modeControl={info.data?.rig_control === true || info.data?.engine === 'native'}
        txAllowed={info.data?.tx_allowed ?? false}
      />
    );
  }

  // la pagina a blocchi: ogni finestra ha la sua posizione e la sua misura (lib/boardLayout.ts) e, in fase di progetto (`EDIT_LAYOUT`),
  // si sposta dalla barra del titolo e si ridimensiona dall'angolo in basso a destra; poi le misure salvate restano fisse.
  // il pannello RX (come «Rx Frequency» di WSJT-X): chi trasmette dove sta la barretta Rx (±50 Hz), i messaggi diretti a me e le mie trasmissioni
  const rxHz = status?.rx_df ?? null;
  const rxBody = (): ReactNode => {
    const me = (status?.de_call ?? '').toUpperCase();
    return (
      <div className="log-rx">
        <DecodeList
          decodes={afterMark(withOwnTx(stickyRxWindowRows(decodes, { rxHz, windowHz: rxWindowHz(status?.mode), myCall: me, dxCall: status?.dx_call, allOfDx: notifyView.qsoAllMessages }, rxKept.current), txLog), rxMark)}
          myGrid={status?.de_grid}
          myCall={status?.de_call}
          dxCall={status?.dx_call}
          dxGrid={status?.dx_grid}
          onReply={(id) => void onReply(id, true)}
          onQueue={onQueue}
          emptyText={t('rxw.empty')}
          newestAtBottom={prefs.rxBottom}
          columnsKey={RXW_COLS_KEY}
          noDistance
          keepDxToOthers
        />
      </div>
    );
  };
  // con RX acceso il posto del Log si divide: RX sopra (un pannello a se', come Bande aperte e Comandi), Log sotto; la disposizione salvata non cambia.
  // Log staccato o nascosto: RX resta nella finestra principale come blocco a se', sotto gli altri. Spostata dall'operatore (#200) diventa una
  // finestra come le altre e sta dove l'ha messa (lib/rxPlacement.ts)
  const withRx = (cells: Record<string, Cell>, free: Cell | null): Record<string, Cell> => {
    if (!rxOn || soloPanel) return cells;
    return placeRx(cells, free);
  };
  // con la Luna accesa (gruppo VHF/EME) il posto della coda si divide allo stesso modo: Luna sopra, coda sotto; la disposizione salvata non cambia
  const withMoon = (cells: Record<string, Cell>): Record<string, Cell> => {
    const cq = cells.cq;
    if (!moonOn || !vhfGroup || !cq || soloPanel || cq.h < 6) return cells;
    const moonH = Math.max(3, Math.round(cq.h * 0.55 * 2) / 2);
    return { ...cells, moon: { x: cq.x, y: cq.y, w: cq.w, h: moonH }, cq: { ...cq, y: cq.y + moonH, h: cq.h - moonH } };
  };
  const withoutMoon = (next: Record<string, Cell>): Record<string, Cell> => {
    const { moon, ...rest } = next;
    if (!moon || !rest.cq) return rest;
    return { ...rest, cq: { x: rest.cq.x, w: rest.cq.w, y: Math.min(moon.y, rest.cq.y), h: moon.h + rest.cq.h } };
  };
  const blockBody = (id: BoardId): ReactNode =>
    id === 'dxmap' ? (
      <div className="bands-with-cmds bands-only">
        <BandsOpen />
      </div>
    ) : id === 'cmds' ? (
      // i Comandi in una finestra a se', sotto Bande aperte (richiesta del proprietario)
      <div className="bands-with-cmds cmds-only">
        <section className="bands-cmds" aria-label={t('panel.station')}>
          <TxCommands txAllowed={info.data?.tx_allowed ?? false} />
        </section>
      </div>
    ) : id === 'tx' ? (
      <TxPanel part="combo" alerts="bar" txAllowed={info.data?.tx_allowed ?? false} decodes={decodes} />
    ) : (
      renderPanel(id)
    );
  const blockTitle = (id: BoardId): string => (id === 'dxmap' ? t('bands.title') : id === 'cmds' ? t('panel.station') : titles[id]);
  // dove stanno i messaggi nuovi, in cima o in fondo: un pulsantino nella barra del titolo di Attivita' di banda e della Finestra RX
  const orderButton = (key: 'bandBottom' | 'rxBottom') => (
    <button type="button" className={prefs[key] ? 'dock-mini dock-mini--on' : 'dock-mini'} aria-pressed={prefs[key]} title={t('tip.list.bottom')} onPointerDown={(e) => e.stopPropagation()} onClick={() => usePrefs.getState().set({ [key]: !prefs[key] })}>
      {t(prefs[key] ? 'list.bottom.on' : 'list.bottom.off')}
    </button>
  );
  // «Pulisci»: svuota solo la propria finestra; «Cancella» della barra continua a svuotarle tutte e due
  const clearButton = (set: (mark: ClearMark) => void) => (
    <button type="button" className="dock-mini" title={t('tip.list.clear')} onPointerDown={(e) => e.stopPropagation()} onClick={() => set(markNow(decodes, txLog))}>
      {t('list.clear')}
    </button>
  );
  // «Luna» nella barra della coda (solo VHF/EME): accende e spegne la scheda Luna, che prende la parte alta del posto della coda
  const moonButton = (
    <button type="button" aria-pressed={moonOn} className={moonOn ? 'dock-mini dock-mini--on' : 'dock-mini'} title={t('tip.moon.card')} onPointerDown={(e) => e.stopPropagation()} onClick={() => setMoonOn(!moonOn)}>
      {t('moon.card.show')}
    </button>
  );
  const blockExtra = (id: BoardId): ReactNode => (id === 'all' ? (
    <>
    {/* «Non decodificare a radio scollegata»: perche' non arrivano messaggi */}
    {status?.decode_paused_no_radio ? (
      <span className="dock-mini dock-mini--warn" role="status" title={t('jxh.NoDecodeWithoutRadio')}>
        {t('dec.noRadio.paused')}
      </span>
    ) : null}
    {/* interruttore «Pausa filtri»: solo se c'e' almeno un filtro attivo; la lista mostra tutto finche' non lo si preme di nuovo */}
    {hasActiveFilters(filters) && !filters.bypass ? (
      <button type="button" className={filtersPaused ? 'dock-mini dock-mini--on' : 'dock-mini'} aria-pressed={filtersPaused} title={t('tip.bfl.pause')} onPointerDown={(e) => e.stopPropagation()} onClick={() => useFilterPause.getState().setPaused(!filtersPaused)}>
        {t(filtersPaused ? 'bfl.pause.on' : 'bfl.pause.off')}
      </button>
    ) : null}
    <button type="button" className={`${tagPills || tagFilterOn ? 'dock-mini dock-mini--on' : 'dock-mini'}${filtersPaused ? ' dock-mini--paused' : ''}`} aria-pressed={tagPills} aria-expanded={tagPills} title={filtersPaused ? `${t('tip.bfl.toggle')} · ${t('bfl.paused.tip')}` : t('tip.bfl.toggle')} onPointerDown={(e) => e.stopPropagation()} onClick={() => setTagPills(!tagPills)}>
      {t('bfl.button')}{tagFilterOn ? ` ${filters.tags.length}` : ''}{filtersPaused ? ' ⏸' : ''}
    </button>
    {clearButton(setBandMark)}
    {orderButton('bandBottom')}
    </>
  ) : id === 'log' ? (
    <>
      <div className="dock-tabs" role="tablist" onPointerDown={(e) => e.stopPropagation()}>
        {(['log', 'map'] as const).map((tab) => (
          <button key={tab} type="button" role="tab" aria-selected={logTab === tab} className={logTab === tab ? 'dock-mini dock-mini--on' : 'dock-mini'} title={t(tab === 'log' ? 'log.tab.logTip' : 'log.tab.mapTip')} onClick={() => setLogTab(tab)}>
            {t(tab === 'log' ? 'log.tab.log' : 'log.tab.map')}
          </button>
        ))}
        <button type="button" aria-pressed={rxOn} className={rxOn ? 'dock-mini dock-mini--on dock-mini--rx' : 'dock-mini dock-mini--rx'} title={t('tip.rxw.toggle')} onClick={() => setRxOn(!rxOn)}>
          RX
        </button>
      </div>
      {logTab === 'log' ? <LogHeader /> : null}
    </>
  ) : id === 'cluster' ? (
    <ClusterHeadTools options={clusterOptions} onChange={setClusterOptions} />
  ) : id === 'cq' ? (
    <>
      {dxpedOn ? (
        <div className="dock-grip-extra">
          <h2>{t('dxp.title')}</h2>
          <span className="muted">NG3K</span>
        </div>
      ) : null}
      {vhfGroup ? moonButton : null}
    </>
  ) : null);
  // le finestre staccate sul secondo schermo non si vedono qui (la Trasmissione porta con se' anche il QSO); idem quelle nascoste dalle Impostazioni
  // il blocco `dxmap` della Stazione e' Bande aperte: staccato diventa `bands`; la Mappa DX staccata (`dxmap`) non lo toglie da qui
  const awayIds: string[] = [
    ...(layout.hidden ?? []),
    // «Bande aperte» e' il blocco `dxmap` della griglia; si nasconde dalle Impostazioni › Finestre › «Dove sta ogni elemento»
    ...(layout.bandsHidden ? ['dxmap'] : []),
    ...(detachedItems(groups).filter((i) => i !== 'dxmap').map((i) => (i === 'bands' ? 'dxmap' : i)) as PanelId[]),
  ];
  const visibleCells = Object.fromEntries(Object.entries(boardCells).filter(([id]) => !(awayIds as string[]).includes(id)));
  // con una o piu' schede staccate (o nascoste) la pagina si sblocca: le altre si spostano e si ridimensionano per usare il posto libero.
  // Queste misure si ricordano a parte, una disposizione per ogni insieme di schede staccate: rimesse tutte a posto, torna la pagina
  // bloccata con le misure di sempre (richiesta del proprietario)
  const awayKey = [...new Set(awayIds as string[])].filter((id) => id in boardCells).sort().join(',');
  // senza misure salvate per questo insieme, le finestre vicine si allargano da sole a riempire il posto lasciato libero
  const awayCells = !awayKey
    ? visibleCells
    : awayBoards[awayKey]
      ? { ...visibleCells, ...pickCells(awayBoards[awayKey], visibleCells) }
      : fillGaps(visibleCells, Object.entries(boardCells).filter(([id]) => (awayIds as string[]).includes(id)).map(([, c]) => c));
  const shownCells = withMoon(awayKey ? awayCells : visibleCells);
  // la RX spostata: quella salvata per questo insieme di schede staccate, se no quella di sempre; solo se non copre nessuna finestra
  const awayRx = awayKey ? awayBoards[awayKey]?.rx : undefined;
  const freeRx = fitsRx(shownCells, awayRx) ? awayRx : fitsRx(shownCells, baseRx) ? baseRx : null;
  const saveAwayCells = (next: Record<string, Cell>) => {
    const all = { ...awayBoards, [awayKey]: { ...awayCells, ...next } };
    setAwayBoards(all);
    try {
      browserStorage()?.setItem(AWAY_KEY, JSON.stringify(all));
    } catch {
      // senza archivio le misure valgono finche' la finestra resta aperta
    }
  };

  return (
    <div className="live">
      <div className="live-top" ref={alignDisplay}>
        {/* a sinistra modi, bande e controlli di ricezione una sotto l'altra, vicini; a destra il display della radio */}
        <div className="live-left">
        <div className="live-left-row">
        <div className="band-row">
          <ModeSwitch
            mode={status?.mode ?? ''}
            // il modo non si cambia mentre si trasmette (anche il motore lo rifiuta); con Abilita Tx acceso ma in ricezione si puo'
            locked={status?.transmitting ?? false}
            onPick={info.data?.rig_control || info.data?.engine === 'native' ? (mode) => void pickMode(mode) : undefined}
          />
          {info.data?.engine === 'native' && q65Parts(status?.mode ?? '') ? <Q65Extras disabled={status?.transmitting ?? false} /> : null}
          {/* JT65: «Enable AP» e «Enable deep search» del menu Decode di WSJT-X e «Clear Avg», accanto al modo */}
          {info.data?.engine === 'native' && /^JT65/i.test(status?.mode ?? '') ? <Jt65Extras disabled={status?.transmitting ?? false} /> : null}
          {info.data?.engine === 'native' && (status?.mode ?? '').toUpperCase() === 'MSK144' ? <MskExtras disabled={status?.transmitting ?? false} /> : null}
          {info.data?.engine === 'native' && isBeaconMode(status?.mode ?? '') ? <WsprExtras disabled={status?.transmitting ?? false} /> : null}
          <FreqPicker
            bands={contestBands?.length ? contestBands : visibleBands(chosenBands, status && status.dial_hz > 0 ? bandOf(status.dial_hz) : null)}
            dialHz={status?.dial_hz ?? 0}
            mode={status?.mode ?? ''}
            locked={status?.transmitting ?? false}
            onPick={info.data?.rig_control || info.data?.manual_dial ? (hz) => void attempt(async () => void (await postFrequency(hz)), null) : undefined}
            onHop={info.data?.rig_control ? () => void attempt(() => postBandHopNext(), t('note.bandHop')) : undefined}
          />
        </div>
        <StatusBar connection={connection} hideDial={!displayHidden} />
        </div>
        {phone ? null : (
          <div className="live-left-line">
            <RxControls
              mode={status?.mode ?? ''}
              transmitting={status?.transmitting ?? false}
            />
          </div>
        )}
        </div>
        <RadioDisplayHeader />
      </div>
      <TxAlertBar />
      <DiagnosisBar />
      {phone ? null : <NewDxAlert onReply={(id) => void onReply(id)} />}
      <QsoLoggedSound />
      {phone ? (
        <PhoneTabs
          titles={titles}
          render={renderPanel}
          extra={{
            station: (
              <>
                <RxControls mode={status?.mode ?? ''} transmitting={status?.transmitting ?? false} />
              </>
            ),
          }}
        />
      ) : (
        <div className="live-board">
          <GridBoard
            cells={withRx(shownCells, freeRx)}
            locked={!EDIT_LAYOUT && !awayKey}
            swap
            free
            linked={freeRx ? MOON_WITH_CQ : RX_WITH_LOG}
            onChange={(raw) => {
              // con la RX spenta la casella libera resta quella di prima
              const split = rxOn ? splitRx(raw, freeRx) : { cells: raw, free: freeRx };
              const next = withoutMoon(split.cells);
              if (boardSaveTarget(awayKey) === 'away') return saveAwayCells(split.free ? { ...next, rx: split.free } : next);
              saveBaseRx(split.free);
              setBaseRx(split.free);
              return useBoard.getState().set({ ...boardCells, ...next });
            }}
            render={(id, grip) => id === 'moon' ? (
              <section className="dock-panel dock-panel--moon grid-panel" data-panel="moon">
                <header className={`dock-grip${EDIT_LAYOUT ? '' : ' dock-grip--swap'}`} onPointerDown={grip.onPointerDown}>
                  <span className="dock-grip-dots" aria-hidden="true" />
                  <h2>{t('sat.moon.title')}</h2>
                  {moonButton}
                </header>
                <div className="dock-body"><MoonCard stationMode /></div>
              </section>
            ) : id === 'rx' ? (
              <section className="dock-panel dock-panel--rx grid-panel" data-panel="rx">
                <header className={`dock-grip${EDIT_LAYOUT ? '' : ' dock-grip--swap'}`} onPointerDown={grip.onPointerDown}>
                  <span className="dock-grip-dots" aria-hidden="true" />
                  <h2>{t('rxw.title')}</h2>
                  <span className="log-rx-freq" title={t('rxw.tip')}>{rxHz !== null ? `${rxHz} Hz ±${rxWindowHz(status?.mode)}` : ''}</span>
                  {clearButton(setRxMark)}
                  {orderButton('rxBottom')}
                </header>
                <div className="dock-body">{rxBody()}</div>
              </section>
            ) : (
              <section className={`dock-panel dock-panel--${id} grid-panel`} data-panel={id}>
                <header className={`dock-grip${EDIT_LAYOUT ? '' : ' dock-grip--swap'}`} onPointerDown={grip.onPointerDown}>
                  <span className="dock-grip-dots" aria-hidden="true" />
                  <h2>{id === 'log' ? t(logTab === 'map' ? 'log.tab.map' : external ? 'log.tab.log' : 'log.tab.internal') : blockTitle(id as BoardId)}</h2>
                  {blockExtra(id as BoardId)}
                  {id === 'cmds' ? null : <DetachButton item={(id === 'dxmap' ? 'bands' : id) as ItemId} className="dock-detach" />}
                </header>
                <div className="dock-body">{blockBody(id as BoardId)}</div>
              </section>
            )}
          />
        </div>
      )}
      <StopButton variant="bar" />
    </div>
  );
}

/** RX sta sopra il Log e ne divide il posto: nello scambio a destra e a sinistra si muovono insieme, da tutte e due le barrette. */
const RX_WITH_LOG: Record<string, string> = { rx: 'log', log: 'rx', moon: 'cq', cq: 'moon' };
/** RX spostata dall'operatore (#200): e' una finestra come le altre, legate restano solo Luna e coda. */
const MOON_WITH_CQ: Record<string, string> = { moon: 'cq', cq: 'moon' };

/** La casella della Finestra RX spostata da sola, nella disposizione di sempre (#200); senza voce la RX sta sopra il Log. */
const BASE_RX_KEY = 'aurora-board-rx';

function readBaseRx(): Cell | null {
  try {
    const raw = browserStorage()?.getItem(BASE_RX_KEY);
    const parsed = raw ? (JSON.parse(raw) as unknown) : null;
    return validRx(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

function saveBaseRx(cell: Cell | null): void {
  try {
    if (cell) browserStorage()?.setItem(BASE_RX_KEY, JSON.stringify(cell));
    else browserStorage()?.removeItem(BASE_RX_KEY);
  } catch {
    // senza archivio vale finche' la finestra resta aperta
  }
}

/** Le disposizioni della Stazione con schede staccate, una per ogni insieme (chiave: gli id staccati in ordine, separati da virgola). */
const AWAY_KEY = 'aurora-board-staccate';

function readAwayBoards(): Record<string, Record<string, Cell>> {
  try {
    const raw = browserStorage()?.getItem(AWAY_KEY);
    const parsed = raw ? (JSON.parse(raw) as unknown) : null;
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, Record<string, Cell>>) : {};
  } catch {
    return {};
  }
}

/** Solo le misure valide delle schede ancora in vista. */
/**
 * Riempie i buchi lasciati dalle finestre nascoste o staccate: per ogni buco si allargano le finestre che lo toccano su un lato e lo coprono
 * esattamente da un capo all'altro (prima a sinistra, poi a destra, sopra, sotto). Cosi' nascondendo per esempio Log e DX Cluster, Attivita' di
 * banda si allarga al posto del Log e Bande aperte con Comandi al posto del DX Cluster. Un buco che nessuno copre esattamente resta vuoto.
 */
export function fillGaps(cells: Record<string, Cell>, holes: readonly Cell[]): Record<string, Cell> {
  const out: Record<string, Cell> = { ...cells };
  const eq = (a: number, b: number) => Math.abs(a - b) < 0.01;
  // buchi vicini che insieme fanno un rettangolo (per esempio Attivita' di banda e Log nascosti) si riempiono come uno solo
  const pending = [...holes];
  for (let merged = true; merged; ) {
    merged = false;
    for (let i = 0; i < pending.length && !merged; i++) {
      for (let j = i + 1; j < pending.length && !merged; j++) {
        const p = pending[i]!, q = pending[j]!;
        if (eq(p.y, q.y) && eq(p.h, q.h) && (eq(p.x + p.w, q.x) || eq(q.x + q.w, p.x))) pending.splice(j, 1), (pending[i] = { x: Math.min(p.x, q.x), y: p.y, w: p.w + q.w, h: p.h }), (merged = true);
        else if (eq(p.x, q.x) && eq(p.w, q.w) && (eq(p.y + p.h, q.y) || eq(q.y + q.h, p.y))) pending.splice(j, 1), (pending[i] = { x: p.x, y: Math.min(p.y, q.y), w: p.w, h: p.h + q.h }), (merged = true);
      }
    }
  }
  for (let round = 0; round < 4 && pending.length > 0; round++) {
    for (let i = pending.length - 1; i >= 0; i--) {
      const h = pending[i]!;
      const list = Object.entries(out);
      // le finestre su un lato del buco che, messe insieme, lo coprono da un capo all'altro senza uscire
      const side = (touch: (c: Cell) => boolean, from: (c: Cell) => number, to: (c: Cell) => number, start: number, end: number) => {
        const g = list.filter(([, c]) => touch(c) && from(c) >= start - 0.01 && to(c) <= end + 0.01).sort((a, b) => from(a[1]) - from(b[1]));
        if (g.length === 0 || !eq(from(g[0]![1]), start) || !eq(to(g[g.length - 1]![1]), end)) return null;
        for (let k = 1; k < g.length; k++) if (!eq(from(g[k]![1]), to(g[k - 1]![1]))) return null;
        return g.map(([id]) => id);
      };
      const y0 = h.y, y1 = h.y + h.h, x0 = h.x, x1 = h.x + h.w;
      const left = side((c) => eq(c.x + c.w, x0), (c) => c.y, (c) => c.y + c.h, y0, y1);
      const right = left ? null : side((c) => eq(c.x, x1), (c) => c.y, (c) => c.y + c.h, y0, y1);
      const above = left || right ? null : side((c) => eq(c.y + c.h, y0), (c) => c.x, (c) => c.x + c.w, x0, x1);
      const below = left || right || above ? null : side((c) => eq(c.y, y1), (c) => c.x, (c) => c.x + c.w, x0, x1);
      if (left) for (const id of left) out[id] = { ...out[id]!, w: out[id]!.w + h.w };
      else if (right) for (const id of right) out[id] = { ...out[id]!, x: out[id]!.x - h.w, w: out[id]!.w + h.w };
      else if (above) for (const id of above) out[id] = { ...out[id]!, h: out[id]!.h + h.h };
      else if (below) for (const id of below) out[id] = { ...out[id]!, y: out[id]!.y - h.h, h: out[id]!.h + h.h };
      else continue;
      pending.splice(i, 1);
    }
  }
  return out;
}

function pickCells(saved: Record<string, Cell> | undefined, shown: Record<string, Cell>): Record<string, Cell> {
  if (!saved) return {};
  const ok = (c: Cell | undefined): c is Cell => !!c && [c.x, c.y, c.w, c.h].every((v) => typeof v === 'number' && Number.isFinite(v)) && c.w > 0 && c.h > 0;
  return Object.fromEntries(Object.keys(shown).filter((id) => ok(saved[id])).map((id) => [id, saved[id]!]));
}

/**
 * Il display in alto a destra si allinea al bordo destro del pannello piu' a destra della prima fila (con la pagina a blocchi i pannelli
 * hanno misure fisse e non arrivano al bordo della finestra). La distanza si scrive nella variabile `--rd-right` della riga e si ricalcola
 * quando cambia la misura della finestra o dei blocchi.
 */
let alignStop: (() => void) | null = null;

function alignDisplay(row: HTMLDivElement | null): void {
  alignStop?.();
  alignStop = null;
  if (!row) return;
  const page = row.parentElement;
  if (!page) return;
  const measure = () => {
    const top = row.getBoundingClientRect();
    // larghezza del display (sta sopra la riga, a destra): modo, frequenza e interruttori si fermano prima di lui
    const display = row.lastElementChild instanceof HTMLElement && getComputedStyle(row.lastElementChild).position === 'absolute' ? row.lastElementChild : null;
    const width = `${display ? Math.round(display.getBoundingClientRect().width) : 0}px`;
    if (row.style.getPropertyValue('--rd-w') !== width) row.style.setProperty('--rd-w', width);
    const panels = [...page.querySelectorAll<HTMLElement>('.grid-block, .dock-panel')].map((p) => p.getBoundingClientRect()).filter((r) => r.width > 0 && r.top > top.bottom - 1);
    if (panels.length === 0) {
      row.style.removeProperty('--rd-right');
      return;
    }
    const firstTop = Math.min(...panels.map((r) => r.top));
    const right = Math.max(...panels.filter((r) => r.top < firstTop + 4).map((r) => r.right));
    const value = `${Math.max(0, Math.round(top.right - right))}px`;
    // si riscrive solo se cambia: a ogni controllo periodico non si ridisegna niente
    if (row.style.getPropertyValue('--rd-right') !== value) row.style.setProperty('--rd-right', value);
  };
  measure();
  const ro = new ResizeObserver(measure);
  ro.observe(page);
  page.querySelectorAll('.grid-board, .dock').forEach((el) => ro.observe(el));
  // i blocchi si spostano anche senza cambiare la misura della pagina: si ricontrolla ogni tanto
  // con la finestra nascosta o ridotta a icona non serve misurare: si riprende quando torna visibile
  const timer = window.setInterval(() => {
    if (!document.hidden) measure();
  }, 1500);
  alignStop = () => {
    ro.disconnect();
    window.clearInterval(timer);
  };
}

