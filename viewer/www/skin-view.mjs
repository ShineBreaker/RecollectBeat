// Browser-facing skin view.
//
// SkinCatalog owns the read-only resource protocol. This module owns browser image decoding,
// atlas uploads and skin status. Playback state stays with the viewer.

import { errorDescriptor, t } from './i18n.mjs';

export class SkinView {
  constructor({
    catalog,
    elements,
    getViewer,
    cardSelection,
    onSkinReady,
    onStatus,
    documentRef = globalThis.document,
    // createImageBitmap rejects any receiver other than the global object ("Illegal
    // invocation"), so the default keeps the window binding instead of the bare function.
    createImageBitmapRef = globalThis.createImageBitmap?.bind(globalThis),
    urlRef = globalThis.URL,
    consoleRef = globalThis.console,
  }) {
    this.catalog = catalog;
    this.elements = elements;
    this.cardSelection = cardSelection;
    this.getViewer = getViewer;
    this.onSkinReady = onSkinReady;
    this.onStatus = onStatus;
    this.document = documentRef;
    this.createImageBitmap = createImageBitmapRef;
    this.url = urlRef;
    this.console = consoleRef;
    this.loaded = null;
    this.labelState = { kind: 'geometry' };
  }

  async load() {
    let report = null;
    this.cache = {};
    for (const kind of ['builtin', 'arcade']) {
      try {
        const asset = kind === 'arcade'
          ? await this.catalog.readArcadeAtlas()
          : await this.catalog.readBuiltinAtlas();
        const entry = await this.decode(asset, kind);
        if (!entry) continue;
        this.cache[kind] = entry;
        if (kind === 'builtin') {
          this.getViewer()?.setFallbackSkin?.(entry.manifest, entry.pixels, entry.width, entry.height);
        } else report = this.upload(kind);
      } catch (error) {
        if (this.cache) delete this.cache[kind];
        this.console.warn(`Cannot load ${kind} atlas`, error);
      }
    }
    report ??= this.upload('builtin');
    if (!report) {
      this.getViewer()?.setSkinEnabled?.(false);
      this.loaded = null;
      this.labelState = { kind: 'geometry' };
      this.applyLabels();
    }
    try {
      const archives = await this.catalog.animationArchives?.() ?? [];
      this.animationArchiveNamesList = archives;
      const decode = blob => this.readImage(blob);
      const loads = await Promise.allSettled([
        this.getViewer().loadAnimations?.(this.catalog, decode, archives.filter(name => name !== 'music')),
        this.cardSelection?.load(this.catalog, decode, archives),
      ]);
      this.animationCount = 0;
      for (const result of loads) {
        if (result.status === 'fulfilled') this.animationCount += result.value ?? 0;
        else {
          this.console.warn('Animation import failed', result.reason);
          this.onStatus('skin.animation_load_failed', { reason: errorDescriptor(result.reason) });
        }
      }
    } catch (error) {
      this.console.warn('Animation import failed:', error);
      this.onStatus('skin.animation_load_failed', { reason: errorDescriptor(error) });
    }
    return report;
  }

  async install(asset, catalog) {
    const entry = await this.decode(asset, 'arcade');
    const viewer = this.getViewer();
    const keys = [...catalog.bindings.keys()];
    const decode = blob => this.readImage(blob);
    const install = await viewer.stageAnimations(catalog, decode, keys.filter(key => key !== 'music'));
    const previous = this.cache.arcade;
    const wasBuiltin = this.loaded?.builtin;
    try {
      this.cache.arcade = entry;
      this.upload('arcade');
      this.animationCount = install();
    } catch (error) {
      viewer.raw.cancel_animation_import();
      this.cache.arcade = previous;
      this.upload(wasBuiltin || !previous ? 'builtin' : 'arcade');
      throw error;
    }
    this.animationArchiveNamesList = [...catalog.bindings.values()].map(item => item.archive);
    viewer.enableAnimations(true);
    try {
      this.animationCount += await this.cardSelection.load(catalog, decode, keys);
    } catch (error) {
      this.onStatus('skin.animation_load_failed', { reason: errorDescriptor(error) });
    }
    this.cardSelection.select(true);
  }

  async decode(asset, kind) {
    if (!asset) return;
    const image = await this.readImage(asset.blob);
    if (!image) throw new Error(`${kind} atlas failed to decode`);
    image.bitmap.close?.();
    return {
      canvas: image.canvas,
      atlas: JSON.parse(asset.manifest),
      manifest: asset.manifest,
      width: image.width,
      height: image.height,
      pixels: new Uint8Array(
        image.data.data.buffer,
        image.data.data.byteOffset,
        image.data.data.byteLength,
      ),
    };
  }

  upload(kind) {
    const entry = this.cache?.[kind];
    if (!entry) return null;
    const viewer = this.getViewer();
    if (!viewer) throw new Error('renderer not ready');
    const report = viewer.setSkin(entry.manifest, entry.pixels, entry.width, entry.height);
    viewer.setSkinEnabled?.(true);
    const arcade = kind === 'arcade';
    this.loaded = { ...report, builtin: !arcade };
    this.labelState = {
      kind: 'atlas',
      arcade,
      sprites: report.sprites,
      width: entry.width,
      height: entry.height,
    };
    this.applyLabels();
    this.onSkinReady(report, { arcade });
    if (!this.announced) {
      this.onStatus(
        arcade ? 'skin.loaded_external' : 'skin.loaded_builtin',
        { count: report.sprites },
      );
      this.announced = true;
    }
    return report;
  }

  applyLabels() {
    const badge = this.elements?.badge;
    const stats = this.elements?.stats;
    const state = this.labelState;
    if (state?.kind === 'atlas') {
      if (badge) {
        badge.textContent = t(state.arcade ? 'skin.badge_external' : 'skin.badge_builtin', {
          count: state.sprites,
        });
      }
      if (stats) {
        stats.textContent = t(state.arcade ? 'skin.stats' : 'skin.stats_builtin', {
          count: state.sprites,
          width: state.width,
          height: state.height,
        });
      }
    } else if (state?.kind === 'none') {
      if (badge) badge.textContent = '';
      if (stats) stats.textContent = t('skin.builtin_geometry');
    } else {
      if (badge) badge.textContent = t('skin.badge_builtin_plain');
      if (stats) stats.textContent = t('skin.builtin_geometry');
    }
  }

  refreshLabels() {
    this.applyLabels();
  }

  initializeLabels() {
    if (this.elements?.badge) this.elements.badge.textContent = t('skin.badge_builtin_plain');
  }

  // The same switch controls external movies when only animation assets are installed.
  select(arcade) {
    const kind = arcade && this.cache?.arcade ? 'arcade' : 'builtin';
    this.announced = true;
    this.cardSelection?.select(arcade);
    this.getViewer()?.enableAnimations?.(arcade);
    if (!this.cache?.[kind]) {
      this.getViewer()?.setSkinEnabled?.(false);
      this.loaded = null;
      this.labelState = { kind: 'none' };
      this.applyLabels();
      return null;
    }
    return this.upload(kind);
  }

  hasArcade() {
    return Boolean(this.cache?.arcade || this.animationCount || this.cardSelection?.hasStatic);
  }

  // Animation archive names seen by the latest load(); the visual settings
  // picker derives its stage-background/frame options from this list.
  animationArchiveNames() {
    return this.animationArchiveNamesList ?? [];
  }

  report() {
    if (!this.loaded && !this.animationCount) return null;
    return { sprites: 0, ...this.loaded, animationScenes: this.animationCount ?? 0 };
  }

  async readImage(blob) {
    // headless Chromium (and some drivers) refuse createImageBitmap on SVG blobs even
    // though the same document renders them; <img> + canvas is the portable rasterizer.
    const bitmap = blob.type === 'image/svg+xml'
      ? await this.decodeSvgImage(blob)
      : await this.createImageBitmap(blob);
    const canvas = this.document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) return null;
    context.drawImage(bitmap.drawSource ?? bitmap, 0, 0);
    return {
      bitmap,
      canvas,
      context,
      data: context.getImageData(0, 0, bitmap.width, bitmap.height),
      width: bitmap.width,
      height: bitmap.height,
    };
  }

  async decodeSvgImage(blob) {
    const url = this.url.createObjectURL(blob);
    try {
      const img = this.document.createElement('img');
      const loaded = new Promise((resolve, reject) => {
        img.addEventListener('load', resolve, { once: true });
        img.addEventListener('error', () => reject(new Error('svg image failed to decode')), { once: true });
      });
      img.src = url;
      await loaded;
      return { width: img.naturalWidth, height: img.naturalHeight, drawSource: img };
    } finally {
      // The object URL must stay alive until drawImage ran; callers draw synchronously right
      // after this resolves, so revoke lazily instead of immediately.
      setTimeout(() => this.url.revokeObjectURL(url), 10000);
    }
  }
}
