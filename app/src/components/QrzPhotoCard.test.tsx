import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { CallsignInfo } from '../api/client';

vi.mock('../api/client', () => ({ getCallsign: vi.fn() }));
var photoOn = true;
var hamqthOn = false;
vi.mock('../settings/NativeSettings', () => ({ useSettings: () => ({ data: { values: { QrzPhoto: photoOn ? 'true' : 'false', HamQTHPhoto: hamqthOn ? 'true' : 'false' } } }) }));
var dxCall = 'IU3ABC';
vi.mock('../state/station', () => ({ useStation: (pick: (s: { status: { dx_call: string } }) => unknown) => pick({ status: { dx_call: dxCall } }) }));
import { getCallsign } from '../api/client';
import { useLang } from '../i18n';
import { HAMQTH_CREDIT, QrzPhotoCard, photoReason, photoReasons } from './QrzPhotoCard';

const base: CallsignInfo = {
  call: 'IU3ABC',
  dxcc: null,
  person: { fname: 'Mario', name: 'Rossi', city: 'Padova', country: 'Italy', source: 'QRZ.com', photo: false },
  lookup: 'found',
  subscriber: false,
  message: null,
  photo_reason: 'no_subscription',
};

function show() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <QrzPhotoCard />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  photoOn = true;
  hamqthOn = false;
  dxCall = 'IU3ABC';
  vi.mocked(getCallsign).mockReset();
  useLang.setState({ lang: 'en' });
});

describe('photoReason', () => {
  it('prefers the photo, then the engine reason; an old engine without the field says nothing', () => {
    expect(photoReason(undefined, false)).toBeNull();
    expect(photoReason({ ...base, person: { ...base.person!, photo: true }, photo_reason: null }, false)).toBeNull();
    expect(photoReason({ ...base, person: { ...base.person!, photo: true }, photo_reason: null }, true)).toBe('download');
    expect(photoReason(base, false)).toBe('no_subscription');
    expect(photoReason({ ...base, photo_reason: undefined }, false)).toBeNull();
  });

  it('lists the QRZ reason first, then the HamQTH one, and a broken HamQTH photo says HamQTH', () => {
    expect(photoReasons({ ...base, photo_reason: 'no_subscription', photo_reason_hamqth: 'hamqth_no_photo' }, false)).toEqual(['no_subscription', 'hamqth_no_photo']);
    expect(photoReasons({ ...base, photo_reason: null, photo_reason_hamqth: 'no_hamqth' }, false)).toEqual(['no_hamqth']);
    const fromHamqth: CallsignInfo = { ...base, person: { ...base.person!, photo: true }, photo_reason: null, photo_source: 'HamQTH' };
    expect(photoReasons(fromHamqth, true)).toEqual(['download_hamqth']);
    expect(photoReasons(fromHamqth, false)).toEqual([]);
  });
});

describe('QrzPhotoCard (#162)', () => {
  it('without the QRZ XML subscription says why instead of showing nothing', async () => {
    vi.mocked(getCallsign).mockResolvedValue(base);
    show();
    expect(await screen.findByRole('status')).toHaveTextContent('XML subscription');
    expect(screen.queryByRole('img')).toBeNull();
  });

  it('names the callsign when QRZ has no photo for it, and × hides it', async () => {
    vi.mocked(getCallsign).mockResolvedValue({ ...base, subscriber: true, photo_reason: 'no_photo' });
    show();
    expect(await screen.findByRole('status')).toHaveTextContent('QRZ has no photo for IU3ABC');
    fireEvent.click(screen.getByRole('button', { name: /nascondi|hide/i }));
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows the photo from the engine when there is one', async () => {
    vi.mocked(getCallsign).mockResolvedValue({ ...base, subscriber: true, person: { ...base.person!, photo: true }, photo_reason: null });
    show();
    const img = await screen.findByRole('img');
    expect(img.getAttribute('src')).toBe('/api/v1/callsign/IU3ABC/image');
    fireEvent.error(img);
    expect(await screen.findByRole('status')).toHaveTextContent('could not be downloaded');
  });

  it('with only the HamQTH switch on shows the HamQTH photo with the attribution HamQTH asks for', async () => {
    photoOn = false;
    hamqthOn = true;
    vi.mocked(getCallsign).mockResolvedValue({ ...base, person: { ...base.person!, source: 'HamQTH', photo: true }, photo_reason: null, photo_reason_hamqth: null, photo_source: 'HamQTH' });
    show();
    const img = await screen.findByRole('img');
    expect(img.getAttribute('src')).toBe('/api/v1/callsign/IU3ABC/image');
    expect(img.getAttribute('alt')).toBe('Photo of IU3ABC from HamQTH');
    expect(screen.getByText(HAMQTH_CREDIT)).toBeInTheDocument();
    expect(screen.queryByText('QRZ.com')).toBeNull();
  });

  it('says why HamQTH has no photo, with the attribution, and the QRZ reason first when both are on', async () => {
    hamqthOn = true;
    vi.mocked(getCallsign).mockResolvedValue({ ...base, photo_reason: 'no_subscription', photo_reason_hamqth: 'hamqth_no_photo', photo_source: null });
    show();
    const lines = await screen.findAllByRole('status');
    expect(lines.map((l) => l.textContent)).toEqual([expect.stringContaining('XML subscription'), 'IU3ABC has no photo on HamQTH.']);
    expect(screen.getByText(HAMQTH_CREDIT)).toBeInTheDocument();
    expect(screen.getByText('QRZ.com')).toBeInTheDocument();
  });

  it('a photo from QRZ shows QRZ.com and no HamQTH attribution', async () => {
    hamqthOn = true;
    vi.mocked(getCallsign).mockResolvedValue({ ...base, subscriber: true, person: { ...base.person!, photo: true }, photo_reason: null, photo_reason_hamqth: null, photo_source: 'QRZ.com' });
    show();
    expect((await screen.findByRole('img')).getAttribute('alt')).toBe('Photo of IU3ABC from QRZ.com');
    expect(screen.queryByText(HAMQTH_CREDIT)).toBeNull();
  });

  it('a HamQTH lookup not configured is hidden for every callsign by ×', async () => {
    photoOn = false;
    hamqthOn = true;
    vi.mocked(getCallsign).mockResolvedValue({ ...base, photo_reason: null, photo_reason_hamqth: 'no_hamqth' });
    show();
    expect(await screen.findByRole('status')).toHaveTextContent('HamQTH lookup not configured');
    fireEvent.click(screen.getByRole('button', { name: /nascondi|hide/i }));
    expect(screen.queryByRole('complementary')).toBeNull();
  });

  it('stays hidden with the switch off or no DX, without asking', () => {
    photoOn = false;
    hamqthOn = false;
    show().unmount();
    photoOn = true;
    dxCall = '';
    show();
    expect(getCallsign).not.toHaveBeenCalled();
    expect(screen.queryByRole('complementary')).toBeNull();
  });
});

describe('clampPos', () => {
  it('keeps a piece of the card inside the screen', async () => {
    const { clampPos } = await import('./QrzPhotoCard');
    expect(clampPos({ x: -500, y: -40 }, 220, 300, 1920, 1080)).toEqual({ x: -160, y: 0 });
    expect(clampPos({ x: 5000, y: 5000 }, 220, 300, 1920, 1080)).toEqual({ x: 1860, y: 1050 });
    expect(clampPos({ x: 400, y: 300 }, 220, 300, 1920, 1080)).toEqual({ x: 400, y: 300 });
  });
});
