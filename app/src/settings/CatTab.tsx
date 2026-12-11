import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useMemo, useState } from 'react';
import {
  getHealth,
  ApiError,
  catProfile,
  connectCat,
  detectCat,
  disconnectCat,
  restoreHamlib,
  getCat,
  getCatModels,
  getCatPorts,
  putCat,
  searchCat4om,
  type Cat4omFoundGroup,
  type Cat4omFoundRadio,
  type Cat4omSearch,
  type CatCandidate,
  type CatConfig,
  type CatDetection,
  type CatHandshake,
  type CatMode,
  type CatPtt,
  type CatSnapshot,
  type CatSplit,
  type CatState,
} from '../api/client';
import { useT, type Key, type T } from '../i18n';
import { coreText } from '../lib/coreText';
import { BAUDS, applyCandidate, catIssue, catModesFor, filterModels, isSerialPort, modelForCandidate, modelLabel, parseCivText, sameCat, visibleFields } from '../lib/cat';
import { icomBaudWarning, presetApplied, presetFor, type RigPreset } from '../lib/rigPresets';
import { Check, Help, Row } from './common';
import { TxCheck } from './TxCheck';
import { TransverterGroup } from './TransverterGroup';
import { Actions, Cell, Cells, Field, Group, Message, Notes, Page } from './layout';
import { useAutosave } from './useAutosave';
import { selectSettingsTab } from '../lib/settingsWindow';
import { readSpotRadioMode, writeSpotRadioMode, writesSpotRadioMode } from '../lib/spotOptions';

const STATE_KEY: Record<CatState, Key> = {
  disconnected: 'cat.state.disconnected',
  connecting: 'cat.state.connecting',
  connected: 'cat.state.connected',
  reconnecting: 'cat.state.reconnecting',
  error: 'cat.state.error',
};

const LED: Record<CatState, string> = { disconnected: '', connecting: 'led--testing', connected: 'led--ok', reconnecting: 'led--testing', error: 'led--fail' };

const HANDSHAKES: ReadonlyArray<[CatHandshake, Key]> = [
  ['default', 'cat.default'],
  ['none', 'cat.handshake.none'],
  ['xonxoff', 'cat.handshake.xonxoff'],
  ['hardware', 'cat.handshake.hardware'],
];
const PTTS: ReadonlyArray<[CatPtt, Key]> = [
  ['cat', 'cat.ptt.cat'],
  ['dtr', 'cat.ptt.dtr'],
  ['rts', 'cat.ptt.rts'],
  ['vox', 'cat.ptt.vox'],
];
const SPLITS: ReadonlyArray<[CatSplit, Key]> = [
  ['none', 'cat.split.none'],
  ['rig', 'cat.split.rig'],
  ['emulate', 'cat.split.emulate'],
];
/** Il nome mostrato di ogni scelta del modo scritto nella radio (con i nomi della radio: DATA-U, CW-L...). */
const MODE_LABEL: Record<CatMode, Key> = {
  none: 'cat.catmode.none',
  usb: 'cat.catmode.usb',
  data: 'cat.catmode.data',
  lsb: 'cat.catmode.lsb',
  data_lsb: 'cat.catmode.data_lsb',
  cw: 'cat.catmode.cw',
  cw_r: 'cat.catmode.cw_r',
  rtty: 'cat.catmode.rtty',
  rtty_r: 'cat.catmode.rtty_r',
  fm: 'cat.catmode.fm',
  data_fm: 'cat.catmode.data_fm',
};

function errorText(error: unknown, t: T): string {
  if (error instanceof ApiError) {
    if (error.code === 'local_only') return t('cat.err.local_only');
    if (error.code === 'no_such_profile') return t('cat.err.profile');
    if (error.code === 'bad_name') return t('cat.err.name');
    if (error.code === 'write_failed') return t('cat.err.write');
    if (error.detail) return coreText(error.detail, t);
    if (error.code.startsWith('bad_')) return t('cat.invalid');
  }
  return t('cat.err.generic');
}

function lineValue(v: boolean | null): string {
  return v === null ? 'auto' : v ? 'high' : 'low';
}

function lineFrom(text: string): boolean | null {
  return text === 'auto' ? null : text === 'high';
}

/** Stato del collegamento: led, testo, e se collegata frequenza, modo e PTT letti dalla radio. */
function Status({ snap }: { snap: CatSnapshot }) {
  const t = useT();
  const { status } = snap;
  const rig = status.rig;
  return (
    <>
      <p role="status" className="cat-state sx-message">
        <span className={`led ${LED[status.state]}`} aria-hidden="true" /> <strong>{t(STATE_KEY[status.state])}</strong>
        {status.message ? ` — ${coreText(status.message, t)}` : ''}
      </p>
      {status.state === 'connected' && rig ? (
        <Cells min={12}>
          {/* la frequenza come la legge la radio: con il transverter acceso e' la IF (display e log mostrano quella operativa) */}
          <Row name={snap.config.transverter?.enabled ? t('cat.xvtr.freqIf') : t('cat.freq')}>{rig.frequency_hz === null ? '—' : `${(rig.frequency_hz / 1000).toFixed(3)} kHz`}</Row>
          <Row name={t('cat.radiomode')}>{rig.mode ?? '—'}</Row>
          <Row name={t('cat.ptt.state')}>
            {rig.ptt ? t('cat.ptt.on') : t('cat.ptt.off')}
            {rig.ptt_blocked ? ` (${t('cat.ptt.blocked')})` : ''}
          </Row>
          {rig.failures > 0 ? <Message kind="muted">{t('cat.failures', { n: rig.failures })}</Message> : null}
        </Cells>
      ) : null}
    </>
  );
}

/** Le radio rilevate dal sistema (passivo): ognuna si porta nella bozza con «Usa», senza cambiare nulla finche' non si applica. */
function Detected({ detection, onUse }: { detection: CatDetection; onUse(c: CatCandidate): void }) {
  const t = useT();
  if (detection.candidates.length === 0) return <p className="muted">{t('cat.detected.none')}</p>;
  return (
    <ul className="cat-detected" aria-label={t('cat.detected')}>
      {detection.candidates.map((c) => (
        <li key={`${c.device_key}:${c.cat_port}`}>
          <div>
            <strong>{coreText(c.rig_label, t)}</strong> — {c.cat_port}
            {c.baud ? `, ${c.baud} baud` : ''} <span className="muted">({t('cat.detected.confidence', { n: c.confidence })})</span>
            <div className="muted">{coreText(c.evidence, t)}</div>
            {c.is_radio && c.rig_token === '' ? <div className="muted">{t('cat.detected.manual')}</div> : null}
            {c.audio_input ? <div className="muted">{t('cat.detected.audio', { name: c.audio_input })}</div> : null}
          </div>
          <button type="button" className="glass" onClick={() => onUse(c)}>
            {t('cat.detected.use')}
          </button>
        </li>
      ))}
    </ul>
  );
}

/** Lo stato di una radio di Cat4OM (`connectionStatus`, insieme aperto: un valore nuovo si mostra com'e'). */
const CAT4OM_STATUS: Record<string, Key> = {
  connected: 'cat.cat4om.st.connected',
  disconnected: 'cat.cat4om.st.disconnected',
  connecting: 'cat.cat4om.st.connecting',
  reconnecting: 'cat.cat4om.st.connecting',
  no_response: 'cat.cat4om.st.noResponse',
  stopped: 'cat.cat4om.st.stopped',
  unknown: 'cat.cat4om.st.unknown',
};

const sameName = (written: string | undefined, ...names: string[]) => {
  const w = (written ?? '').trim().toLowerCase();
  return w !== '' && names.some((n) => n.toLowerCase() === w);
};

/** I gruppi e le radio di Cat4OM trovati da «Cerca»: «Usa» scrive gruppo e radio nella bozza (si applicano da soli, come ogni modifica). */
function Cat4omFound({ found, config, onUse }: { found: Cat4omSearch; config: CatConfig; onUse(g: Cat4omFoundGroup, r: Cat4omFoundRadio): void }) {
  const t = useT();
  return (
    <div className="cat-cat4om-found" role="region" aria-label={t('cat.cat4om.found')}>
      {found.management_error ? <Message kind="muted">{coreText(found.management_error, t)}</Message> : null}
      {found.groups.length === 0 ? <p className="muted">{t('cat.cat4om.found.none')}</p> : null}
      {found.groups.map((g) => {
        const where = [g.running ? t('cat.cat4om.group.running', { port: g.control }) : t('cat.cat4om.group.stopped')];
        if (g.manual) where.push(t('cat.cat4om.group.manual'));
        if (g.audio) where.push(t('cat.cat4om.audio'));
        const groupChosen = (config.cat4om_group ?? '').trim() === '' || sameName(config.cat4om_group, g.id, g.name);
        return (
          <div key={`${g.id}|${g.control}`}>
            <p>
              <strong>{g.name || g.id || g.control}</strong>
              {g.id && g.name && g.id !== g.name ? ` (${g.id})` : ''} <span className="muted">— {where.join(' · ')}</span>
            </p>
            {g.error ? <Message kind="alert">{coreText(g.error, t)}</Message> : null}
            {g.id && g.radios.length === 0 && !g.error ? <p className="muted">{t('cat.cat4om.found.noRadios')}</p> : null}
            {g.id && g.radios.length > 0 ? (
              <ul className="cat-detected">
                {g.radios.map((r) => {
                  const chosen = groupChosen && sameName(config.cat4om_radio, r.id, r.name);
                  const status = CAT4OM_STATUS[r.status];
                  const audio = [r.audio_rx ? 'RX' : '', r.audio_tx ? 'TX' : ''].filter(Boolean).join('/');
                  return (
                    <li key={r.id}>
                      <div>
                        <strong>{r.name}</strong>
                        {r.name !== r.id ? <span className="muted"> ({r.id})</span> : null}
                        {r.model ? ` — ${r.model}` : ''}
                        <div className="muted">
                          {status ? t(status) : r.status}
                          {r.claimed_by ? ` · ${t('cat.cat4om.claimed', { by: r.claimed_by })}` : ''}
                          {audio ? ` · ${t('cat.cat4om.audio')} ${audio}` : ''}
                        </div>
                      </div>
                      <button type="button" className={`glass${chosen ? ' glass--on' : ''}`} aria-pressed={chosen} onClick={() => onUse(g, r)}>
                        {chosen ? t('cat.cat4om.inUse') : t('cat.cat4om.use')}
                      </button>
                    </li>
                  );
                })}
              </ul>
            ) : null}
          </div>
        );
      })}
    </div>
  );
}

/** Le impostazioni consigliate per una radio nota: cosa mettere in Aurora (con il pulsante che le scrive), nella radio e in Audio. */
function Preset({ preset, config, onApply }: { preset: RigPreset; config: CatConfig; onApply(): void }) {
  const t = useT();
  const a = preset.aurora;
  const done = presetApplied(config, preset);
  return (
    <Group title={t('cat.preset.title')} span={2}>
      <Cells min={16} className="cat-preset-cells">
        <Cell label={t('cat.preset.aurora')} hint={t('tip.cat.preset')}>
          <ul className="cat-preset">
            {a.baud ? <li>{t('cat.baud')}: {a.baud}</li> : null}
            {a.ptt ? <li>{t('cat.ptt.method')}: {a.ptt.toUpperCase()}</li> : null}
            {preset.civFactory !== undefined ? <li>{t('cat.civ')}: {t('cat.preset.civ', { n: `${preset.civFactory} = ${preset.civFactory.toString(16).toUpperCase()}h` })}</li> : null}
            {a.force_dtr === undefined && a.force_rts === undefined ? <li>{t('cat.preset.lines')}</li> : null}
          </ul>
        </Cell>
        <Cell label={t('cat.preset.radio')}>
          <ul className="cat-preset">
            {preset.radio.map((v) => (
              <li key={v}>{v}</li>
            ))}
          </ul>
          {preset.generic ? <p className="muted">{t('cat.preset.generic')}</p> : null}
        </Cell>
        <Cell label={t('cat.preset.audio')}>
          <p>{t(preset.audio === 'codec' ? 'cat.preset.codec' : 'cat.preset.external')}</p>
          {/* passa alla scheda Audio della stessa finestra Impostazioni (un semplice collegamento non la cambiava) */}
          <button type="button" className="cat-preset-open" onClick={() => selectSettingsTab('audio')}>
            {t('cat.preset.openAudio')}
          </button>
        </Cell>
      </Cells>
      <Actions>
        {done ? (
          <span className="muted">{t('cat.preset.done')}</span>
        ) : (
          <button type="button" className="glass" onClick={onApply}>
            {t('cat.preset.apply')}
          </button>
        )}
      </Actions>
    </Group>
  );
}

/** I riquadri della scheda Radio: collegamento, PTT, split, lettura, profili, prova, condivisione. Si mettono nella griglia di una pagina. */
export function CatGroups({ part = 'all' }: { part?: 'all' | 'link' | 'profiles' } = {}) {
  const t = useT();
  const health = useQuery({ queryKey: ['health'], queryFn: getHealth, retry: false, staleTime: Infinity });
  const windows = (health.data?.os ?? 'windows') === 'windows';
  const client = useQueryClient();
  const snap = useQuery({ queryKey: ['cat'], queryFn: getCat, retry: false, refetchInterval: 1500 });
  const [draft, setDraft] = useState<CatConfig | null>(null);
  const [search, setSearch] = useState('');
  const [note, setNote] = useState('');
  const [problem, setProblem] = useState('');
  const [profileName, setProfileName] = useState('');
  const [picked, setPicked] = useState('');
  const [detection, setDetection] = useState<CatDetection | null>(null);
  const [cat4omFound, setCat4omFound] = useState<Cat4omSearch | null>(null);
  const [spotRadioMode, setSpotRadioMode] = useState(readSpotRadioMode);

  const config: CatConfig | null = draft ?? snap.data?.config ?? null;
  const hamlib = config?.backend === 'hamlib';
  const models = useQuery({ queryKey: ['cat-models'], queryFn: getCatModels, retry: false, staleTime: Infinity, enabled: hamlib });
  const ports = useQuery({ queryKey: ['cat-ports'], queryFn: getCatPorts, retry: false, staleTime: 30_000, enabled: hamlib });

  // il nome del profilo proposto segue quello caricato
  const active = snap.data?.active_profile ?? '';
  useEffect(() => {
    setProfileName(active);
    setPicked(active);
  }, [active]);

  const dirty = draft !== null && snap.data !== undefined && !sameCat(draft, snap.data.config);
  const issue = config ? catIssue(config) : null;

  const done = (message: string) => {
    setProblem('');
    setNote(message);
    void client.invalidateQueries({ queryKey: ['cat'] });
  };
  const failed = (e: unknown) => {
    setNote('');
    setProblem(errorText(e, t));
  };

  const apply = useMutation({
    mutationFn: (c: CatConfig) => putCat(c),
    onSuccess: () => {
      setDraft(null);
      done(t('cat.applied'));
    },
    onError: failed,
  });
  // le due caselle semplici (collega all'avvio, leggi anche gli altri dati) si salvano subito, da sole: non restano in attesa di «Applica»
  // (altrimenti uscendo dalla pagina si perdevano). Si salva solo quella voce sul valore gia' applicato; le altre modifiche restano in bozza.
  const saveNow = useMutation({
    mutationFn: (change: Partial<CatConfig>) => {
      if (!snap.data) return Promise.reject(new Error('cat_not_loaded'));
      return putCat({ ...snap.data.config, ...change });
    },
    onSuccess: () => done(t('cat.applied')),
    onError: failed,
  });
  // la configurazione valida si applica da sola, dopo una pausa (la radio si ricollega una volta) e uscendo dalla scheda
  useAutosave(dirty && issue === null && draft ? draft : null, dirty, (v) => apply.mutate(v), (v) => void putCat(v).catch(() => undefined), 1500);
  const connect = useMutation({
    // con modifiche in sospeso si applicano prima: si collega sempre cio' che si vede
    mutationFn: async () => {
      if (draft && dirty) await putCat(draft);
      return connectCat();
    },
    onSuccess: () => {
      setDraft(null);
      done('');
    },
    onError: failed,
  });
  const disconnect = useMutation({ mutationFn: () => disconnectCat(), onSuccess: () => done(''), onError: failed });
  // Hamlib sparito (di solito l'antivirus): lo si riscarica dal pacchetto ufficiale, con controllo dell'impronta
  const restore = useMutation({ mutationFn: () => restoreHamlib(), onSuccess: () => done(t('cat.restore.done')), onError: failed });
  const profile = useMutation({
    mutationFn: ({ action, name }: { action: 'save' | 'load' | 'new' | 'delete'; name?: string }) => catProfile(action, name),
    onSuccess: (_, { action }) => {
      if (action !== 'save') setDraft(null);
      done(t(({ save: 'cat.profile.saved', load: 'cat.profile.loaded', new: 'cat.profile.created', delete: 'cat.profile.deleted' } as const)[action]));
    },
    onError: failed,
  });
  const detect = useMutation({
    mutationFn: () => detectCat(),
    onSuccess: (d) => {
      setProblem('');
      setDetection(d);
    },
    onError: failed,
  });

  // «Cerca» di Cat4OM: con i valori scritti nella pagina (anche non ancora applicati), senza toccare il collegamento in uso
  const cat4omSearch = useMutation({
    mutationFn: (c: CatConfig) => searchCat4om({ management: c.cat4om_management ?? '', address: c.cat4om_address ?? '', key: c.cat4om_key ?? '' }),
    onSuccess: (found) => {
      setProblem('');
      setNote('');
      setCat4omFound(found);
    },
    onError: (e) => {
      setCat4omFound(null);
      failed(e);
    },
  });

  const modelList = useMemo(() => models.data ?? [], [models.data]);
  const shown = useMemo(() => {
    // in ordine di marca e di numero (IC-703, IC-705, IC-706, IC-7000...), non per codice di Hamlib: cercando una marca la radio si trova scorrendo
    const found = filterModels(modelList, search).sort((a, b) => modelLabel(a).localeCompare(modelLabel(b), undefined, { numeric: true, sensitivity: 'base' }));
    const current = config ? modelList.find((m) => m.id === config.model) : undefined;
    return current && !found.some((m) => m.id === current.id) ? [current, ...found] : found;
  }, [modelList, search, config]);

  if (snap.isError) return <p className="notice sx-span-3">{t('set.loadError')}</p>;
  if (!snap.data || !config) return <p className="muted sx-span-3">{t('set.loading')}</p>;
  const set = (change: Partial<CatConfig>) => setDraft({ ...config, ...change });
  const fields = visibleFields(config, modelList.find((m) => m.id === config.model));
  const busy = apply.isPending || connect.isPending || disconnect.isPending;
  const state = snap.data.status.state;
  const active_ = state === 'connected' || state === 'connecting' || state === 'reconnecting';
  const preset = hamlib ? presetFor(config.rig_name) : undefined;
  // Cat4OM: gruppo e porta Control trovati dalla scoperta (suggeriti nei campi lasciati vuoti)
  const discovered = snap.data.status.backend === 'cat4om' && snap.data.status.cat4om?.discovered ? snap.data.status.cat4om : undefined;
  // l'audio in rete di Cat4OM scelto nella scheda Audio non va (comando della radio, frequenza, dispositivo...): lo dice il core
  const cat4omAudioProblem = snap.data.status.backend === 'cat4om' ? (snap.data.status.cat4om?.audio_error ?? '') : '';
  // un gruppo trovato dalla gestione si collega con la scoperta: la porta Control scritta a mano (di un altro gruppo) si toglie
  const pickCat4om = (g: Cat4omFoundGroup, r: Cat4omFoundRadio) => {
    set({ cat4om_group: g.id, cat4om_radio: r.id, ...(g.manual ? {} : { cat4om_address: '' }) });
    setProblem('');
    setNote(t('cat.cat4om.picked', { group: g.id, radio: r.id }));
  };
  const useCandidate = (c: CatCandidate) => {
    setDraft(applyCandidate(config, c, modelForCandidate(modelList, c)));
    setNote(t('cat.detected.pick'));
  };

  const link = (
    <Group title={t('cat.grp.link')} span={2}>
      {/* OmniRig scelto ma non installato: lo si dice subito, con il consiglio di usare Hamlib (gia' incluso) */}
      {config.backend === 'omnirig' && snap.data.status.omnirig_found === false ? (
        <Message kind="alert">
          {t('cat.omnirig.missing')}
        </Message>
      ) : null}
      {/* «Nessuno» non manda nessun PTT: chi vuole solo RTS o DTR senza CAT (come «Rig: None» di JTDX) usa Hamlib con il modello Dummy */}
      {config.backend === 'none' ? (
        <Message>
          {t('cat.pttonly.hint')}{' '}
          <button
            type="button"
            className="btn"
            onClick={() => {
              const dummy = modelList.find((m) => m.id === 1);
              set({ backend: 'hamlib', model: 1, rig_name: dummy ? modelLabel(dummy) : 'Hamlib Dummy', ptt: config.ptt === 'dtr' ? 'dtr' : 'rts' });
              setNote(t('cat.pttonly.done'));
            }}
          >
            {t('cat.pttonly.set')}
          </button>
        </Message>
      ) : null}
      {hamlib && !snap.data.status.rigctld_found ? (
        <Message kind="alert">
          {t('cat.missing')}
          {windows ? (
            <>
              {' '}
              <button type="button" className="btn" disabled={restore.isPending} onClick={() => restore.mutate()}>
                {restore.isPending ? t('cat.restore.busy') : t('cat.restore')}
              </button>
            </>
          ) : null}
        </Message>
      ) : null}
      <Cells min={17} className="cat-link">
        <Field label={t('cat.backend')} className="cat-w-l" hint={t('tip.cat.backend')}>
          <select value={config.backend} onChange={(e) => set({ backend: e.target.value as CatConfig['backend'] })}>
            <option value="hamlib">{t('cat.backend.hamlib')}</option>
            {/* OmniRig e' un programma di Windows: su Linux non si propone (se era gia' scelto resta visibile per cambiarlo) */}
            {windows || config.backend === 'omnirig' ? <option value="omnirig">{t('cat.backend.omnirig')}{snap.data.status.omnirig_found === false ? `  ·  ${t('cat.omnirig.absent')}` : ''}</option> : null}
            <option value="tci">{t('cat.backend.tci')}</option>
            <option value="ft991link">{t('cat.backend.ft991link')}</option>
            <option value="cat4om">{t('cat.backend.cat4om')}</option>
            <option value="hrd">{t('cat.backend.hrd')}</option>
            <option value="none">{t('cat.backend.none')}</option>
          </select>
        </Field>
        {fields.tci ? (
          <Field label={t('cat.tci.address')} className="cat-w-l" hint={t('tip.cat.tci.address')}>
            <input
              type="text"
              value={config.tci_address ?? ''}
              spellCheck={false}
              autoComplete="off"
              placeholder="127.0.0.1:40001"
              onChange={(e) => set({ tci_address: e.target.value.trim() })}
            />
          </Field>
        ) : null}
        {fields.tci ? (
          <Field label={t('cat.tci.receiver')} className="cat-w-s" hint={t('tip.cat.tci.receiver')}>
            <select value={config.tci_receiver ?? 0} onChange={(e) => set({ tci_receiver: Number(e.target.value) })}>
              <option value={0}>RX1</option>
              <option value={1}>RX2</option>
            </select>
          </Field>
        ) : null}
        {config.backend === 'omnirig' ? (
          <Field label={t('cat.omnirig.rig')} className="cat-w-s" hint={t('tip.cat.omnirig.rig')}>
            <select value={config.omnirig_rig ?? 1} onChange={(e) => set({ omnirig_rig: Number(e.target.value) })}>
              <option value={1}>Rig 1</option>
              <option value={2}>Rig 2</option>
            </select>
          </Field>
        ) : null}
        {fields.ft991 ? (
          <Field label={t('cat.ft991.address')} className="cat-w-l" hint={t('tip.cat.ft991.address')}>
            <input
              type="text"
              value={config.ft991_address ?? ''}
              spellCheck={false}
              autoComplete="off"
              placeholder="127.0.0.1:50001"
              onChange={(e) => set({ ft991_address: e.target.value.trim() })}
            />
          </Field>
        ) : null}
        {fields.hrd ? (
          <>
            <Field label={t('cat.hrd.host')} className="cat-w-m" hint={t('tip.cat.hrd.host')}>
              <input
                type="text"
                value={config.hrd_host ?? ''}
                spellCheck={false}
                autoComplete="off"
                placeholder="127.0.0.1"
                onChange={(e) => set({ hrd_host: e.target.value.trim() })}
              />
            </Field>
            <Field label={t('cat.hrd.port')} className="cat-w-s" hint={t('tip.cat.hrd.port')}>
              <input
                type="number"
                min={1}
                max={65535}
                value={config.hrd_port ?? 7809}
                placeholder="7809"
                onChange={(e) => set({ hrd_port: Number(e.target.value) })}
              />
            </Field>
            <Field label={t('cat.hrd.radio')} className="cat-w-m" hint={t('tip.cat.hrd.radio')}>
              <input
                type="text"
                value={config.hrd_radio ?? ''}
                spellCheck={false}
                autoComplete="off"
                placeholder={t('cat.hrd.firstRadio')}
                onChange={(e) => set({ hrd_radio: e.target.value.trim() })}
              />
            </Field>
          </>
        ) : null}
        {fields.cat4om ? (
          <>
            {/* come Decodium: dalla gestione (17300) Aurora trova il gruppo e la sua porta Control; i campi vuoti = scoperta automatica */}
            <Field label={t('cat.cat4om.management')} className="cat-w-l" hint={t('tip.cat.cat4om.management')}>
              <input
                type="text"
                value={config.cat4om_management ?? ''}
                spellCheck={false}
                autoComplete="off"
                placeholder="127.0.0.1:17300"
                onChange={(e) => set({ cat4om_management: e.target.value.trim() })}
              />
            </Field>
            <Field label={t('cat.cat4om.group')} className="cat-w-m" hint={t('tip.cat.cat4om.group')}>
              <input
                type="text"
                value={config.cat4om_group ?? ''}
                spellCheck={false}
                autoComplete="off"
                placeholder={discovered?.group ? t('cat.cat4om.autoFound', { value: discovered.group }) : t('cat.cat4om.auto')}
                onChange={(e) => set({ cat4om_group: e.target.value })}
              />
            </Field>
            <Field label={t('cat.cat4om.address')} className="cat-w-l" hint={t('tip.cat.cat4om.address')}>
              <input
                type="text"
                value={config.cat4om_address ?? ''}
                spellCheck={false}
                autoComplete="off"
                placeholder={discovered?.control ? t('cat.cat4om.autoFound', { value: discovered.control }) : t('cat.cat4om.auto')}
                onChange={(e) => set({ cat4om_address: e.target.value.trim() })}
              />
            </Field>
            <Field label={t('cat.cat4om.key')} className="cat-w-m" hint={t('tip.cat.cat4om.key')}>
              <input
                type="password"
                value={config.cat4om_key ?? ''}
                spellCheck={false}
                autoComplete="off"
                onChange={(e) => set({ cat4om_key: e.target.value })}
              />
            </Field>
            <Field label={t('cat.cat4om.radio')} className="cat-w-m" hint={t('tip.cat.cat4om.radio')}>
              <input
                type="text"
                value={config.cat4om_radio ?? ''}
                spellCheck={false}
                autoComplete="off"
                placeholder={t('cat.cat4om.firstRadio')}
                onChange={(e) => set({ cat4om_radio: e.target.value.trim() })}
              />
            </Field>
            <Cell hint={t('tip.cat.cat4om.search')}>
              <button type="button" className="glass" disabled={cat4omSearch.isPending} onClick={() => cat4omSearch.mutate(config)}>
                {cat4omSearch.isPending ? t('cat.cat4om.searching') : t('cat.cat4om.search')}
              </button>
            </Cell>
          </>
        ) : null}
        {fields.rig ? (
          <>
            <Field label={t('cat.rig.search')} className="cat-w-m" hint={t('tip.cat.rig.search')}>
              <input type="search" value={search} onChange={(e) => setSearch(e.target.value)} />
              {/* i risultati sotto la casella: il menu «Radio» accanto puo' finire fuori dallo schermo e la ricerca sembrava non fare niente */}
              {search.trim() !== '' ? (
                <ul className="cat-search-results">
                  {shown.map((m) => (
                    <li key={m.id}>
                      <button
                        type="button"
                        className={`glass chip${m.id === config.model ? ' glass--on' : ''}`}
                        aria-pressed={m.id === config.model}
                        onClick={() => {
                          set({ model: m.id, rig_name: modelLabel(m) });
                          setSearch('');
                        }}
                      >
                        {modelLabel(m)}
                      </button>
                    </li>
                  ))}
                  {shown.length === 0 ? <li className="muted">—</li> : null}
                </ul>
              ) : null}
            </Field>
            <Field label={t('cat.rig')} className="cat-w-l" hint={t('tip.cat.rig')}>
              <select
                value={config.model}
                onChange={(e) => {
                  const m = modelList.find((x) => x.id === Number(e.target.value));
                  set({ model: m?.id ?? 0, rig_name: m ? modelLabel(m) : '' });
                }}
              >
                <option value={0}>{t('cat.rig.none')}</option>
                {shown.map((m) => (
                  <option key={m.id} value={m.id}>
                    {modelLabel(m)}
                  </option>
                ))}
              </select>
            </Field>
          </>
        ) : null}
        {fields.port ? (
          <Field label={t('cat.port')} className="cat-w-l" hint={t('tip.cat.port')}>
            {/* le porte trovate si scelgono dall'elenco; si puo' anche scrivere un indirizzo di rete (127.0.0.1:4532 per «Hamlib NET rigctl», flrig, un rigctld di un altro programma) */}
            <input
              type="text"
              list="cat-ports"
              value={config.port}
              spellCheck={false}
              autoComplete="off"
              placeholder={t('cat.port.placeholder')}
              onChange={(e) => set({ port: e.target.value.trim() })}
            />
          </Field>
        ) : null}
        {config.backend === 'hamlib' ? (
          <Cell>
            <button
              type="button"
              className="glass chip cat-external"
              title={t('tip.cat.external')}
              onClick={() => {
                // il modello 2 di Hamlib e' «NET rigctl»: Aurora non apre la COM, parla con un rigctld gia' acceso (di chi vuole il suo Hamlib per primo)
                const net = modelList.find((m) => m.id === 2);
                set({
                  model: 2,
                  rig_name: net ? modelLabel(net) : 'NET rigctl',
                  port: config.port !== '' && !isSerialPort(config.port) ? config.port : '127.0.0.1:4532',
                  share_enabled: false,
                });
              }}
            >
              {t('cat.external')}
            </button>
          </Cell>
        ) : null}
        {fields.port && fields.baud ? (
          <Field label={t('cat.baud')} className="cat-w-s" hint={t('tip.cat.baud')}>
            <select value={config.baud} onChange={(e) => set({ baud: Number(e.target.value) })}>
              <option value={0}>{t('cat.default')}</option>
              {BAUDS.map((b) => (
                <option key={b} value={b}>
                  {b}
                </option>
              ))}
            </select>
          </Field>
        ) : null}
        {fields.serial ? (
          <>
            <Field label={t('cat.databits')} className="cat-w-s" hint={t('tip.cat.databits')}>
              <select value={config.data_bits} onChange={(e) => set({ data_bits: Number(e.target.value) })}>
                <option value={0}>{t('cat.default')}</option>
                <option value={7}>7</option>
                <option value={8}>8</option>
              </select>
            </Field>
            <Field label={t('cat.stopbits')} className="cat-w-s" hint={t('tip.cat.stopbits')}>
              <select value={config.stop_bits} onChange={(e) => set({ stop_bits: Number(e.target.value) })}>
                <option value={0}>{t('cat.default')}</option>
                <option value={1}>1</option>
                <option value={2}>2</option>
              </select>
            </Field>
            <Field label={t('cat.handshake')} className="cat-w-m" hint={t('tip.cat.handshake')}>
              <select value={config.handshake} onChange={(e) => set({ handshake: e.target.value as CatHandshake })}>
                {HANDSHAKES.map(([v, k]) => (
                  <option key={v} value={v}>
                    {t(k)}
                  </option>
                ))}
              </select>
            </Field>
            <Field label={t('cat.dtr')} className="cat-w-m" hint={t('tip.cat.line')}>
              <select value={lineValue(config.force_dtr)} onChange={(e) => set({ force_dtr: lineFrom(e.target.value) })}>
                <option value="auto">{t('cat.line.auto')}</option>
                <option value="high">{t('cat.line.high')}</option>
                <option value="low">{t('cat.line.low')}</option>
              </select>
            </Field>
            <Field label={t('cat.rts')} className="cat-w-m" hint={t('tip.cat.line')}>
              <select value={lineValue(config.force_rts)} onChange={(e) => set({ force_rts: lineFrom(e.target.value) })}>
                <option value="auto">{t('cat.line.auto')}</option>
                <option value="high">{t('cat.line.high')}</option>
                <option value="low">{t('cat.line.low')}</option>
              </select>
            </Field>
            {fields.civ ? (
              <Field label={t('cat.civ')} className="cat-w-s" hint={t('tip.cat.civ')}>
                <CivInput value={config.civ_address} onChange={(v) => set({ civ_address: v })} />
                {/* i manuali Icom danno l'indirizzo in esadecimale (IC-7100: 88h = 136): chi scrive 88 qui mette 58h e la radio non risponde */}
                {config.civ_address > 0 && parseInt(String(config.civ_address), 16) <= 255 ? (
                  <small className="cat-civ-hex" role="note">
                    {t('cat.civ.hex', { dec: config.civ_address, hex: config.civ_address.toString(16).toUpperCase(), asDec: parseInt(String(config.civ_address), 16) })}{' '}
                    <button type="button" className="glass" onClick={() => set({ civ_address: parseInt(String(config.civ_address), 16) })}>
                      {t('cat.civ.useHex', { asDec: parseInt(String(config.civ_address), 16), dec: config.civ_address })}
                    </button>
                  </small>
                ) : null}
              </Field>
            ) : null}
          </>
        ) : null}
        {fields.port ? (
          <Cell>
            <button type="button" className="glass" onClick={() => void ports.refetch()}>
              {t('cat.ports.refresh')}
            </button>
          </Cell>
        ) : null}
      </Cells>
      {fields.cat4om && cat4omFound ? <Cat4omFound found={cat4omFound} config={config} onUse={pickCat4om} /> : null}
      {fields.cat4om && cat4omAudioProblem ? (
        <Message kind="alert">
          {t('cat.cat4om.audioProblem')} {coreText(cat4omAudioProblem, t)}
        </Message>
      ) : null}
      {fields.cat4om ? <Message kind="muted">{t('cat.cat4om.audioHint')}</Message> : null}
      {fields.hrd ? <Message kind="muted">{t('cat.hrd.hint')}</Message> : null}
      {fields.rig ? <Message kind="muted">{models.isLoading ? t('cat.rig.loading') : models.isError ? t('cat.rig.failed') : t('cat.rig.count', { n: modelList.length })}</Message> : null}
      <datalist id="cat-ports">
        {(ports.data ?? []).filter((p) => !p.virtual || p.virtual_kind === 'vspe' || p.virtual_kind === 'com0com').map((p) => (
          <option key={p.port} value={p.port}>
            {p.virtual_kind === 'vspe' ? `${t('cat.port.vspe')} — ${p.name}` : p.virtual ? `${t('cat.port.virtual')} — ${p.name}` : p.name}
          </option>
        ))}
      </datalist>
      <Actions>
        <button type="button" className="glass glass--on" title={t('tip.cat.apply')} disabled={busy || issue !== null} onClick={() => apply.mutate(config)}>
          {t('cat.apply')}
        </button>
        {issue === 'share_loop' ? <span className="notice">{t('cat.err.share_loop')}</span> : issue ? <span className="notice">{t('cat.invalid')}</span> : dirty ? <span className="muted">{t('cat.dirty')}</span> : null}
        {problem ? (
          <span className="notice" role="alert">
            {problem}
          </span>
        ) : null}
        {note ? (
          <span className="live-note" role="status">
            {note}
          </span>
        ) : null}
      </Actions>
    </Group>
  );

  const showLink = part !== 'profiles';
  const showProfiles = part !== 'link';
  return (
    <>
      {showLink ? (
      <>
      {link}

      {preset ? (
        <Preset
          preset={preset}
          config={config}
          onApply={() => {
            set(preset.aurora);
            setNote(t('cat.preset.set'));
          }}
        />
      ) : null}

      <Group title={t('cat.grp.test')}>
        <Status snap={snap.data} />
        {/* la trasmissione che non parte con le Icom: quasi sempre la velocita' diversa da quella della radio */}
        {state === 'connected' && icomBaudWarning(snap.data.config) ? <Message kind="alert">{t('cat.warn.icomBaud')}</Message> : null}
        <Actions>
          <button type="button" className="glass" title={t('tip.cat.connect')} disabled={busy || issue !== null || (config.backend === 'hamlib' && config.model === 0)} onClick={() => connect.mutate()}>
            {t('cat.connect')}
          </button>
          <button type="button" className="glass" title={t('tip.cat.disconnect')} disabled={busy || (!active_ && state !== 'error')} onClick={() => disconnect.mutate()}>
            {t('cat.disconnect')}
          </button>
          {hamlib ? (
            <button type="button" className="glass" title={t('tip.cat.detect')} disabled={detect.isPending} onClick={() => detect.mutate()}>
              {detect.isPending ? t('cat.detecting') : t('cat.detect')}
            </button>
          ) : null}
        </Actions>
        {detection ? <Detected detection={detection} onUse={useCandidate} /> : null}
      </Group>

      {fields.ptt ? (
        <Group title={t('cat.grp.ptt')}>
          <Cells min={14}>
            <Field label={t('cat.ptt.method')} hint={t('tip.cat.ptt')}>
              <select value={config.ptt} onChange={(e) => set({ ptt: e.target.value as CatPtt })}>
                {PTTS.map(([v, k]) => (
                  <option key={v} value={v}>
                    {t(k)}
                  </option>
                ))}
              </select>
            </Field>
            {fields.pttPort ? (
              <Field label={t('cat.ptt.port')} hint={t('tip.cat.ptt.port')}>
                <input type="text" list="cat-ports" value={config.ptt_port} spellCheck={false} onChange={(e) => set({ ptt_port: e.target.value.trim() })} />
              </Field>
            ) : null}
          </Cells>
        </Group>
      ) : null}

      <TxCheck />

      <Group title={t('cat.grp.split')}>
        <Cells min={14}>
          {fields.split ? (
            <Field label={t('cat.split')} hint={t('tip.cat.split')}>
              {/* con FT-991(A) Link lo split «della radio» non c'e' (solo VFO A): il core lo fa comunque simulato */}
              <select value={!fields.splitRig && config.split === 'rig' ? 'emulate' : config.split} onChange={(e) => set({ split: e.target.value as CatSplit })}>
                {SPLITS.filter(([v]) => fields.splitRig || v !== 'rig').map(([v, k]) => (
                  <option key={v} value={v}>
                    {t(k)}
                  </option>
                ))}
              </select>
            </Field>
          ) : null}
          <Field label={t('cat.catmode')} hint={t('tip.cat.catmode')}>
            <select value={config.cat_mode} onChange={(e) => set({ cat_mode: e.target.value as CatMode })}>
              {catModesFor(config.backend, config.cat_mode).map((v) => (
                <option key={v} value={v}>
                  {t(MODE_LABEL[v])}
                </option>
              ))}
            </select>
          </Field>
          <Field label={t('cat.cwmode')} hint={t('tip.cat.cwmode')}>
            <select value={config.cw_mode ?? 'none'} onChange={(e) => set({ cw_mode: e.target.value as CatMode })}>
              {catModesFor(config.backend, config.cw_mode ?? 'none').map((v) => (
                <option key={v} value={v}>
                  {t(v === 'none' ? 'cat.cwmode.none' : MODE_LABEL[v])}
                </option>
              ))}
            </select>
          </Field>
          {/* #180: sulle frequenze FM del piano di banda USB dati diventa FM dati (o FM); spento di fabbrica */}
          {config.backend !== 'none' ? <Check label={t('cat.fmAuto')} hint={t('tip.cat.fmAuto')} checked={config.fm_auto === true} onChange={(v) => set({ fm_auto: v })} /> : null}
          {config.backend !== 'none' ? <Check label={t('cat.dataOnDigital')} hint={t('tip.cat.dataOnDigital')} checked={config.data_mode_on_digital === true} onChange={(v) => set({ data_mode_on_digital: v })} /> : null}
          {fields.poll ? (
            <Field label={t('cat.poll')} hint={t('tip.cat.poll')}>
              <input type="number" min={1} max={99} value={config.poll_secs} onChange={(e) => set({ poll_secs: Number(e.target.value) })} />
            </Field>
          ) : null}
          <Check label={t('cat.auto')} hint={t('tip.cat.auto')} checked={config.auto_connect} onChange={(v) => { set({ auto_connect: v }); saveNow.mutate({ auto_connect: v }); }} />
          <Check label={t('cat.extras')} hint={t('tip.cat.extras')} checked={config.read_extras === true} onChange={(v) => { set({ read_extras: v }); saveNow.mutate({ read_extras: v }); }} />
          <Check label={t('cat.restoreStart')} hint={t('tip.cat.restoreStart')} checked={config.restore_on_start_v2 === true} onChange={(v) => { set({ restore_on_start_v2: v }); saveNow.mutate({ restore_on_start_v2: v }); }} />
          <Check label={t('cat.rememberPower')} hint={t('tip.cat.rememberPower')} checked={config.remember_power === true} onChange={(v) => { set({ remember_power: v }); saveNow.mutate({ remember_power: v }); }} />
          <Check label={t('cat.restoreExit')} hint={t('tip.cat.restoreExit')} checked={config.restore_on_exit_v2 === true} onChange={(v) => { set({ restore_on_exit_v2: v }); saveNow.mutate({ restore_on_exit_v2: v }); }} />
          <Check label={t('cat.txPower')} hint={t('tip.cat.txPower')} checked={config.read_tx_power !== false} onChange={(v) => { set({ read_tx_power: v }); saveNow.mutate({ read_tx_power: v }); }} />
          <Check label={t('cat.txSwr')} hint={t('tip.cat.txSwr')} checked={config.read_tx_swr !== false} onChange={(v) => { set({ read_tx_swr: v }); saveNow.mutate({ read_tx_swr: v }); }} />
          <Check label={t('cat.txAlc')} hint={t('tip.cat.txAlc')} checked={config.read_tx_alc === true} onChange={(v) => { set({ read_tx_alc: v }); saveNow.mutate({ read_tx_alc: v }); }} />
          {/* #175: il modo dello spot (SSB, CW, FM, AM) si scrive con Hamlib, Cat4OM, OmniRig e TCI; la scelta resta su questo dispositivo */}
          {writesSpotRadioMode(config.backend) ? <Check label={t('cat.spotRadioMode')} hint={t('tip.cat.spotRadioMode')} checked={spotRadioMode} onChange={(v) => { writeSpotRadioMode(v); setSpotRadioMode(v); }} /> : null}
          {hamlib ? <Check label={t('cat.pttData')} hint={t('tip.cat.pttData')} checked={config.ptt_data === true} onChange={(v) => { set({ ptt_data: v }); saveNow.mutate({ ptt_data: v }); }} /> : null}
          {/* «Accendi» e «Spegni» di JTDX: con Hamlib, con TCI (`start;`/`stop;`) e con FT-991(A) Link (`PS1;`/`PS0;`); con OmniRig JTDX le spegne */}
          {hamlib || config.backend === 'tci' || config.backend === 'ft991link' ? (
            <>
              <Check label={t('cat.powerOn')} hint={t('tip.cat.powerOn')} checked={config.power_on === true} onChange={(v) => { set({ power_on: v }); saveNow.mutate({ power_on: v }); }} />
              <Check label={t('cat.powerOff')} hint={t('tip.cat.powerOff')} checked={config.power_off === true} onChange={(v) => { set({ power_off: v }); saveNow.mutate({ power_off: v }); }} />
            </>
          ) : null}
          {/* Cat4OM: «Accendi» chiede l'accensione alla gestione di Cat4OM (`powerOnRadio`), «Spegni» usa `powerOff` se la radio lo dichiara */}
          {config.backend === 'cat4om' ? (
            <Check label={t('cat.powerOn')} hint={t('tip.cat.powerOn')} checked={config.power_on === true} onChange={(v) => { set({ power_on: v }); saveNow.mutate({ power_on: v }); }} />
          ) : null}
          {config.backend === 'cat4om' ? (
            <Check label={t('cat.powerOff')} hint={t('tip.cat.powerOff')} checked={config.power_off === true} onChange={(v) => { set({ power_off: v }); saveNow.mutate({ power_off: v }); }} />
          ) : null}
        </Cells>
      </Group>

      {config.backend !== 'none' ? <TransverterGroup config={config} set={set} /> : null}

      </>
      ) : null}

      {showProfiles ? (
      <Group title={t('cat.profile')}>
        <Cells min={14}>
          <Field label={t('cat.profile.pick')} hint={t('tip.cat.profile')}>
            <select value={picked} onChange={(e) => { setPicked(e.target.value); if (e.target.value) setProfileName(e.target.value); }}>
              <option value="">{snap.data.profiles.length === 0 ? t('cat.profile.none') : '—'}</option>
              {snap.data.profiles.map((p) => (
                <option key={p.name} value={p.name}>
                  {p.name}
                </option>
              ))}
            </select>
          </Field>
          <Field label={t('cat.profile.name')} hint={t('tip.cat.profile')}>
            <input type="text" maxLength={80} value={profileName} onChange={(e) => setProfileName(e.target.value)} />
          </Field>
        </Cells>
        <Actions>
          <button type="button" className="glass" disabled={picked === '' || profile.isPending} onClick={() => profile.mutate({ action: 'load', name: picked })}>
            {t('cat.profile.load')}
          </button>
          <button type="button" className="glass" disabled={profileName.trim() === '' || profile.isPending} onClick={() => profile.mutate({ action: 'save', name: profileName })}>
            {t('cat.profile.save')}
          </button>
          <button type="button" className="glass" disabled={profile.isPending} onClick={() => profile.mutate({ action: 'new', name: profileName.trim() === '' || snap.data.profiles.some((p) => p.name === profileName.trim()) ? undefined : profileName })}>
            {t('cat.profile.new')}
          </button>
          <button type="button" className="glass" disabled={picked === '' || profile.isPending} onClick={() => profile.mutate({ action: 'delete', name: picked })}>
            {t('cat.profile.delete')}
          </button>
        </Actions>
      </Group>

      ) : null}

      {showLink ? (
      <>
      {hamlib ? (
        <Group title={t('cat.share')}>
          <Cells min={14}>
            <Check label={t('cat.share.on')} hint={t('tip.cat.share')} checked={config.share_enabled} onChange={(v) => set({ share_enabled: v })} />
            {config.share_enabled ? (
              <Field label={t('cat.share.port')} hint={t('tip.cat.share.port')}>
                <input type="number" min={1024} max={65535} value={config.share_port} onChange={(e) => set({ share_port: Number(e.target.value) })} />
              </Field>
            ) : null}
          </Cells>
          {snap.data.status.share ? (
            <Message>{t('cat.share.where', { host: snap.data.status.share.host, port: snap.data.status.share.port })}</Message>
          ) : config.share_enabled ? (
            <Message kind="muted">{t('cat.share.later')}</Message>
          ) : null}
        </Group>
      ) : null}

      </>
      ) : null}
    </>
  );
}

/** Le note della scheda Radio: come funziona il collegamento e la condivisione, in un riquadro comprimibile. */
export function CatNotes() {
  const t = useT();
  return (
    <Notes>
      <Help>{t('cat.intro')}</Help>
      <Help>{t('cat.share.help')}</Help>
      <Help>{t('cat.share.com')}</Help>
    </Notes>
  );
}

/** Scheda Radio CAT (le stesse voci, nei riquadri della scheda Radio). */
export function CatTab() {
  return (
    <Page>
      <CatGroups />
      <CatNotes />
    </Page>
  );
}

/** Campo dell'indirizzo CI-V: accetta decimale e esadecimale («B2», «B2h», «0xB2»); il testo si tiene finche' non e' valido. */
function CivInput({ value, onChange }: { value: number; onChange: (v: number) => void }) {
  const [text, setText] = useState(String(value));
  useEffect(() => {
    setText((cur) => (parseCivText(cur) === value ? cur : String(value)));
  }, [value]);
  return (
    <input
      type="text"
      inputMode="text"
      maxLength={5}
      placeholder="B2h"
      value={text}
      aria-invalid={parseCivText(text) === null}
      onChange={(e) => {
        setText(e.target.value);
        const v = parseCivText(e.target.value);
        if (v !== null) onChange(v);
      }}
    />
  );
}
