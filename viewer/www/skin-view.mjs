// Browser-facing skin view.
//
// SkinCatalog owns the read-only resource protocol. This module owns browser image decoding,
// atlas upload, skin status projection and the softened card selection style. Playback state and
// renderer policy remain behind the injected callbacks.

export class SkinView {
  constructor({
    catalog,
    elements,
    getViewer,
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
    try {
      this.arcadeAsset = await this.catalog.readArcadeAtlas().catch(() => null);
      const builtinAsset = await this.catalog.readBuiltinAtlas().catch(() => null);
      const initial = this.arcadeAsset ?? builtinAsset;
      if (!initial) return null;
      // Both atlases are decoded once and kept resident: the 原版贴图 toggle swaps between
      // them by re-uploading pixels instead of re-decoding. The arcade upload happens first
      // when present, so the renderer never flashes the builtin look for a frame.
      await this.decodeIntoCache(builtinAsset, 'builtin');
      if (this.arcadeAsset) await this.decodeIntoCache(this.arcadeAsset, 'arcade');
      const report = this.upload(this.arcadeAsset ? 'arcade' : 'builtin');
      if (!report) return null;
      return report;
    } catch (error) {
      this.elements.stats.textContent = '未导出（几何示意）';
      this.console.warn('skin not loaded:', error);
      return null;
    }
  }

  async decodeIntoCache(asset, kind) {
    if (!asset) return;
    const image = await this.readImage(asset.blob);
    if (!image) throw new Error(`${kind} atlas failed to decode`);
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

  // The 原版贴图 checkbox: on means the exported arcade atlas, off means the builtin svg.
  // Without an export the checkbox stays disabled and the svg skin is the only look;
  // the geometry fallback is no longer reachable from the ui.
  select(arcade) {
    const kind = arcade && this.cache?.arcade ? 'arcade' : 'builtin';
    if (!this.cache?.[kind]) return null;
    this.announced = true;
    return this.upload(kind);
  }

  hasArcade() {
    return Boolean(this.arcadeAsset);
  }

  async softenCardSelect() {
    try {
      const sourceBlob = await this.catalog.readUi('card_select');
      if (!sourceBlob) return false;
      const image = await this.readImage(sourceBlob);
      if (!image) return false;
      const data = image.data.data;
      for (let i = 0; i < data.length; i += 4) {
        const r = data[i];
        const g = data[i + 1];
        const b = data[i + 2];
        const a = data[i + 3];
        if (a > 20 && a < 200 && r > 150 && b > 100 && g < r - 40) {
          data[i + 3] = Math.round(a * 0.25);
        }
      }
      image.context.putImageData(image.data, 0, 0);
      const blob = await new Promise((resolve) => image.canvas.toBlob(resolve, 'image/png'));
      if (!blob) return false;
      this.document.documentElement.style.setProperty(
        '--card-select-url',
        `url("${this.url.createObjectURL(blob)}")`,
      );
      return true;
    } catch {
      return false;
    }
  }

  report() {
    return this.loaded;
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
