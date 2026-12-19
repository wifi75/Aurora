import { beforeEach, describe, expect, it, vi } from 'vitest';

const saveFileAs = vi.fn();
const saveText = vi.fn();

vi.mock('../api/client', async () => {
  class ApiError extends Error {
    constructor(
      readonly status: number,
      readonly code: string,
    ) {
      super(`${status} ${code}`);
    }
  }
  return { ApiError, saveFileAs: (...a: unknown[]) => saveFileAs(...a) };
});
vi.mock('./foxLog', () => ({ saveText: (...a: unknown[]) => saveText(...a) }));

import { ApiError } from '../api/client';
import { saveTextAs } from './saveFile';

describe('saveTextAs', () => {
  beforeEach(() => {
    saveFileAs.mockReset();
    saveText.mockReset();
  });

  it('nel programma Windows salva con «Salva con nome» e dice dove', async () => {
    saveFileAs.mockResolvedValue({ ok: true, cancelled: false, path: 'C:\\Contest\\ARRL-DX-CW.log' });
    expect(await saveTextAs('ARRL-DX-CW.log', 'START-OF-LOG: 3.0')).toEqual({ outcome: 'saved', path: 'C:\\Contest\\ARRL-DX-CW.log' });
    expect(saveFileAs).toHaveBeenCalledWith('ARRL-DX-CW.log', 'START-OF-LOG: 3.0');
    expect(saveText).not.toHaveBeenCalled();
  });

  it('se l\u2019operatore annulla non scarica niente', async () => {
    saveFileAs.mockResolvedValue({ ok: true, cancelled: true });
    expect(await saveTextAs('a.log', 'x')).toEqual({ outcome: 'cancelled' });
    expect(saveText).not.toHaveBeenCalled();
  });

  it('da un browser (senza la finestra) scarica il file come prima', async () => {
    saveFileAs.mockRejectedValue(new ApiError(404, 'save_unavailable'));
    expect(await saveTextAs('a.log', 'x')).toEqual({ outcome: 'download' });
    expect(saveText).toHaveBeenCalledWith('a.log', 'x');
    saveFileAs.mockRejectedValue(new ApiError(403, 'local_only'));
    expect(await saveTextAs('b.log', 'y')).toEqual({ outcome: 'download' });
    expect(saveText).toHaveBeenLastCalledWith('b.log', 'y');
  });

  it('gli altri errori (finestra gia\u2019 aperta, scrittura fallita) non diventano un download', async () => {
    saveFileAs.mockRejectedValue(new ApiError(409, 'save_busy'));
    await expect(saveTextAs('a.log', 'x')).rejects.toMatchObject({ code: 'save_busy' });
    expect(saveText).not.toHaveBeenCalled();
  });
});
