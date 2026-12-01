import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useMemo, useState } from 'react';
import { ApiError, getCatPorts, getRotator, getRotatorModels, putRotator, type RotatorConfig } from '../api/client';
import { useT } from '../i18n';
import { BAUDS, filterModels, modelLabel } from '../lib/cat';
import { coreText } from '../lib/coreText';
import { Check } from './common';
import { Actions, Cell, Cells, Field, Group, Message, Page } from './layout';
import { useRotorCardVisible } from '../components/rotor/RotorCard';

/** Scheda Rotore: come si raggiunge rotctld (lanciato da Aurora o gia' acceso), modello, porta e velocita'. */
/** Il modello di Hamlib che si consiglia per i controller ERC ed ERC-M di DF9GR in USB (GS-232B): si segnala nell'elenco, non si sceglie da soli. */
const ERC_RECOMMENDED_MODEL = 603;
/** I campi di rotazione piu' comuni: un giro, 450 gradi (i rotori con la sovrapposizione), da -180 a 180 (centro a sud) e altri. */
const RANGES: readonly (readonly [number, number])[] = [[0, 360], [0, 450], [-180, 180], [-90, 450], [0, 540]];

export function RotatorTab() {
  const t = useT();
  const client = useQueryClient();
  const snap = useQuery({ queryKey: ['rotator'], queryFn: getRotator, retry: false, refetchInterval: 1500 });
  // dove mostrare la scheda del rotore (la pagina Rotore non sta piu' nella barra in alto)
  const [onStation, setOnStation] = useRotorCardVisible('station');
  const [onDigi, setOnDigi] = useRotorCardVisible('digi');
  const [draft, setDraft] = useState<RotatorConfig | null>(null);
  const [search, setSearch] = useState('');
  const [note, setNote] = useState('');
  const [problem, setProblem] = useState('');
  // «Personalizzato» scelto a mano: i campi Da/A si vedono anche se i valori coincidono ancora con un campo dell'elenco
  const [customRange, setCustomRange] = useState(false);
  const config = draft ?? snap.data?.config ?? null;
  const launch = config?.connection === 'launch';
  const pst = config?.connection === 'pst';
  const models = useQuery({ queryKey: ['rotator-models'], queryFn: getRotatorModels, retry: false, staleTime: Infinity, enabled: launch });
  const ports = useQuery({ queryKey: ['cat-ports'], queryFn: getCatPorts, retry: false, staleTime: 30_000, enabled: launch });

  const save = useMutation({
    mutationFn: (c: RotatorConfig) => putRotator(c),
    onSuccess: (s) => {
      setDraft(null);
      setProblem('');
      setNote(t('rot.set.saved'));
      client.setQueryData(['rotator'], s);
    },
    onError: (e) => {
      setNote('');
      setProblem(e instanceof ApiError && e.detail ? e.detail : t('rot.err.failed'));
    },
  });

  const modelList = useMemo(() => models.data ?? [], [models.data]);
  const shown = useMemo(() => {
    const found = filterModels(modelList, search).slice(0, 300);
    const current = config ? modelList.find((m) => m.id === config.model) : undefined;
    return current && !found.some((m) => m.id === current.id) ? [current, ...found] : found;
  }, [modelList, search, config]);

  if (snap.isError) return <p className="notice">{t('set.loadError')}</p>;
  if (!snap.data || !config) return <p className="muted">{t('set.loading')}</p>;
  const set = (change: Partial<RotatorConfig>) => setDraft({ ...config, ...change });
  const status = snap.data.status;
  const presetRange = !customRange && RANGES.some(([lo, hi]) => lo === config.min_az && hi === config.max_az);
  const stateText = status.state === 'connected' ? (status.moving ? t('rot.state.moving') : t('rot.state.connected')) : t(`rot.state.${status.state}`);

  return (
    <Page>
      <Group title={t('rot.set.grp.home')} span={2}>
        <p className="notice">{t('rot.set.home.hint')}</p>
        <Cells min={17}>
          <Check label={t('rot.set.home.ft8')} hint={t('tip.rot.homeFt8')} checked={onStation} onChange={setOnStation} />
          <Check label={t('rot.set.home.digi')} hint={t('tip.rot.homeDigi')} checked={onDigi} onChange={setOnDigi} />
        </Cells>
        <p>
          <a className="glass chip" href="#/rotore">
            {t('rot.set.openPage')}
          </a>
        </p>
      </Group>
      <Group title={t('rot.set.grp.link')} span={2}>
        {launch && !status.rotctld_found ? <Message kind="alert">{t('rot.set.missing')}</Message> : null}
        <Cells min={17}>
          <Check label={t('rot.set.enabled')} hint={t('tip.rot.enabled')} checked={config.enabled} onChange={(v) => save.mutate({ ...config, enabled: v })} />
          <Field label={t('rot.set.connection')} hint={t('tip.rot.connection')}>
            <select value={config.connection} onChange={(e) => set({ connection: e.target.value as RotatorConfig['connection'] })}>
              <option value="launch">{t('rot.set.launch')}</option>
              <option value="remote">{t('rot.set.remote')}</option>
              <option value="pst">{t('rot.set.pst')}</option>
            </select>
          </Field>
          {launch ? (
            <>
              <Field label={t('rot.set.search')} hint={t('tip.rot.search')}>
                <input type="search" value={search} onChange={(e) => setSearch(e.target.value)} />
                {search.trim() !== '' ? (
                  <ul className="cat-search-results">
                    {shown.slice(0, 12).map((m) => (
                      <li key={m.id}>
                        <button
                          type="button"
                          className={`glass chip${m.id === config.model ? ' glass--on' : ''}`}
                          aria-pressed={m.id === config.model}
                          onClick={() => {
                            set({ model: m.id, model_name: modelLabel(m) });
                            setSearch('');
                          }}
                        >
                          {modelLabel(m)}
                          {m.id === ERC_RECOMMENDED_MODEL ? ` · ${t('rot.set.ercRecommended')}` : ''}
                        </button>
                      </li>
                    ))}
                    {shown.length === 0 ? <li className="muted">—</li> : null}
                  </ul>
                ) : null}
              </Field>
              <Field label={t('rot.set.model')} hint={t('tip.rot.model')}>
                <select
                  value={config.model}
                  onChange={(e) => {
                    const m = modelList.find((x) => x.id === Number(e.target.value));
                    set({ model: m?.id ?? 0, model_name: m ? modelLabel(m) : '' });
                  }}
                >
                  <option value={0}>{t('rot.set.none')}</option>
                  {/* il modello salvato resta visibile anche se l'elenco non e' ancora arrivato */}
                  {config.model !== 0 && !shown.some((m) => m.id === config.model) ? <option value={config.model}>{config.model_name || `#${config.model}`}</option> : null}
                  {shown.map((m) => (
                    <option key={m.id} value={m.id}>
                      {modelLabel(m)}
                      {m.id === ERC_RECOMMENDED_MODEL ? ` · ${t('rot.set.ercRecommended')}` : ''}
                    </option>
                  ))}
                </select>
              </Field>
              <Field label={t('rot.set.port')} hint={t('tip.rot.port')}>
                <input type="text" list="rot-ports" value={config.port} spellCheck={false} autoComplete="off" placeholder="COM5" onChange={(e) => set({ port: e.target.value.trim() })} />
                <datalist id="rot-ports">
                  {(ports.data ?? []).map((p) => (
                    <option key={p.port} value={p.port}>
                      {p.name}
                    </option>
                  ))}
                </datalist>
              </Field>
              <Field label={t('rot.set.baud')} hint={t('tip.rot.baud')}>
                <select value={config.baud} onChange={(e) => set({ baud: Number(e.target.value) })}>
                  <option value={0}>{t('rot.set.default')}</option>
                  {BAUDS.map((b) => (
                    <option key={b} value={b}>
                      {b}
                    </option>
                  ))}
                </select>
              </Field>
            </>
          ) : (
            <>
              <Field label={pst ? t('rot.set.pstHost') : t('rot.set.host')} hint={pst ? t('tip.rot.pstHost') : t('tip.rot.host')}>
                <input type="text" value={config.host} spellCheck={false} autoComplete="off" placeholder="127.0.0.1" onChange={(e) => set({ host: e.target.value.trim() })} />
              </Field>
              {pst ? (
                <Field label={t('rot.set.pstPort')} hint={t('tip.rot.pstPort')}>
                  <input type="number" min={1} max={65535} value={config.pst_port} onChange={(e) => set({ pst_port: Number(e.target.value) || 0 })} />
                </Field>
              ) : (
                <Field label={t('rot.set.tcpPort')} hint={t('tip.rot.tcpPort')}>
                  <input type="number" min={1} max={65535} value={config.tcp_port} onChange={(e) => set({ tcp_port: Number(e.target.value) || 0 })} />
                </Field>
              )}
            </>
          )}
          <Field label={t('rot.set.range')} hint={t('tip.rot.range')}>
            <select
              value={presetRange ? `${config.min_az}:${config.max_az}` : 'custom'}
              onChange={(e) => {
                if (e.target.value === 'custom') {
                  setCustomRange(true);
                  return;
                }
                setCustomRange(false);
                const [lo, hi] = e.target.value.split(':').map(Number);
                set({ min_az: lo ?? 0, max_az: hi ?? 360 });
              }}
            >
              {RANGES.map(([lo, hi]) => (
                <option key={`${lo}:${hi}`} value={`${lo}:${hi}`}>
                  {lo}° … {hi}°
                </option>
              ))}
              <option value="custom">{t('rot.set.rangeCustom')}</option>
            </select>
          </Field>
          {presetRange ? null : (
            <>
              <Field label={t('rot.set.rangeFrom')} hint={t('tip.rot.range')}>
                <input type="number" min={-360} max={360} value={config.min_az} onChange={(e) => set({ min_az: Number(e.target.value) || 0 })} />
              </Field>
              <Field label={t('rot.set.rangeTo')} hint={t('tip.rot.range')}>
                <input type="number" min={90} max={720} value={config.max_az} onChange={(e) => set({ max_az: Number(e.target.value) || 360 })} />
              </Field>
            </>
          )}
          <Cell label={t('rot.set.state')} hint={t('tip.rot.state')}>
            <span className="data">{stateText}</span>
          </Cell>
        </Cells>
        {launch ? <Message kind="muted">{models.isLoading ? t('rot.set.models.loading') : models.isError ? t('rot.set.models.failed') : t('rot.set.models.count', { n: modelList.length })}</Message> : null}
        {pst ? <Message kind="muted">{t('rot.set.pstNote')}</Message> : null}
        {/* anche da collegato: una lettura non riuscita ogni tanto lascia il rotore collegato ma il suo errore va visto */}
        {status.error ? <Message kind="alert">{coreText(status.error, t)}</Message> : null}
        {status.el_warning ? <Message kind="alert">{status.el_warning}</Message> : null}
        {status.no_position ? <Message kind="alert">{t('rot.err.noPosition')}</Message> : null}
        {problem ? <Message kind="alert">{problem}</Message> : null}
        {note && !problem ? <Message>{note}</Message> : null}
        <Actions>
          <button type="button" className="glass" disabled={draft === null || save.isPending} onClick={() => draft && save.mutate(draft)}>
            {t('rot.set.apply')}
          </button>
        </Actions>
      </Group>
    </Page>
  );
}
