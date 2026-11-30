/** Uno sfondo della mappa: tessere pubbliche, con chi le fornisce, oppure la carta politica disegnata dal programma. */
export interface MapStyle {
  id: string;
  name: string;
  url: string;
  attribution: string;
  /** Lo zoom piu' alto che il servizio disegna. */
  maxNativeZoom: number;
  subdomains?: string;
  /** Sfondo scuro: segni e scritte della mappa chiari. */
  dark?: boolean;
  /** `political`: niente tessere, la carta politica disegnata dal programma con i dati di Natural Earth (`lib/politicalLayer.ts`). */
  kind?: 'tiles' | 'political';
}


/**
 * Gli sfondi: quelli della NASA (Blue Marble di giorno, City Lights di notte, i predefiniti) e la carta politica, chiara o scura,
 * disegnata dal programma (funziona anche senza internet; `url` vuoto perche' non ci sono tessere).
 */
export const MAP_STYLES: readonly MapStyle[] = [
  { id: 'bluemarble', name: 'Blue Marble (NASA)', url: 'https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/BlueMarble_ShadedRelief_Bathymetry/default/GoogleMapsCompatible_Level8/{z}/{y}/{x}.jpeg', attribution: 'NASA EOSDIS GIBS', maxNativeZoom: 8, dark: true },
  { id: 'citylights', name: 'City Lights (NASA)', url: 'https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/VIIRS_CityLights_2012/default/GoogleMapsCompatible_Level8/{z}/{y}/{x}.jpg', attribution: 'NASA EOSDIS GIBS', maxNativeZoom: 8, dark: true },
  { id: 'political', name: 'Carta politica', url: '', attribution: 'Natural Earth (dominio pubblico)', maxNativeZoom: 10, kind: 'political' },
  { id: 'political-dark', name: 'Carta politica (scura)', url: '', attribution: 'Natural Earth (dominio pubblico)', maxNativeZoom: 10, kind: 'political', dark: true },
];

export const DEFAULT_STYLE = 'bluemarble';

export function mapStyle(id: string | undefined): MapStyle {
  return MAP_STYLES.find((s) => s.id === id) ?? MAP_STYLES[0]!;
}
