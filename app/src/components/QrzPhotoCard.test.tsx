import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { CallsignInfo } from '../api/client';

vi.mock('../api/client', () => ({ getCallsign: vi.fn() }));
var photoOn = true;
vi.mock('../settings/NativeSettings', () => ({ useSettings: () => ({ data: { values: { QrzPhoto: photoOn ? 'true' : 'false' } } }) }));
var dxCall = 'IU3ABC';
vi.mock('../state/station', () => ({ useStation: (pick: (s: { status: { dx_call: string } }) => unknown) => pick({ status: { dx_call: dxCall } }) }));
import { getCallsign } from '../api/client';
import { useLang } from '../i18n';
import { QrzPhotoCard, photoReason } from './QrzPhotoCard';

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
    fireEvent.click(screen.getByRole('button'));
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

  it('stays hidden with the switch off or no DX, without asking', () => {
    photoOn = false;
    show().unmount();
    photoOn = true;
    dxCall = '';
    show();
    expect(getCallsign).not.toHaveBeenCalled();
    expect(screen.queryByRole('complementary')).toBeNull();
  });
});
