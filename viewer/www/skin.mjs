// Read-only skin resource boundary for the browser viewer.
//
// This module owns skin URLs and binary reads. ImageBitmap, canvas processing, DOM styles, and
// wasm upload stay in main.js so the resource protocol can be tested without a browser window.

import { localizedError } from './i18n.mjs';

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
    this.importedSkin = new Map();
  }

  // Player-imported skin files (relative path -> Blob); empty means server/builtin only.
  setImportedSkin(files) {
    this.importedSkin = files ? new Map(files) : new Map();
  }

  // The imported atlas when present, otherwise the local data-root export, or null.
  async readArcadeAtlas() {
    const importedMeta = this.importedSkin.get('atlas.json');
    const importedImage = this.importedSkin.get('atlas.png');
    if (importedMeta && importedImage) {
      return { manifest: await importedMeta.text(), blob: importedImage, imported: true };
    }
    const metaResponse = await this.fetchImpl('/skin/atlas.json', { cache: 'no-store' });
    if (!metaResponse.ok) return null;
    const manifest = await metaResponse.text();
    const imageResponse = await this.fetchImpl('/skin/atlas.png', { cache: 'no-store' });
    if (!imageResponse.ok) return null;
    return { manifest, blob: await imageResponse.blob() };
  }

  // Backwards-compatible alias: readAtlas used to mean "the export or nothing" before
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

  // Optional built-in v2 skin packs shipped statically under /ui/packs/ (e.g. bar notes).
  async readBuiltinPacks() {
    const result = new Map();
    try {
      const indexResponse = await this.fetchImpl('/ui/packs/index.json', { cache: 'force-cache' });
      if (!indexResponse.ok) return result;
      const index = await indexResponse.json();
      for (const id of index?.packs ?? []) {
        if (typeof id !== 'string' || !id) continue;
        const base = `/ui/packs/${encodeURIComponent(id)}`;
        const [metaResponse, imageResponse] = await Promise.all([
          this.fetchImpl(`${base}/skin.json`, { cache: 'force-cache' }),
          this.fetchImpl(`${base}/atlas.png`, { cache: 'force-cache' }),
        ]);
        if (!metaResponse.ok || !imageResponse.ok) continue;
        const files = new Map([
          ['skin.json', await metaResponse.blob()],
          ['atlas.png', await imageResponse.blob()],
        ]);
        result.set(id, files);
      }
    } catch {
      // Missing optional built-in packs leave only the default built-in atlas.
    }
    return result;
  }

  importedArchiveNames() {
    const names = [];
    for (const path of this.importedSkin.keys()) {
      const match = /^anim\/([^/]+)\.anim\.json$/.exec(path);
      if (match) names.push(match[1]);
    }
    return names;
  }

  async animationArchives() {
    let server = [];
    try {
      const response = await this.fetchImpl('/anim/index.json', {cache: 'no-cache'});
      if (response.status === 404) server = [];
      else if (!response.ok) throw localizedError('skin_error.animation_index', { status: response.status });
      else server = (await response.json()).archives;
    } catch (error) {
      if (this.importedSkin.size === 0) throw error;
    }
    return [...new Set([...server, ...this.importedArchiveNames()])];
  }

  async animationScene(archive) {
    const imported = this.importedSkin.get(`anim/${archive}.anim.json`);
    if (imported) return imported.text();
    const response = await this.fetchImpl(`/anim/${encodeURIComponent(archive)}.anim.json`);
    if (!response.ok) throw localizedError('skin_error.archive_http', { archive, status: response.status });
    return response.text();
  }

  async animationTexture(archive, name) {
    const imported = this.importedSkin.get(`anim/textures/${archive}/${name}.png`);
    if (imported) return imported;
    const response = await this.fetchImpl(`/anim/textures/${encodeURIComponent(archive)}/${encodeURIComponent(name)}.png`);
    if (response.status === 404) return null;
    if (!response.ok) {
      throw localizedError('skin_error.texture_http', { archive, name, status: response.status });
    }
    return response.blob();
  }

  async readUi(name) {
    const imported = this.importedSkin.get(`ui/${name}.png`);
    if (imported) return imported;
    const response = await this.fetchImpl(uiUrl(name), { cache: 'force-cache' });
    if (!response.ok) return null;
    return response.blob();
  }
}
