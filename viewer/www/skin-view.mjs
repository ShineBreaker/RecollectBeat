// Browser-facing skin view.
//
// SkinCatalog owns the read-only resource protocol. This module owns browser image decoding,
// atlas uploads and skin status. Playback state stays with the viewer.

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
  }

  async load() {
    let report = null;
    for (const kind of ['arcade', 'builtin']) {
      try {
        const asset = kind === 'arcade'
          ? await this.catalog.readArcadeAtlas()
          : await this.catalog.readBuiltinAtlas();
        await this.decodeIntoCache(asset, kind);
        report ??= this.upload(kind);
      } catch (error) {
        if (this.cache) delete this.cache[kind];
        this.console.warn(`Cannot load ${kind} atlas`, error);
      }
    }
    if (!report) this.elements.stats.textContent = '未导出（几何示意）';
    try {
      const archives = await this.catalog.animationArchives?.() ?? [];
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
          this.onStatus(`动画导入失败：${result.reason?.message ?? result.reason}`);
        }
      }
    } catch (error) {
      this.console.warn('Animation import failed:', error);
      this.onStatus(`动画导入失败：${error.message ?? error}`);
    }
    return report;
  }

  async decodeIntoCache(asset, kind) {
    if (!asset) return;
    const image = await this.readImage(asset.blob);
    if (!image) throw new Error(`${kind} atlas failed to decode`);
    image.bitmap.close?.();
    (this.cache ??= {})[kind] = {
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
    const arcade = kind === 'arcade';
    this.loaded = { ...report, builtin: !arcade };
    this.elements.badge.textContent = arcade ? `skin ${report.sprites}` : `svg ${report.sprites}`;
    this.elements.stats.textContent =
      `${report.sprites} sprites · ${entry.width}×${entry.height}${arcade ? '' : ' · 自制 SVG'}`;
    this.onSkinReady(report, { arcade });
    if (!this.announced) {
      this.onStatus(arcade
        ? `原版贴图已加载：${report.sprites} 个 sprite`
        : `自制 SVG 皮肤已加载：${report.sprites} 个 sprite`);
      this.announced = true;
    }
    return report;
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
      this.elements.stats.textContent = '未导出（几何示意）';
      this.elements.badge.textContent = '';
      return null;
    }
    return this.upload(kind);
  }

  hasArcade() {
    return Boolean(this.cache?.arcade || this.animationCount || this.cardSelection?.hasStatic);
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
