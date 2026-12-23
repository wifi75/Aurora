import type React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, createEvent, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SstvSnapshot } from '../../api/client';

vi.mock('../../api/client', () => ({
  ApiError: class ApiError extends Error {},
  deleteSstvTxPhotos: vi.fn(() => Promise.resolve(0)),
  getSstvTxFolder: vi.fn(() => Promise.resolve({ files: [] })),
  getSstvTxPhoto: vi.fn(),
  sstvTxPhotoUrl: vi.fn((n: string) => `/photo/${n}`),
  sstvAbort: vi.fn(() => Promise.resolve()),
  sstvTransmit: vi.fn(() => Promise.resolve()),
  sstvTransmitTone: vi.fn(() => Promise.resolve()),
  putSstv: vi.fn(() => Promise.resolve()),
  SSTV_DIGITAL_MODE: 'hamdrm',
}));
// jsdom non disegna: la foto "caricata" e' una tela finta e le misure dei livelli coprono tutta l'immagine (ogni clic prende il livello in cima)
vi.mock('../../lib/sstvRender', () => ({
  boxPoint: vi.fn(() => ({ x: 160, y: 128 })),
  fontString: () => '32px sans-serif',
  layerBox: vi.fn(() => ({ cx: 160, cy: 128, w: 10000, h: 10000 })),
  loadImageFile: vi.fn(() => Promise.resolve(document.createElement('canvas'))),
  renderComposition: vi.fn(),
}));
import { sstvTransmit, sstvTransmitTone } from '../../api/client';
import { boxPoint, layerBox, renderComposition } from '../../lib/sstvRender';
import type { Composition, ImageLayer } from '../../lib/sstv';
import { reorderLayer } from '../../lib/sstv';
import { Composer, type IncomingImage } from './Composer';

const SNAP: SstvSnapshot = {
  rx: { listening: true, receiving: false, mode: null, width: 320, height: 256, rows: 0, sync: 0, offset_hz: 0, level_db: -40, last_image: null },
  tx: { state: 'idle', mode: null, progress: 0, elapsed_s: 0, total_s: 0, message: null },
  settings: { default_mode: 'm1', auto_save: true, save_tx: false, auto_receive: false, lock_mode: null, folder: '', tx_folder: '', rx_offset_hz: 0, tx_offset_hz: 0, slant_ppm: 0 },
  folder: 'C:\\Aurora\\history',
  can_transmit: true,
  modes: [{ id: 'm1', name: 'Martin 1', width: 320, height: 256, vis: 44, seconds: 114, color: 'rgb' }],
};

function composer(props: { incoming?: IncomingImage | null; lastReceived?: () => Promise<Blob | null>; loadReceived?: (id: string) => Promise<Blob | null>; snap?: SstvSnapshot; tuning?: React.ReactNode } = {}) {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <Composer snap={props.snap ?? SNAP} incoming={props.incoming ?? null} onChanged={() => undefined} lastReceived={props.lastReceived} loadReceived={props.loadReceived} tuning={props.tuning} />
    </QueryClientProvider>,
  );
}

// contesto 2D finto: ogni metodo e' una funzione che non fa nulla, ogni proprieta' si puo' scrivere
const fakeContext = () => new Proxy({} as Record<string, unknown>, { get: (o, k: string) => (k in o ? o[k] : () => undefined), set: (o, k: string, v) => ((o[k] = v), true) }) as unknown as CanvasRenderingContext2D;
const tab = (name: string) => screen.getByRole('tab', { name });
const selectedTab = () => screen.getAllByRole('tab').find((t) => t.getAttribute('aria-selected') === 'true')?.textContent;

beforeEach(() => {
  localStorage.clear();
  vi.mocked(layerBox).mockImplementation(() => ({ cx: 160, cy: 128, w: 10000, h: 10000, ox: 0, oy: 0 }));
  vi.mocked(boxPoint).mockImplementation(() => ({ x: 160, y: 128 }));
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(fakeContext() as never);
  HTMLCanvasElement.prototype.setPointerCapture = vi.fn();
  vi.spyOn(HTMLCanvasElement.prototype, 'getBoundingClientRect').mockReturnValue({ left: 0, top: 0, width: 320, height: 256, right: 320, bottom: 256, x: 0, y: 0, toJSON: () => ({}) });
});

describe('Composer, pannello a schede', () => {
  it('shows the four tabs, one panel at a time, starting from Foto', () => {
    composer();
    expect(screen.getAllByRole('tab').map((t) => t.textContent)).toEqual(['Foto', 'Ritocchi', 'Livelli', 'Modelli']);
    expect(selectedTab()).toBe('Foto');
    const panel = screen.getByRole('tabpanel');
    expect(within(panel).getByRole('button', { name: 'Scegli una foto…' })).toBeInTheDocument();
    expect(within(panel).queryByText('Zoom')).toBeNull();
    expect(within(panel).queryByRole('button', { name: '+ Testo' })).toBeNull();
  });

  it('changes the panel when a tab is clicked and remembers the choice in the browser', () => {
    const { unmount } = composer();
    fireEvent.click(tab('Ritocchi'));
    expect(selectedTab()).toBe('Ritocchi');
    expect(within(screen.getByRole('tabpanel')).getByText('Zoom')).toBeInTheDocument();
    expect(within(screen.getByRole('tabpanel')).queryByRole('button', { name: 'Scegli una foto…' })).toBeNull();
    fireEvent.click(tab('Modelli'));
    expect(within(screen.getByRole('tabpanel')).getByRole('button', { name: 'CQ' })).toBeInTheDocument();
    expect(localStorage.getItem('aurora.sstv.composerTab')).toBe('templates');
    unmount();
    composer();
    expect(selectedTab()).toBe('Modelli');
  });

  it('moves between the tabs with the arrow keys', () => {
    composer();
    fireEvent.keyDown(tab('Foto'), { key: 'ArrowRight' });
    expect(selectedTab()).toBe('Ritocchi');
    fireEvent.keyDown(tab('Ritocchi'), { key: 'ArrowLeft' });
    fireEvent.keyDown(tab('Foto'), { key: 'ArrowLeft' });
    expect(selectedTab()).toBe('Modelli');
  });

  it('shows the properties of a chosen layer inside the Livelli tab, below the list', () => {
    composer();
    fireEvent.click(tab('Livelli'));
    const panel = screen.getByRole('tabpanel');
    expect(within(panel).queryByText('Testo')).toBeNull();
    fireEvent.click(within(panel).getByRole('button', { name: '+ Testo' }));
    // il livello appena aggiunto e' scelto: le sue proprieta' compaiono nella stessa scheda
    expect(within(panel).getAllByRole('combobox')).toHaveLength(2); // il menu «+ Macro» e il carattere
    expect(within(panel).getByRole('textbox')).toHaveValue('{MYCALL}');
  });

  it('jumps to Livelli when a layer is clicked on the preview', () => {
    composer();
    expect(selectedTab()).toBe('Foto');
    const overlay = screen.getByLabelText(/Un clic su un livello|Click a layer|livello/i, { selector: 'canvas' });
    fireEvent.pointerDown(overlay, { button: 0, clientX: 100, clientY: 100, pointerId: 1 });
    expect(selectedTab()).toBe('Livelli');
  });

  it('jumps to Foto when a photo is dropped on the preview', async () => {
    localStorage.setItem('aurora.sstv.composerTab', 'layers');
    const { container } = composer();
    expect(selectedTab()).toBe('Livelli');
    const board = container.querySelector('.sstv-artboard');
    expect(board).not.toBeNull();
    const file = new File(['x'], 'foto.png', { type: 'image/png' });
    await act(async () => {
      fireEvent.drop(board as Element, { dataTransfer: { files: [file], items: [] } });
    });
    await waitFor(() => expect(selectedTab()).toBe('Foto'));
  });

  it('switches the preview between fit to frame and actual size (mode pixels) and remembers it (#189)', () => {
    const { container, unmount } = composer();
    const btn = screen.getByRole('button', { name: 'Dimensione reale' });
    const board = () => container.querySelector('.sstv-artboard') as HTMLElement;
    expect(btn).toHaveAttribute('aria-pressed', 'false');
    expect(btn).toHaveAttribute('title');
    expect(board().style.width).toBe('');
    expect(container.querySelector('.sstv-previewcard--native')).toBeNull();
    fireEvent.click(btn);
    expect(btn).toHaveAttribute('aria-pressed', 'true');
    expect(board().style.width).toBe('320px');
    expect(board().style.height).toBe('256px');
    expect(container.querySelector('.sstv-previewcard--native')).not.toBeNull();
    expect(localStorage.getItem('aurora.sstv.txNative')).toBe('1');
    unmount();
    const again = composer();
    expect(screen.getByRole('button', { name: 'Dimensione reale' })).toHaveAttribute('aria-pressed', 'true');
    fireEvent.click(screen.getByRole('button', { name: 'Dimensione reale' }));
    expect((again.container.querySelector('.sstv-artboard') as HTMLElement).style.width).toBe('');
    expect(localStorage.getItem('aurora.sstv.txNative')).toBe('0');
  });
});

describe('Composer, stessa disposizione di Ricevi (#189)', () => {
  const strip = <div data-testid="rx-strip">strip</div>;
  it('shows the receive tuning strip under the preview and the status bar under it, with the preview in a movable box', () => {
    const { container } = composer({ tuning: strip });
    const slot = screen.getByTestId('sstv-tx-spectrum-slot');
    expect(within(slot).getByTestId('rx-strip')).toBeInTheDocument();
    expect(screen.queryByTestId('sstv-tx-spectrum')).toBeNull();
    // ordine nella colonna: anteprima (riquadro «img»), striscia (riquadro «tune»), riga di stato
    const center = container.querySelector('.sstv-center') as HTMLElement;
    const kids = [...center.children].map((c) => c.className);
    expect(kids[0]).toContain('sstv-movable--img');
    expect(kids[1]).toContain('sstv-movable--tune');
    expect(kids[2]).toContain('sstv-statusbar');
    expect(container.querySelector('.sstv-movable--img .sstv-previewcard')).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Ripristina disposizione' })).toBeDisabled();
  });
  it('while sending puts the transmitted spectrum over the strip, which stays mounted (same height, nothing jumps)', () => {
    composer({ tuning: strip, snap: { ...SNAP, tx: { ...SNAP.tx, state: 'sending' } } });
    const slot = screen.getByTestId('sstv-tx-spectrum-slot');
    expect(slot).toHaveClass('is-sending');
    expect(within(slot).getByTestId('sstv-tx-spectrum')).toBeInTheDocument();
    expect(within(slot).getByTestId('rx-strip')).toBeInTheDocument();
    expect(slot.querySelector('.sstv-txspec-rx')).toHaveAttribute('aria-hidden', 'true');
  });
  it('without a strip keeps a fixed space under the preview', () => {
    composer();
    expect(screen.getByTestId('sstv-tx-spectrum-slot')).toHaveClass('sstv-txspec-slot--bare');
  });
  it('the reset button clears the saved arrangement shared with Ricevi', () => {
    localStorage.setItem('aurora.sstv.layout', JSON.stringify({ imgW: 400 }));
    composer({ tuning: strip });
    const btn = screen.getByRole('button', { name: 'Ripristina disposizione' });
    expect(btn).not.toBeDisabled();
    fireEvent.click(btn);
    expect(localStorage.getItem('aurora.sstv.layout')).toBe('{}');
    expect(btn).toBeDisabled();
  });
});

// l'ultima composizione disegnata e la foto ricevuta passata al disegno
const lastRender = () => {
  // le miniature dei modelli chiamano il disegno con 4 argomenti; quello vero, dell'immagine da trasmettere, ne passa 5
  const call = vi.mocked(renderComposition).mock.calls.filter((c) => c.length >= 5).at(-1);
  return { comp: call?.[1] as Composition, received: call?.[4] };
};
const imageOf = (c: Composition) => c.layers.find((l): l is ImageLayer => l.kind === 'image');

describe('Composer, la foto ricevuta nel riquadro', () => {
  const incoming: IncomingImage = { blob: new Blob(['x']), call: 'IU3ABC', seq: 1, asPicture: true };

  it('puts the received picture on the image as a framed layer, keeping the other layers, and draws it in the final render', async () => {
    composer({ incoming });
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    const { comp, received } = lastRender();
    const pic = imageOf(comp);
    expect(received).toBeInstanceOf(HTMLCanvasElement);
    expect(pic?.frame).toBe(true);
    expect(pic?.x).toBeGreaterThan(0.5);
    expect(pic?.y).toBeGreaterThan(0.5);
    expect(comp.layers.some((l) => l.kind === 'text')).toBe(true);
    expect(selectedTab()).toBe('Livelli');
    expect(within(screen.getByRole('tabpanel')).getByText('Foto ricevuta', { selector: 'h3' })).toBeInTheDocument();
  });

  it('redraws the image with all its layers when coming back from Ricevi and when the canvas context is restored (#189, Linux)', async () => {
    const tree = (active: boolean) => (
      <QueryClientProvider client={new QueryClient()}>
        <Composer snap={SNAP} incoming={incoming} onChanged={() => undefined} barActive={active} />
      </QueryClientProvider>
    );
    const { rerender, container } = render(tree(true));
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    // si passa a Ricevi (il compositore resta montato ma nascosto) e si torna a Trasmetti
    rerender(tree(false));
    vi.mocked(renderComposition).mockClear();
    rerender(tree(true));
    expect(renderComposition).toHaveBeenCalled();
    expect(imageOf(lastRender().comp)).toBeDefined();
    expect(lastRender().received).toBeInstanceOf(HTMLCanvasElement);
    // il motore del browser butta i pixel e poi restituisce il contesto: si ridisegna
    vi.mocked(renderComposition).mockClear();
    const canvases = [...container.querySelectorAll('canvas')];
    act(() => canvases.forEach((c) => c.dispatchEvent(new Event('contextrestored'))));
    expect(renderComposition).toHaveBeenCalled();
    expect(imageOf(lastRender().comp)).toBeDefined();
  });

  it('moves the picture by dragging it and resizes it with the handle keeping its proportions', async () => {
    composer({ incoming });
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    // riquadro 100x80 al centro: la maniglia di ridimensionamento sta all'angolo in basso a destra, quella di rotazione sopra
    vi.mocked(layerBox).mockImplementation(() => ({ cx: 160, cy: 128, w: 100, h: 80, ox: 0, oy: 0 }));
    vi.mocked(boxPoint).mockImplementation((_b, _d, lx, ly) => ({ x: 160 + lx, y: 128 + ly }));
    const overlay = screen.getByLabelText(/Un clic su un livello|Click a layer|livello/i, { selector: 'canvas' });
    const before = imageOf(lastRender().comp);
    expect(before).toBeDefined();
    // spostamento: si afferra dentro il riquadro e si trascina di 32 px a destra e 25,6 in basso
    fireEvent.pointerDown(overlay, { button: 0, clientX: 150, clientY: 120, pointerId: 1 });
    fireEvent.pointerMove(overlay, { clientX: 182, clientY: 145.6, pointerId: 1 });
    fireEvent.pointerUp(overlay, { pointerId: 1 });
    const moved = imageOf(lastRender().comp);
    expect((moved?.x ?? 0) - (before?.x ?? 0)).toBeCloseTo(0.1, 2);
    expect((moved?.y ?? 0) - (before?.y ?? 0)).toBeCloseTo(0.1, 2);
    // ridimensionamento: il raggio dal centro passa da r0 a 100 px, la larghezza cresce in proporzione e l'aspetto non cambia
    const r0 = Math.hypot(50, 40);
    fireEvent.pointerDown(overlay, { button: 0, clientX: 210, clientY: 168, pointerId: 2 });
    fireEvent.pointerMove(overlay, { clientX: 160 + 100 * (50 / r0), clientY: 128 + 100 * (40 / r0), pointerId: 2 });
    fireEvent.pointerUp(overlay, { pointerId: 2 });
    const grown = imageOf(lastRender().comp);
    expect((grown?.w ?? 0) / (moved?.w ?? 1)).toBeCloseTo(100 / r0, 1);
    expect(grown?.aspect).toBe(moved?.aspect);
    expect(grown?.x).toBe(moved?.x);
  });

  it('removes the picture from the layer list and brings it back from the Livelli tab, keeping only one', async () => {
    const lastReceived = vi.fn(() => Promise.resolve(new Blob(['y'])));
    composer({ incoming, lastReceived });
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    const panel = screen.getByRole('tabpanel');
    const row = within(panel).getAllByRole('listitem').find((li) => li.textContent?.includes('Foto ricevuta'));
    expect(row).toBeDefined();
    fireEvent.click(within(row as HTMLElement).getByRole('button', { name: 'Elimina' }));
    expect(imageOf(lastRender().comp)).toBeUndefined();
    fireEvent.click(within(panel).getByRole('button', { name: '+ Foto ricevuta' }));
    fireEvent.click(within(panel).getByRole('button', { name: '+ Foto ricevuta' }));
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    expect(lastRender().comp.layers.filter((l) => l.kind === 'image')).toHaveLength(1);
  });

  it('takes the latest arrived picture even when an older one is already in the composer (#189)', async () => {
    const lastReceived = vi.fn(() => Promise.resolve(new Blob(['nuova'])));
    composer({ incoming, lastReceived });
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    const old = lastRender().received;
    fireEvent.click(within(screen.getByRole('tabpanel')).getByRole('button', { name: '+ Foto ricevuta' }));
    await waitFor(() => expect(lastReceived).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(lastRender().received).not.toBe(old));
    expect(lastRender().comp.layers.filter((l) => l.kind === 'image')).toHaveLength(1);
  });

  it('falls back to the picture already in the composer when no new one has arrived', async () => {
    const lastReceived = vi.fn(() => Promise.resolve(null));
    composer({ incoming, lastReceived });
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    const panel = screen.getByRole('tabpanel');
    const row = within(panel).getAllByRole('listitem').find((li) => li.textContent?.includes('Foto ricevuta'));
    fireEvent.click(within(row as HTMLElement).getByRole('button', { name: 'Elimina' }));
    expect(imageOf(lastRender().comp)).toBeUndefined();
    fireEvent.click(within(panel).getByRole('button', { name: '+ Foto ricevuta' }));
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    expect(lastReceived).toHaveBeenCalledTimes(1);
  });

  it('offers the latest received picture without having used the reply button, and stays off when there is none', async () => {
    const { unmount } = composer();
    fireEvent.click(tab('Livelli'));
    expect(within(screen.getByRole('tabpanel')).getByRole('button', { name: '+ Foto ricevuta' })).toBeDisabled();
    unmount();
    composer({ lastReceived: () => Promise.resolve(new Blob(['z'])) });
    fireEvent.click(tab('Livelli'));
    fireEvent.click(within(screen.getByRole('tabpanel')).getByRole('button', { name: '+ Foto ricevuta' }));
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
  });

  it('does not save the received picture inside a template', async () => {
    composer({ incoming });
    await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    vi.spyOn(window, 'prompt').mockReturnValue('Prova');
    fireEvent.click(tab('Modelli'));
    fireEvent.click(within(screen.getByRole('tabpanel')).getByRole('button', { name: 'Salva come modello' }));
    const saved = JSON.parse(localStorage.getItem('aurora.sstv.templates') ?? '[]') as { composition: Composition }[];
    expect(saved).toHaveLength(1);
    expect(saved[0]?.composition.layers.some((l) => l.kind === 'image')).toBe(false);
    expect(saved[0]?.composition.layers.some((l) => l.kind === 'text')).toBe(true);
  });
});

describe('Composer, modelli con anteprima (#243)', () => {
  it('shows a preview picture for the ready-made templates and for the saved ones, and a click loads the saved one', () => {
    const comp = { background: { color: '#000000', fit: 'cover', zoom: 1, panX: 0, panY: 0, adjust: { brightness: 0, contrast: 0, saturation: 0 } }, layers: [] };
    localStorage.setItem('aurora.sstv.templates', JSON.stringify([{ name: 'mio', composition: comp }]));
    composer();
    fireEvent.click(tab('Modelli'));
    const panel = within(screen.getByRole('tabpanel'));
    expect(screen.getByRole('tabpanel').querySelectorAll('canvas.sstv-tpl-thumb')).toHaveLength(4);
    fireEvent.click(panel.getByTitle('mio'));
    expect(lastRender().comp.layers).toEqual([]);
  });
});

describe('Composer, immagine ricevuta trascinata dalla cronologia', () => {
  it('adds the dragged received picture as a framed layer where it is dropped, replacing any previous one', async () => {
    const loadReceived = vi.fn(() => Promise.resolve(new Blob(['r'])));
    const { container } = composer({ loadReceived });
    const board = container.querySelector('.sstv-artboard') as Element;
    const types = ['application/x-aurora-sstv-image'];
    const dt = { types, items: [], files: [], getData: (k: string) => (k === types[0] ? 'img-7' : '') };
    // il canvas finto e' 320x256: un rilascio a (80, 64) e' a un quarto in orizzontale e in verticale
    for (let i = 0; i < 2; i++) {
      await act(async () => {
        // jsdom non ha DragEvent: le coordinate si mettono a mano sull'evento
        const ev = createEvent.drop(board, { dataTransfer: dt });
        Object.assign(ev, { clientX: 80, clientY: 64 });
        fireEvent(board, ev);
      });
      await waitFor(() => expect(imageOf(lastRender().comp)).toBeDefined());
    }
    expect(loadReceived).toHaveBeenCalledWith('img-7');
    expect(lastRender().comp.layers.filter((l) => l.kind === 'image')).toHaveLength(1);
    const pic = imageOf(lastRender().comp);
    expect(pic?.frame).toBe(true);
    expect(pic?.x).toBeCloseTo(0.25, 2);
    expect(pic?.y).toBeCloseTo(0.25, 2);
    expect(lastRender().received).toBeInstanceOf(HTMLCanvasElement);
  });
});

describe('Composer, livelli nascosti', () => {
  const textRow = () => within(screen.getByRole('tabpanel')).getAllByRole('listitem')[0] as HTMLElement;
  const drawnTexts = () => lastRender().comp.layers.filter((l) => l.kind === 'text' && !l.hidden).length;

  it('hides a text layer without deleting it, draws only the visible ones, and keeps it hidden after changing tab, reopening and saving as template', async () => {
    const first = composer();
    fireEvent.click(tab('Livelli'));
    const before = lastRender().comp.layers.length;
    const visibleBefore = drawnTexts();
    fireEvent.click(within(textRow()).getByRole('button', { name: 'Nascondi' }));
    expect(lastRender().comp.layers).toHaveLength(before);
    expect(drawnTexts()).toBe(visibleBefore - 1);
    expect(within(textRow()).getByRole('button', { name: 'Mostra' })).toHaveAttribute('aria-pressed', 'true');
    fireEvent.click(tab('Foto'));
    fireEvent.click(tab('Livelli'));
    expect(within(textRow()).getByRole('button', { name: 'Mostra' })).toBeInTheDocument();
    vi.spyOn(window, 'prompt').mockReturnValue('Nascosto');
    fireEvent.click(tab('Modelli'));
    fireEvent.click(within(screen.getByRole('tabpanel')).getByRole('button', { name: 'Salva come modello' }));
    const saved = JSON.parse(localStorage.getItem('aurora.sstv.templates') ?? '[]') as { composition: Composition }[];
    expect(saved[0]?.composition.layers.filter((l) => l.hidden)).toHaveLength(1);
    first.unmount();
    composer();
    fireEvent.click(tab('Livelli'));
    expect(drawnTexts()).toBe(visibleBefore - 1);
    expect(within(textRow()).getByRole('button', { name: 'Mostra' })).toBeInTheDocument();
  });
});

describe('Composer, macro e riordino dei livelli', () => {
  it('adds a text layer already filled with the chosen placeholder from the + Macro menu', () => {
    composer();
    fireEvent.click(tab('Livelli'));
    const before = lastRender().comp.layers.length;
    fireEvent.change(within(screen.getByRole('tabpanel')).getByRole('combobox', { name: '+ Macro…' }), { target: { value: 'grid' } });
    const layers = lastRender().comp.layers;
    expect(layers).toHaveLength(before + 1);
    const last = layers.at(-1);
    expect(last?.kind === 'text' ? last.text : '').toBe('Locatore {GRID}');
  });

  it('reorders the list by dragging a row and keeps the stacking logic (first row of the list = front)', () => {
    composer();
    fireEvent.click(tab('Livelli'));
    const rows = () => within(screen.getByRole('tabpanel')).getAllByRole('listitem');
    const order = () => lastRender().comp.layers.map((l) => l.id);
    const start = order();
    expect(start.length).toBeGreaterThan(2);
    // la riga in cima all'elenco e' l'ultimo livello (il piu' davanti): la si porta sotto l'ultima riga (la piu' dietro)
    const top = rows()[0] as HTMLElement;
    const bottom = rows().at(-1) as HTMLElement;
    const dt = { setData: vi.fn(), types: [], effectAllowed: '' };
    fireEvent.dragStart(top, { dataTransfer: dt });
    const ev = createEvent.dragOver(bottom, { dataTransfer: dt });
    Object.assign(ev, { clientY: 10000 });
    fireEvent(bottom, ev);
    fireEvent.drop(bottom, { dataTransfer: dt });
    expect(order()).toEqual([start.at(-1), ...start.slice(0, -1)]);
    expect(rows()[0]).not.toBe(top);
  });
});

describe('Composer, tono di accesso al ripetitore', () => {
  const withTone: SstvSnapshot = { ...SNAP, settings: { ...SNAP.settings, repeater_tone: true, repeater_tone_hz: 1750, repeater_tone_s: 3 } };

  beforeEach(() => {
    vi.mocked(sstvTransmit).mockClear();
    vi.mocked(sstvTransmitTone).mockClear();
    vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation(function (cb: BlobCallback) {
      cb(new Blob(['png'], { type: 'image/png' }));
    });
  });

  it('has no tone buttons with the option off (factory)', () => {
    composer();
    expect(screen.getByRole('button', { name: /Trasmetti/ })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Tono + immagine' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Solo tono' })).toBeNull();
  });

  it('sends the tone before the picture only from its button, and the tone alone from «Solo tono»', async () => {
    composer({ snap: withTone });
    const both = screen.getByRole('button', { name: 'Tono + immagine' });
    expect(both).toHaveAttribute('title', expect.stringContaining('1750 Hz'));
    fireEvent.click(screen.getByRole('button', { name: /Trasmetti/ }));
    await waitFor(() => expect(sstvTransmit).toHaveBeenCalledTimes(1));
    expect(vi.mocked(sstvTransmit).mock.calls[0]?.[3]).toBe(false);
    fireEvent.click(both);
    await waitFor(() => expect(sstvTransmit).toHaveBeenCalledTimes(2));
    expect(vi.mocked(sstvTransmit).mock.calls[1]?.[3]).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Solo tono' }));
    await waitFor(() => expect(sstvTransmitTone).toHaveBeenCalledTimes(1));
  });

  it('disables the tone buttons when transmitting is not possible and hides them while sending', () => {
    const { unmount } = composer({ snap: { ...withTone, can_transmit: false } });
    expect(screen.getByRole('button', { name: 'Tono + immagine' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Solo tono' })).toBeDisabled();
    unmount();
    composer({ snap: { ...withTone, tx: { ...withTone.tx, state: 'sending' } } });
    expect(screen.queryByRole('button', { name: 'Solo tono' })).toBeNull();
    expect(screen.getByRole('button', { name: /Ferma/ })).toBeInTheDocument();
  });

  it('in digital (HamDRM) shows robustness and bandwidth instead of the modes and sends with mode hamdrm, without the tone', async () => {
    vi.mocked(sstvTransmit).mockClear();
    const digital: SstvSnapshot = { ...withTone, settings: { ...withTone.settings, family: 'digital', digital: { robustness: 'E', bandwidth: 'narrow' } }, digital_tx_available: true };
    composer({ snap: digital });
    expect(screen.queryByRole('group', { name: 'Digitale (HamDRM)' })).toBeNull();
    expect(screen.getByRole('combobox', { name: 'Robustezza' })).toHaveValue('E');
    expect(screen.getByRole('combobox', { name: 'Banda' })).toHaveValue('narrow');
    expect(screen.queryByRole('button', { name: 'Tono + immagine' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: /Trasmetti/ }));
    await waitFor(() => expect(sstvTransmit).toHaveBeenCalledTimes(1));
    expect(vi.mocked(sstvTransmit).mock.calls[0]?.[0]).toBe('hamdrm');
    expect(vi.mocked(sstvTransmit).mock.calls[0]?.[3]).toBe(false);
  });

  it('in digital without the transmitter ready the send button is off and says why', () => {
    composer({ snap: { ...SNAP, settings: { ...SNAP.settings, family: 'digital' }, digital_tx_available: false } });
    expect(screen.getByRole('button', { name: /Trasmetti/ })).toBeDisabled();
    expect(screen.getByText(/trasmettitore digitale non è ancora pronto/)).toBeInTheDocument();
  });

  it('in digital the progress bar names HamDRM (the engine sends no analog mode)', () => {
    const sending: SstvSnapshot = { ...SNAP, settings: { ...SNAP.settings, family: 'digital' }, digital_tx_available: true, tx: { state: 'sending', mode: null, progress: 0.25, elapsed_s: 30, total_s: 120, message: null } };
    composer({ snap: sending });
    expect(screen.getByText(/Trasmissione HamDRM/)).toBeInTheDocument();
  });
});

describe('reorderLayer', () => {
  const L = (id: string) => ({ id }) as never;
  const ids = (a: readonly { id: string }[]) => a.map((l) => l.id).join('');
  it('puts a layer above or below another in stacking order', () => {
    const layers = [L('a'), L('b'), L('c'), L('d')];
    expect(ids(reorderLayer(layers, 'a', 'c', true))).toBe('bcad');
    expect(ids(reorderLayer(layers, 'd', 'b', false))).toBe('adbc');
    expect(ids(reorderLayer(layers, 'b', 'b', true))).toBe('abcd');
    expect(ids(reorderLayer(layers, 'x', 'b', true))).toBe('abcd');
  });
});

describe('Composer, Nuova / Pulisci tutto', () => {
  const clearBtn = () => screen.getByRole('button', { name: 'Nuova / Pulisci tutto' });
  const saved = () => JSON.parse(localStorage.getItem('aurora.sstv.composition') ?? '{}') as Composition;
  const answer = async (ok: boolean) => {
    const dlg = await screen.findByRole('alertdialog');
    expect(dlg).toHaveTextContent('ricominciare da zero');
    const buttons = within(dlg).getAllByRole('button');
    fireEvent.click(buttons[ok ? 1 : 0] as HTMLElement);
    await waitFor(() => expect(screen.queryByRole('alertdialog')).toBeNull());
  };

  it('is present with a tooltip and asks before clearing: No keeps everything', async () => {
    composer();
    expect(clearBtn()).toHaveAttribute('title', expect.stringContaining('Modelli'));
    expect(clearBtn()).toBeEnabled();
    const before = saved().layers.length;
    expect(before).toBeGreaterThan(0);
    fireEvent.click(clearBtn());
    await answer(false);
    expect(saved().layers.length).toBe(before);
  });

  it('after confirming removes every layer and adjustment, keeps the templates, then turns off', async () => {
    const tpl = JSON.stringify([{ name: 'mio', composition: { background: { color: '#000000', fit: 'cover', zoom: 1, panX: 0, panY: 0, adjust: { brightness: 0, contrast: 0, saturation: 0 } }, layers: [] } }]);
    localStorage.setItem('aurora.sstv.templates', tpl);
    composer();
    fireEvent.click(clearBtn());
    await answer(true);
    await waitFor(() => expect(saved().layers).toEqual([]));
    expect(saved().background.zoom).toBe(1);
    expect(localStorage.getItem('aurora.sstv.templates')).toBe(tpl);
    expect(clearBtn()).toBeDisabled();
  });

  it('is off while transmitting', () => {
    composer({ snap: { ...SNAP, tx: { ...SNAP.tx, state: 'sending' } } });
    expect(clearBtn()).toBeDisabled();
  });
});
