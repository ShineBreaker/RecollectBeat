// Read-only skin resource boundary for the browser viewer.
//
// This module owns skin URLs and binary reads. ImageBitmap, canvas processing, DOM styles, and
// wasm upload stay in main.js so the resource protocol can be tested without a browser window.

export function uiUrl(name) {
  return '/skin/ui/' + encodeURIComponent(name) + '.png';
}

export class SkinCatalog {
  constructor(fetchImpl = (...args) => globalThis.fetch(...args)) {
    this.fetchImpl = fetchImpl;
  }

  async readAtlas() {
    const metaResponse = await this.fetchImpl('/skin/atlas.json', { cache: 'no-store' });
    if (!metaResponse.ok) return null;
    const manifest = await metaResponse.text();
    const imageResponse = await this.fetchImpl('/skin/atlas.png', { cache: 'no-store' });
    if (!imageResponse.ok) return null;
    return { manifest, blob: await imageResponse.blob() };
  }

  async readUi(name) {
    const response = await this.fetchImpl(uiUrl(name), { cache: 'force-cache' });
    if (!response.ok) return null;
    return response.blob();
  }
}
