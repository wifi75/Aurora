/** Attivatore POTA: scrittura del log dell'attivazione (`POST /api/v1/pota/activation/export`, vedi `core/crates/remote-api/src/pota_api.rs`). */

export class PotaError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    readonly detail?: string,
  ) {
    super(detail || `${status} ${code}`);
    this.name = 'PotaError';
  }
}

export interface ActivationExport {
  ok: true;
  path: string;
  count: number;
}

/** Scrive il file ADIF dei QSO da `startMs` a adesso, con `MY_SIG` = POTA e `MY_SIG_INFO` = il parco. Solo dal PC. */
export async function exportActivation(park: string, startMs: number, endMs?: number): Promise<ActivationExport> {
  const r = await fetch('/api/v1/pota/activation/export', {
    method: 'POST',
    credentials: 'include',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ park, start_ms: Math.round(startMs), ...(endMs === undefined ? {} : { end_ms: Math.round(endMs) }) }),
  });
  if (!r.ok) {
    let code = 'error';
    let detail: string | undefined;
    try {
      const b = (await r.json()) as { error?: string; message?: string };
      code = b.error ?? code;
      detail = b.message;
    } catch {
      // corpo assente: resta il codice generico
    }
    throw new PotaError(r.status, code, detail);
  }
  return (await r.json()) as ActivationExport;
}
