// Read-only skin resource boundary for the browser viewer.
//
// This module owns skin URLs and binary reads. ImageBitmap, canvas processing, DOM styles, and
// wasm upload stay in main.js so the resource protocol can be tested without a browser window.

export function uiUrl(name) {
  return '/skin/ui/' + encodeURIComponent(name) + '.png';
}

// In-repo original SVG chrome lives next to the page under /ui/. It is the fallback for
// every exported arcade PNG: CSS layers the SVG underneath the PNG, and <img> elements get
// an error handler here that swaps the URL suffix. Anything that never loads the arcade
// export still renders the same parchment/orb look.
export function installUiFallback(img) {
  img.addEventListener?.('error', () => {
    const src = img.src;
    if (src.endsWith('.png')) {
      img.src = src.replace(/\/skin\/ui\/([^/]+)\.png$/, '/ui/$1.svg');
    }
  }, { once: true });
}

export class SkinCatalog {
  constructor(fetchImpl = (...args) => globalThis.fetch(...args)) {
    this.fetchImpl = fetchImpl;
  }

  // The exported arcade atlas, or null when it was never exported to this machine.
  async readArcadeAtlas() {
    const metaResponse = await this.fetchImpl('/skin/atlas.json', { cache: 'no-store' });
    if (!metaResponse.ok) return null;
    const manifest = await metaResponse.text();
    const imageResponse = await this.fetchImpl('/skin/atlas.png', { cache: 'no-store' });
    if (!imageResponse.ok) return null;
    return { manifest, blob: await imageResponse.blob() };
  }

  // Backwards-compatible alias: readAtlas() used to mean "the export or nothing" before
  // the builtin svg skin existed. Prefer the explicit names in new code.
  async readAtlas() {
    return (await this.readArcadeAtlas()) ?? this.readBuiltinAtlas();
  }

  // In-repo SVG recreation of the note/judgement skin. The viewer rasterizes the single
  // atlas.svg through the same createImageBitmap path as the exported PNG, and the manifest
  // speaks the same sprites/roles contract, so nothing downstream needs to know which
  // source the pixels came from. `builtin` only feeds status text and tests.
  async readBuiltinAtlas() {
    try {
      const metaResponse = await this.fetchImpl('/ui/atlas.json', { cache: 'force-cache' });
      if (!metaResponse.ok) return null;
      const manifest = await metaResponse.text();
      const imageResponse = await this.fetchImpl('/ui/atlas.svg', { cache: 'force-cache' });
      if (!imageResponse.ok) return null;
      return { manifest, blob: await imageResponse.blob(), builtin: true };
    } catch {
      return null;
    }
  }

  async animationArchives() {
    const response = await this.fetchImpl('/anim/index.json', {cache: 'no-cache'});
    if (response.status === 404) return [];
    if (!response.ok) throw new Error(`Animation index: HTTP ${response.status}`);
    return (await response.json()).archives;
  }

  async animationScene(archive) {
    const response = await this.fetchImpl(`/anim/${encodeURIComponent(archive)}.anim.json`);
    if (!response.ok) throw new Error(`${archive}: HTTP ${response.status}`);
    return response.text();
  }

  async animationTexture(archive, name) {
    const response = await this.fetchImpl(`/anim/textures/${encodeURIComponent(archive)}/${encodeURIComponent(name)}.png`);
    if (response.status === 404) return null;
    if (!response.ok) throw new Error(`${archive}/${name}: HTTP ${response.status}`);
    return response.blob();
  }

  async readUi(name) {
    const response = await this.fetchImpl(uiUrl(name), { cache: 'force-cache' });
    if (!response.ok) return null;
    return response.blob();
  }
}
