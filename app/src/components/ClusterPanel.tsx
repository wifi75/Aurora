import { toast } from '../lib/toast';
import { setPendingSpot, textModeOfSpot } from '../lib/spotMode';
import { pageForSpot, radioModeForSpot, readOpenModePage, readSpotRadioMode, writeOpenModePage } from '../lib/spotOptions';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type MouseEvent as ReactMouseEvent, memo } from 'react';
import { createPortal } from 'react-dom';
import { ApiError, deleteSplitDx, getClusterSpots, getDxcc, getDxped, getSplitDx, getStationInfo, postFrequency, postFrequencyWithRadioMode, postMode, postSplitDx, rotatorGoto, type ClusterSpot, type SplitDx, type SpotTuneResult } from '../api/client';
import { bearingDeg, gridCenter, type Point } from '../lib/geo';
import { normalizeAz } from '../lib/rotator';
import { CLUSTER_COLUMNS, useClusterOptions, type ClusterColumn, type ClusterOptions } from '../lib/clusterOptions';
import { CLUSTER_COL_EM, CLUSTER_COLS_KEY } from '../lib/clusterColumns';
import { ColumnsMenu, MovableColGroup, MovableTh, useMovableColumns } from './MovableColumns';
import { dxpedState, today } from './DxpedPanel';
import { inkFor, useDxpedColor } from '../lib/dxpedColor';
import { translate, useLang, useT, type Key } from '../i18n';
import { MultiPick } from './MultiPick';
import { SpotDialog } from './digi/SpotDialog';
import { ClusterOptionsDialog, ClusterOptionsFields } from './digi/ClusterOptionsDialog';
import { Icon } from './Icon';
import { filterSpots, spotAge, toList, withoutOwnSpots, isSkimmer, type SpotFilters } from '../lib/cluster';
import { formatKhz, formatKhzWhole } from '../lib/format';
import { flagCode } from '../lib/flags';
import { CallsignTip, prefetchCallsigns, TextTip } from './CallsignTip';
import { CallMenu, callMenuAt, type CallMenuState } from './CallMenu';
import { cleanCall } from '../lib/callsignPage';
import { BAND_NAMES, bandOf } from '../lib/format';
import { replyErrorMessage } from '../lib/replyError';
import { browserStorage } from '../lib/theme';
import { wishReason } from '../lib/wishlist';
import { parseSpotSplit, useSplitDxEnabled, type SpotSplit } from '../lib/spotSplit';
import { useStation, useStatusPick } from '../state/station';
import { useWishlist } from '../state/wishlist';
import '../styles/cluster-grid.css';

const KEY = 'aurora-cluster-filters';
const MODES = ['DIGI', 'FT8', 'FT4', 'CW', 'SSB', 'FM', 'RTTY', 'PSK', 'JS8', 'VARA', 'SSTV', 'JT65', 'Q65', 'MSK144', 'WSPR'] as const;

/** Il titolo di ogni colonna e, per alcune, la spiegazione. */
const COL_LABEL: Record<ClusterColumn, Key> = { de: 'cluster.col.by', freq: 'cluster.col.freq', dx: 'cluster.col.call', country: 'cluster.col.country', mode: 'cluster.col.mode', comment: 'cluster.col.comment', time: 'cluster.col.time' };
const COL_TIP: Partial<Record<ClusterColumn, Key>> = { de: 'tip.ui.clusterBy', comment: 'tip.ui.clusterComment' };

/** I filtri banda/modo salvati nel riquadro cluster del PC (li usa anche il telefono). */
export function readFilters(): SpotFilters {
  const defaults: SpotFilters = { bands: [], modes: [], search: '', spotters: [], newOnly: false, showOwn: false, hideSkimmers: false };
  try {
    const raw = browserStorage()?.getItem(KEY);
    if (!raw) return defaults;
    const p = JSON.parse(raw) as { bands?: unknown; band?: unknown; modes?: unknown; mode?: unknown; spotters?: unknown; newOnly?: unknown; showOwn?: unknown; hideSkimmers?: unknown };
    // le versioni precedenti salvavano una sola banda e un solo modo
    return { bands: toList(p.bands ?? p.band), modes: toList(p.modes ?? p.mode), search: '', spotters: toList(p.spotters), newOnly: p.newOnly === true, showOwn: p.showOwn === true , hideSkimmers: p.hideSkimmers === true };
  } catch {
    return defaults;
  }
}

/**
 * Porta la radio sulla frequenza esatta di uno spot (kHz -> Hz), cambiando prima il modo se lo spot e' FT4 o FT8 e si e' nell'altro:
 * cosi' il cambio di modo non riporta la radio sulla frequenza standard del modo nuovo. La frequenza si vede subito; se il comando
 * fallisce torna quella di prima e l'errore passa a chi chiama.
 */
export async function tuneSpot(spot: ClusterSpot): Promise<void> {
  // uno spot RTTY o PSK (piano di banda, poi cluster): si apre la pagina dei modi testuali, che lo sintonizza nel modo giusto. Il CW resta
  // qui: il doppio clic sugli spot CW delle DXpedition mette la radio in Split DX
  const text = textModeOfSpot(spot);
  // con «Apri la pagina del modo» acceso anche il CW apre la pagina dei modi testuali, e FT8/FT4 riportano alla pagina principale
  const openPage = readOpenModePage();
  if (text !== null && (text !== 'cw' || openPage)) {
    setPendingSpot(spot);
    window.location.hash = '#/testo';
    return;
  }
  if (openPage && pageForSpot(text, spot.mode) === 'main' && window.location.hash.startsWith('#/testo')) {
    window.location.hash = '#/';
  }
  const hz = Math.round(spot.freq_khz * 1000);
  const before = useStation.getState().status?.dial_hz;
  // «Al clic su uno spot imposta anche il modo della radio» (#175, spenta di fabbrica): solo per SSB, CW, FM e AM; mai in trasmissione
  // (il core lo rifiuta comunque). Il core scrive il modo, poi la frequenza, poi di nuovo il modo se la frequenza lo ha riportato a quello di
  // «Modo scritto nella radio»: con il modo prima e basta, il cambio di frequenza lo annullava
  const radioMode = readSpotRadioMode() && useStation.getState().status?.transmitting !== true ? radioModeForSpot(spot.mode, hz) : null;
  if (radioMode !== null) {
    useStation.getState().patchStatus({ dial_hz: hz });
    let done: SpotTuneResult;
    try {
      done = await postFrequencyWithRadioMode(hz, radioMode);
    } catch (error) {
      if (before !== undefined) useStation.getState().revertStatus(['dial_hz'], { dial_hz: before });
      throw error;
    }
    if (done.dial_hz) useStation.getState().patchStatus({ dial_hz: done.dial_hz });
    // la frequenza e' cambiata comunque; senza CAT (frequenza a mano) non si dice niente
    if (done.radio_mode_error === 'unsupported' || done.radio_mode_error === 'rig_error') {
      const lang = useLang.getState().lang;
      toast(done.radio_mode_error === 'unsupported' ? translate(lang, 'cluster.radioMode.unsupported', { mode: radioMode }) : translate(lang, 'cluster.radioMode.failed', { mode: radioMode, why: done.radio_mode_detail ?? '' }), 'error');
    }
    return;
  }
  useStation.getState().patchStatus({ dial_hz: hz });
  try {
    const want = (spot.mode ?? '').toUpperCase();
    const now = (useStation.getState().status?.mode ?? '').toUpperCase();
    if ((want === 'FT4' || want === 'FT8') && want !== now) {
      useStation.getState().patchStatus({ mode: want });
      await postMode(want);
    }
    const done = await postFrequency(hz);
    if (done.dial_hz) useStation.getState().patchStatus({ dial_hz: done.dial_hz });
  } catch (error) {
    if (before !== undefined) useStation.getState().revertStatus(['dial_hz'], { dial_hz: before });
    throw error;
  }
}

/** Una frequenza in MHz come la scrivono i DX: «14.030», «14.0325». */
export function formatMhz(hz: number): string {
  return (hz / 1e6).toFixed(hz % 1000 === 0 ? 3 : 4);
}

/**
 * Cosa fare al clic su uno spot al posto di portare la radio sulla sua frequenza (la pagina dei modi testuali la porta con il segnale sul
 * suo tono). `splitDx` vero: subito dopo la radio va in Split DX, quindi la pagina non sposta la trasmissione dentro l'audio.
 */
export type SpotHandler = (spot: ClusterSpot, splitDx: boolean) => Promise<void>;

/** I dati per «Spot DX» nella vista contest (il DX in corso e la radio). */
export interface ClusterContest {
  call: string;
  dialHz: number;
  audioHz: number;
  modeName: string;
}

/** Quanti filtri sono accesi (la ricerca per nominativo si vede da se': non conta). */
export function activeFilters(f: SpotFilters): number {
  return (f.bands.length > 0 ? 1 : 0) + (f.modes.length > 0 ? 1 : 0) + ((f.spotters ?? []).length > 0 ? 1 : 0) + (f.newOnly === true ? 1 : 0) + (f.showOwn === true ? 1 : 0) + (f.hideSkimmers === true ? 1 : 0);
}

/** I quattro filtri del cluster (banda, modo, chi manda lo spot, solo nuovi): nella barra o, nella vista contest, nel pannello dell'ingranaggio. */
function FilterPickers({ filters, change }: { filters: SpotFilters; change(next: SpotFilters): void }) {
  const [openPage, setOpenPage] = useState(readOpenModePage);
  const t = useT();
  return (
    <>
      <MultiPick
        label={t('cluster.filter.band')}
        allLabel={t('cluster.filter.bandAll')}
        options={[{ value: 'now', label: t('cluster.filter.bandNow') }, ...BAND_NAMES.map((b) => ({ value: b, label: b }))]}
        selected={filters.bands}
        onChange={(bands) => change({ ...filters, bands })}
      />
      <MultiPick
        label={t('cluster.filter.mode')}
        allLabel={t('cluster.filter.modeAll')}
        options={MODES.map((m) => ({ value: m, label: m === 'DIGI' ? 'Digi' : m }))}
        selected={filters.modes}
        onChange={(modes) => change({ ...filters, modes })}
      />
      {/* chi manda lo spot: il proprio continente o quelli scelti (Luc ON7KEC: gli spot degli europei dicono cosa si sente qui) */}
      <MultiPick
        label={t('cluster.filter.spotter')}
        allLabel={t('cluster.filter.spotterAll')}
        options={[{ value: 'mine', label: t('cluster.filter.spotterMine') }, ...['EU', 'NA', 'SA', 'AS', 'AF', 'OC'].map((c) => ({ value: c, label: t(`cont.${c}` as Key) }))]}
        selected={filters.spotters ?? []}
        onChange={(spotters) => change({ ...filters, spotters })}
      />
      <button type="button" className={`glass chip${filters.newOnly ? ' glass--on' : ''}`} aria-pressed={filters.newOnly === true} title={t('tip.cluster.newOnly')} onClick={() => change({ ...filters, newOnly: !filters.newOnly })}>
        {t('cluster.filter.newOnly')}
      </button>
      <button type="button" className={`glass chip${filters.showOwn ? ' glass--on' : ''}`} aria-pressed={filters.showOwn === true} title={t('tip.cluster.showOwn')} onClick={() => change({ ...filters, showOwn: !filters.showOwn })}>
        {t('cluster.filter.showOwn')}
      </button>
      <button type="button" className={`glass chip${filters.hideSkimmers ? ' glass--on' : ''}`} aria-pressed={filters.hideSkimmers === true} title={t('tip.cluster.hideSkimmers')} onClick={() => change({ ...filters, hideSkimmers: !filters.hideSkimmers })}>
        {t('cluster.filter.hideSkimmers')}
      </button>
      <button type="button" className={`glass chip${openPage ? ' glass--on' : ''}`} aria-pressed={openPage} title={t('tip.cluster.openPage')} onClick={() => { writeOpenModePage(!openPage); setOpenPage(!openPage); }}>
        {t('cluster.openPage')}
      </button>
    </>
  );
}

/**
 * La riga in alto del cluster nella vista contest: la ricerca per nominativo (occupa tutto lo spazio libero e si restringe), «Spot DX» e
 * l'ingranaggio. L'ingranaggio apre un solo pannello con due sezioni, «Filtri» in alto e «Opzioni del cluster» sotto (le stesse del dialogo delle altre pagine); un segno dice quanti filtri sono accesi.
 */
function ClusterContestHead({ contest, filters, setSearch, change, linked, total }: { contest: ClusterContest; filters: SpotFilters; setSearch(search: string): void; change(next: SpotFilters): void; linked: number; total: number }) {
  const t = useT();
  const [clusterOptions, setClusterOptions] = useClusterOptions();
  const [spotOpen, setSpotOpen] = useState(false);
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState({ top: 0, right: 0 });
  const gear = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const active = activeFilters(filters);
  useEffect(() => {
    if (!open) return;
    // i menu a tendina dei filtri stanno fuori dal pannello (portale): un clic dentro di loro non lo chiude
    const away = (e: Event) => {
      const el = e.target as HTMLElement | null;
      if (gear.current?.contains(el) || pop.current?.contains(el) || el?.closest?.('.mpick-menu')) return;
      setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      // con un menu a tendina aperto Esc chiude solo lui (se ne occupa il menu)
      if (e.key === 'Escape' && !document.querySelector('.mpick-menu')) setOpen(false);
    };
    document.addEventListener('pointerdown', away);
    document.addEventListener('keydown', esc);
    return () => {
      document.removeEventListener('pointerdown', away);
      document.removeEventListener('keydown', esc);
    };
  }, [open]);
  const tip = active > 0 ? `${t('cluster.pop.tip')} - ${t('cluster.pop.active', { n: active })}` : t('cluster.pop.tip');
  return (
    <div className="cluster-ctwhead">
      <input type="search" className="cluster-ctwsearch" title={t('tip.ui.search')} aria-label={t('cluster.filter.search')} placeholder={t('cluster.filter.search')} value={filters.search} onChange={(e) => setSearch(e.target.value)} />
      <button type="button" className="sstv-btn glass" title={t('digi.spot.tip')} onClick={() => setSpotOpen(true)}>
        {t('ctl.spot')}
      </button>
      <button
        ref={gear}
        type="button"
        className={`digi-tool icon-btn icon-btn--sm cluster-gear${active > 0 ? ' cluster-gear--on' : ''}`}
        title={tip}
        aria-label={tip}
        aria-haspopup="true"
        aria-expanded={open}
        onClick={(e) => {
          // il pannello e' fisso rispetto alla finestra: cosi' non lo taglia il bordo della scheda
          const r = e.currentTarget.getBoundingClientRect();
          setPos({ top: r.bottom + 4, right: Math.max(4, window.innerWidth - r.right) });
          setOpen(!open);
        }}
      >
        <Icon name="gear" />
        {active > 0 ? <span className="cluster-gear-badge" data-testid="cluster-gear-badge">{active}</span> : null}
      </button>
      {open
        ? createPortal(
            <div className="cluster-pop" role="dialog" aria-label={t('cluster.pop.filters')} ref={pop} style={{ top: pos.top, right: pos.right }}>
              <div className="cluster-pop-title">{t('cluster.pop.servers')}</div>
              <p className={`cluster-pop-link${linked === 0 ? ' cluster-pop-link--down' : ''}`} role="status">
                {linked > 0 ? t('cluster.pop.serversOn', { n: linked, m: total }) : t('cluster.pop.serversOff')}
              </p>
              <hr className="cluster-pop-sep" />
              <div className="cluster-pop-title">{t('cluster.pop.filters')}</div>
              <div className="cluster-pop-filters" title={t('tip.cluster.filters')}>
                <FilterPickers filters={filters} change={change} />
              </div>
              <hr className="cluster-pop-sep" />
              <div className="cluster-pop-title">{t('cluster.pop.options')}</div>
              <div className="cluster-pop-opts">
                <ClusterOptionsFields
                  options={clusterOptions}
                  onChange={setClusterOptions}
                  section={(title, children) => (
                    <div key={title} className="cluster-pop-sec">
                      <div className="cluster-pop-sub">{title}</div>
                      {children}
                    </div>
                  )}
                />
              </div>
            </div>,
            document.body,
          )
        : null}
      {spotOpen ? <SpotDialog call={contest.call} dialHz={contest.dialHz} audioHz={contest.audioHz} modeName={contest.modeName} onClose={() => setSpotOpen(false)} /> : null}
    </div>
  );
}

/** Gli spot dei DX Cluster collegati, i piu' recenti per primi; un clic porta la radio sulla banda dello spot. */
function ClusterPanelInner({ onSpot, options, contest }: { onSpot?: SpotHandler; options?: ClusterOptions; contest?: ClusterContest } = {}) {
  const t = useT();
  const queryClient = useQueryClient();
  // Split DX (Impostazioni > DX Cluster): il clic che sintonizza uno spot con «UP 5», «QSX ...» mette la radio in split
  const splitDxOn = useSplitDxEnabled();
  // le DXpedition del calendario NG3K in onda oggi: i loro spot si evidenziano (stessa richiesta del pannello DXpedition, gia' in memoria)
  const dxpedQuery = useQuery({ queryKey: ['online-dxped'], queryFn: getDxped, staleTime: 10 * 60_000, retry: false });
  const day = today();
  const dxpedColor = useDxpedColor();
  const dxpedCalls = new Set((dxpedQuery.data?.dxped.items ?? []).filter((d) => dxpedState(d, day, 0) === 'active').map((d) => d.call.toUpperCase()));
  const status = useStatusPick(['dial_hz', 'mode', 'own_continent', 'de_grid']);
  const info = useQuery({ queryKey: ['station-info'], queryFn: getStationInfo, retry: false });
  const cluster = useQuery({ queryKey: ['dx-cluster'], queryFn: () => getClusterSpots(), retry: false, refetchInterval: 4000 });
  // lo Split DX acceso sulla radio (anche da un'altra finestra o dal telefono); il core lo spegne al cambio di frequenza, di banda o di modo
  // con lo Split DX spento nelle Impostazioni non si chiede nulla: il clic non lo accende mai
  const splitDx = useQuery({ queryKey: ['split-dx'], queryFn: getSplitDx, retry: false, refetchInterval: 4000, enabled: info.data?.rig_control === true && splitDxOn });
  // lo Split DX scritto nel commento di ogni spot, letto una volta sola per ogni lista arrivata (non a ogni ridisegno, per ogni riga)
  const spotList = cluster.data?.spots;
  const splits = useMemo(() => new Map((spotList ?? []).map((s) => [s.id, parseSpotSplit(s.comment, s.freq_khz, s.mode)] as const)), [spotList]);
  const [filters, setFilters] = useState<SpotFilters>(readFilters);
  const wishlist = useWishlist((s) => s.list);
  // ordine e larghezze delle colonne: si cambiano trascinando i titoli e restano ricordati su questo dispositivo (la chiave di sempre)
  const cols = useMovableColumns({ storageKey: CLUSTER_COLS_KEY, columns: CLUSTER_COLUMNS, defaultEm: CLUSTER_COL_EM, elastic: 'comment', hidden: options?.hidden });
  const [callMenu, setCallMenu] = useState<CallMenuState | null>(null);
  const closeCallMenu = useCallback(() => setCallMenu(null), []);

  const myBand = status && status.dial_hz > 0 ? bandOf(status.dial_hz) : null;
  // tutto quello che si vede nel cluster (DX e chi ha fatto lo spot) si carica in anticipo: al passaggio del mouse il riquadro e' gia' pronto
  const ownCall = cluster.data ? (cluster.data.callsign ?? cluster.data.config.callsign) : null;
  // gli spot nascosti del proprio nominativo (skimmer che ti sentono) non si caricano in anticipo e non fanno tornare la lista in cima
  const visibleSpots = useMemo(() => (cluster.data ? (filters.showOwn === true ? cluster.data.spots : withoutOwnSpots(cluster.data.spots, ownCall)) : []), [cluster.data, filters.showOwn, ownCall]);
  useEffect(() => {
    const visible = filterSpots(visibleSpots, filters, myBand, status?.own_continent);
    prefetchCallsigns(visible.flatMap((s) => [s.dx_call, s.spotter]));
  }, [visibleSpots, filters, myBand, status?.own_continent]);
  const change = (next: SpotFilters) => {
    setFilters(next);
    try {
      browserStorage()?.setItem(KEY, JSON.stringify({ bands: next.bands, modes: next.modes, spotters: next.spotters ?? [], newOnly: next.newOnly === true, showOwn: next.showOwn === true, hideSkimmers: next.hideSkimmers === true }));
    } catch {
      // senza archivio i filtri non si ricordano, ma la finestra funziona lo stesso
    }
  };

  // come Attivita' di banda: lo spot nuovo arriva in cima e la lista torna subito in cima per mostrarlo
  const body = useRef<HTMLTableSectionElement | null>(null);
  const newestSpot = visibleSpots[0]?.id ?? null;
  useEffect(() => {
    for (let el: HTMLElement | null = body.current; el && el !== document.body; el = el.parentElement) {
      const oy = getComputedStyle(el).overflowY;
      if ((oy === 'auto' || oy === 'scroll') && el.scrollHeight > el.clientHeight + 1) {
        el.scrollTop = 0;
        break;
      }
    }
  }, [newestSpot]);
  if (cluster.isError) return <p className="muted cluster-note">{t('set.loadError')}</p>;
  if (!cluster.data) return <p className="muted cluster-note">…</p>;
  const { config, servers, spots } = cluster.data;
  // il nominativo con cui si entra: quello dei dati di stazione (o, con un core vecchio, quello del cluster)
  const callsign = cluster.data.callsign ?? config.callsign;
  if (!config.enabled) {
    return (
      <div className="cluster-note">
        <p className="muted">{t('cluster.off')}</p>
        <a className="glass glass--link" href="#/impostazioni/cluster">
          {t('cluster.settings')}
        </a>
      </div>
    );
  }
  if (callsign === '') {
    return (
      <div className="cluster-note">
        <p className="muted">{t('cluster.noCall')}</p>
        <a className="glass glass--link" href="#/impostazioni/cluster">
          {t('cluster.settings')}
        </a>
      </div>
    );
  }

  const linked = servers.filter((s) => s.state === 'connected').length;
  // «solo nuovi»: gli spot che la lista dei desideri considera nuovi (paese, griglia, banda...)
  const shown = filterSpots(filters.showOwn === true ? spots : withoutOwnSpots(spots, callsign), filters, myBand, status?.own_continent).filter((s) => !filters.newOnly || wishReason(wishlist, s.dx_call, s.grid, s.country, s.band) !== null)
    // la rotella: gli spot piu' vecchi dei minuti scelti non si mostrano
    .filter((s) => !options || options.expireMin === 0 || spotAge(s) <= options.expireMin * 60);

  /** Il rotore gira verso lo spot: dal locatore dello spot, altrimenti dal centro del suo paese. */
  const pointRotor = async (spot: ClusterSpot) => {
    const from = status?.de_grid ? gridCenter(status.de_grid) : null;
    if (!from) {
      toast(t('cluster.rotor.noGrid'), 'error');
      return;
    }
    let to: Point | null = spot.grid ? gridCenter(spot.grid) : null;
    if (!to) {
      try {
        const d = await getDxcc(spot.dx_call);
        if (typeof d.lat === 'number' && typeof d.lon === 'number') to = { lat: d.lat, lon: d.lon };
      } catch {
        // senza paese conosciuto si avvisa qui sotto
      }
    }
    if (!to) {
      toast(t('cluster.rotor.noPos', { call: spot.dx_call }), 'error');
      return;
    }
    const az = normalizeAz(bearingDeg(from, to));
    try {
      await rotatorGoto(az);
      toast(t('cluster.rotor.going', { call: spot.dx_call, az: Math.round(az) }), 'info');
    } catch {
      toast(t('digi.run.rotorFail'), 'error');
    }
  };

  /** Il clic con lo Split DX: ricezione sullo spot (o dove la porta la pagina), trasmissione spostata sull'altro VFO, split acceso. */
  const tuneSplit = async (spot: ClusterSpot, split: SpotSplit) => {
    let rx = Math.round(spot.freq_khz * 1000);
    if (onSpot) {
      await onSpot(spot, true);
      rx = useStation.getState().status?.dial_hz ?? rx;
    }
    const tx = rx + Math.round(split.offsetKhz * 1000);
    const before = useStation.getState().status?.dial_hz;
    useStation.getState().patchStatus({ dial_hz: rx });
    try {
      const state = await postSplitDx(rx, tx);
      queryClient.setQueryData<SplitDx>(['split-dx'], state);
      toast(t('cluster.splitDx.on', { label: split.label, rx: formatMhz(rx), tx: formatMhz(tx) }), 'info');
    } catch (error) {
      if (before !== undefined && !onSpot) useStation.getState().revertStatus(['dial_hz'], { dial_hz: before });
      throw error;
    }
  };

  /**
   * Il clic che porta la radio sullo spot: il doppio clic, o il clic singolo con la rotella delle pagine PSK, RTTY e CW. E' sempre
   * un'azione sola e completa: con lo Split DX acceso, il CAT e un «UP» nel commento la radio va in split, altrimenti si sintonizza.
   */
  const tune = async (spot: ClusterSpot) => {
    // lo split serve il CAT: con la frequenza scritta a mano il clic sintonizza soltanto
    const split = splitDxOn && info.data?.rig_control === true ? (splits.get(spot.id) ?? null) : null;
    // il rotore gira anche se la radio non c'e' o non risponde
    if (options?.rotor) void pointRotor(spot);
    if (!info.data?.rig_control && !info.data?.manual_dial) {
      toast(t('cluster.noRig'), 'error');
      return;
    }
    // un cambio di frequenza spegne lo Split DX nel core: l'indicatore lo rilegge subito (con lo split acceso lo dice gia' la risposta)
    const reread = () => void queryClient.invalidateQueries({ queryKey: ['split-dx'] });
    const plain = async () => {
      await (onSpot ?? tuneSpot)(spot, false);
      reread();
    };
    try {
      // niente riga «Radio portata su…» sopra la tabella: si vede gia' sul display; gli errori in un avviso che sparisce
      if (!split) await plain();
      else {
        try {
          await tuneSplit(spot, split);
        } catch (error) {
          if (!(error instanceof ApiError && error.code === 'unsupported')) throw error;
          // il CAT non sa fare lo split (FT-991(A) con Link, Cat4OM senza split): la radio va almeno sullo spot, e l'avviso dice perche'
          toast(t('cluster.splitDx.unsupported', { why: error.detail ?? '' }), 'error');
          await plain();
        }
      }
    } catch (error) {
      reread();
      toast(error instanceof ApiError && error.code === 'unsupported' ? t('cluster.splitDx.unsupported', { why: error.detail ?? '' }) : replyErrorMessage(error, t), 'error');
    }
  };

  /** «Split DX: spegni». */
  const stopSplit = async () => {
    try {
      await deleteSplitDx();
      queryClient.setQueryData<SplitDx>(['split-dx'], { active: false });
      toast(t('cluster.splitDx.done'), 'info');
    } catch (error) {
      toast(replyErrorMessage(error, t), 'error');
    }
  };

  // le colonne che si vedono (la rotella delle pagine PSK, RTTY e CW ne puo' nascondere alcune), nell'ordine scelto
  const { visible } = cols;
  // la rotella delle pagine PSK, RTTY e CW puo' chiedere che basti un clic per sintonizzare: allora agisce solo il primo clic (il secondo
  // di un doppio clic ha `detail` 2) e il doppio clic non fa altro; altrimenti agisce solo il doppio clic. Una sola azione per gesto, mai
  // due richieste sovrapposte (prima il doppio clic rilanciava lo Split DX sopra lo split nell'audio del clic singolo: Tx a +2N kHz)
  const single = options?.click === 'single';

  /** Tasto destro sul nominativo (DX o chi l'ha segnalato): il menu con «Apri su QRZ.com». */
  const openCallMenu = (e: ReactMouseEvent<HTMLElement>, call: string) => {
    const clean = cleanCall(call);
    if (!clean) return;
    e.preventDefault();
    cols.closeMenu();
    setCallMenu(callMenuAt(e, clean));
  };

  // l'etichetta «UP 5» va nei Commenti; se la colonna e' nascosta (rotella delle pagine PSK, RTTY e CW), accanto al nominativo
  const tagColumn: ClusterColumn = visible.includes('comment') ? 'comment' : 'dx';
  /** L'etichetta dello Split DX letto nel commento («UP 5», «DN 2», «QSX 14.030»), con cosa fa il clic. */
  const splitTag = (s: ClusterSpot, c: ClusterColumn) => {
    if (c !== tagColumn) return null;
    const split = splits.get(s.id) ?? null;
    if (!split) return null;
    const shift = `${split.offsetKhz > 0 ? '+' : '−'}${String(Math.abs(split.offsetKhz))}`;
    // il gesto detto nel testo e' quello che agisce davvero: clic singolo (rotella delle pagine PSK, RTTY e CW) o doppio clic
    const tip = splitDxOn
      ? t(single ? 'cluster.splitDx.tagClick' : 'cluster.splitDx.tag', { shift, tx: formatMhz(Math.round(split.txKhz * 1000)) })
      : t(single ? 'cluster.splitDx.tagOffClick' : 'cluster.splitDx.tagOff', { label: split.label });
    return (
      <span className={`cluster-split${splitDxOn ? '' : ' cluster-split--off'}`} title={tip}>
        {split.label}
      </span>
    );
  };

  const cell =(c: ClusterColumn, s: ClusterSpot) => {
    switch (c) {
      case 'de':
        return (
          <td key={c} className="data cluster-de cl-c cl-c--de" title={isSkimmer(s.spotter) ? t('tip.cluster.skimmer', { age: spotAge(s) }) : `${spotAge(s)} s`} onContextMenu={(e) => openCallMenu(e, s.spotter)}>
            <CallsignTip call={s.spotter}>{s.spotter}</CallsignTip>
          </td>
        );
      case 'freq':
        return (
          <td key={c} className="cl-c cl-c--freq">
            <span className="cluster-freq data">{formatKhzWhole(s.freq_khz)}</span>
          </td>
        );
      case 'dx':
        return (
          <td key={c} className="cl-c cl-c--dx" onContextMenu={(e) => openCallMenu(e, s.dx_call)}>
            <CallsignTip call={s.dx_call}><strong className="data cluster-dx">{s.dx_call}</strong></CallsignTip>
            {splitTag(s, c)}
          </td>
        );
      case 'country': {
        // bandiera e nome nella stessa cella: la colonna si sposta tutta insieme
        const code = flagCode(s.country);
        return (
          <td key={c} className="cluster-country cl-c cl-c--country">
            {code ? <span className={`fi fi-${code} decode-flag`} aria-hidden="true" /> : null}
            {s.country ?? ''}
          </td>
        );
      }
      case 'mode':
        return <td key={c} className="data cluster-mode cl-c cl-c--mode">{s.mode ?? ''}</td>;
      case 'comment':
        return (
          // title vuoto: sulla cella Commenti non deve comparire il suggerimento lungo della riga («doppio clic per sintonizzare…»), solo il commento
          <td key={c} className="cluster-comment cl-c cl-c--comment" title="">
            {splitTag(s, c)}
            {/* la cella e' spesso stretta: al passaggio del mouse il commento intero */}
            <TextTip text={s.comment}>{s.comment}</TextTip>
          </td>
        );
      case 'time':
        return <td key={c} className="data cluster-utc cl-c cl-c--time">{s.time_utc.slice(0, 2)}:{s.time_utc.slice(2)}</td>;
    }
  };

  return (
    <div className="cluster" style={{ '--dxped-bg': dxpedColor, '--dxped-ink': inkFor(dxpedColor) } as CSSProperties}>
      {contest ? <ClusterContestHead contest={contest} filters={filters} setSearch={(search) => setFilters({ ...filters, search })} change={change} linked={linked} total={servers.length} /> : null}
      <div className={`cluster-bar${contest ? ' cluster-bar--ctw' : ''}`} title={contest ? undefined : t('tip.cluster.filters')}>
        {contest ? null : (
          <>
            <FilterPickers filters={filters} change={change} />
            <input type="search" title={t('tip.ui.search')} aria-label={t('cluster.filter.search')} placeholder={t('cluster.filter.search')} value={filters.search} onChange={(e) => setFilters({ ...filters, search: e.target.value })} />
          </>
        )}
        {contest ? null : (
          <span className={`cluster-link muted${linked === 0 ? ' cluster-link--down' : ''}`}>
            {linked > 0 ? t('cluster.linked', { n: linked, m: servers.length }) : t('cluster.nobody')}
          </span>
        )}
      </div>
      {splitDx.data?.active ? (
        <div className="cluster-splitdx" role="status" title={t('tip.cluster.splitDxActive', { rx: formatMhz(splitDx.data.rx_hz), tx: formatMhz(splitDx.data.tx_hz) })}>
          <strong className="data">{t('cluster.splitDx.active', { tx: formatMhz(splitDx.data.tx_hz) })}</strong>
          <button type="button" className="glass chip" onClick={() => void stopSplit()}>
            {t('cluster.splitDx.off')}
          </button>
        </div>
      ) : null}
      {spots.length === 0 ? (
        <p className="muted cluster-note">{t('cluster.waiting')}</p>
      ) : shown.length === 0 ? (
        <p className="muted cluster-note">{t('cluster.none')}</p>
      ) : (
        <table ref={cols.tableRef} className="cluster-table cluster-grid mv-grid" style={cols.tableStyle}>
          <MovableColGroup cols={cols} />
          <thead onContextMenu={cols.openMenu}>
            <tr>
              {visible.map((c, i) => {
                const tip = COL_TIP[c];
                return (
                  <MovableTh key={c} cols={cols} col={c} index={i} title={tip ? t(tip) : undefined}>
                    {t(COL_LABEL[c])}
                  </MovableTh>
                );
              })}
            </tr>
          </thead>
          <tbody ref={body}>
            {shown.map((s) => {
              const mine = s.band !== null && s.band === myBand;
              const wanted = wishReason(wishlist, s.dx_call, s.grid, s.country, s.band) !== null;
              const dxped = dxpedCalls.has(s.dx_call.toUpperCase());
              return (
                <tr
                  key={s.id}
                  className={`cluster-row${mine ? ' cluster-row--mine' : ''}${wanted ? ' cluster-row--wanted' : ''}${dxped ? ' cluster-row--dxped' : ''}`}
                  data-dxped={dxped || undefined}
                  title={t(single ? 'tip.cluster.rowClick' : 'tip.cluster.row', { spotter: s.spotter, server: s.server, freq: formatKhz(s.freq_khz) })}
                  onClick={
                    single
                      ? (e) => {
                          if (e.detail <= 1) void tune(s);
                        }
                      : undefined
                  }
                  onDoubleClick={single ? undefined : () => void tune(s)}
                >
                  {visible.map((c) => cell(c, s))}
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      <ColumnsMenu cols={cols} />
      <CallMenu menu={callMenu} onClose={closeCallMenu} />
    </div>
  );
}

/**
 * I comandi nella barra del titolo del pannello DX Cluster della pagina principale, come nella pagina PSK · RTTY · CW: «Spot DX» e la
 * rotella con le opzioni del cluster (le stesse, salvate una volta sola per tutte le pagine).
 */
export function ClusterHeadTools({ options, onChange }: { options: ClusterOptions; onChange(patch: Partial<ClusterOptions>): void }) {
  const t = useT();
  const status = useStatusPick(['dial_hz', 'mode', 'dx_call', 'rx_df']);
  const [spotOpen, setSpotOpen] = useState(false);
  const [optionsOpen, setOptionsOpen] = useState(false);
  return (
    <div className="dock-grip-extra dock-grip-extra--right" onPointerDown={(e) => e.stopPropagation()}>
      <button type="button" className="dock-mini" title={t('tip.cluster.spot')} onClick={() => setSpotOpen(true)}>
        {t('ctl.spot')}
      </button>
      <button type="button" className="dock-mini icon-btn icon-btn--sm" title={t('cop.tip')} aria-label={t('cop.tip')} onClick={() => setOptionsOpen(true)}>
        <Icon name="gear" />
      </button>
      {optionsOpen ? <ClusterOptionsDialog options={options} onChange={onChange} onClose={() => setOptionsOpen(false)} /> : null}
      {spotOpen ? <SpotDialog call={status?.dx_call ?? ''} dialHz={status?.dial_hz ?? 0} audioHz={status?.rx_df ?? 0} modeName={status?.mode ?? ''} onClose={() => setSpotOpen(false)} /> : null}
    </div>
  );
}

/** Senza proprieta': si ridisegna solo per i suoi dati, non ogni volta che si ridisegna la Stazione (piu' volte al secondo). */
export const ClusterPanel = memo(ClusterPanelInner);
