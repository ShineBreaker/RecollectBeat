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
      const asset = await this.catalog.readAtlas();
      if (!asset) return null;
      const image = await this.readImage(asset.blob);
      if (!image) return null;
      const pixels = new Uint8Array(
        image.data.data.buffer,
        image.data.data.byteOffset,
        image.data.data.byteLength,
      );
      const viewer = this.getViewer();
      if (!viewer) throw new Error('renderer not ready');
      const report = viewer.setSkin(asset.manifest, pixels, image.width, image.height);
      this.loaded = report;
      this.elements.badge.textContent = `skin ${report.sprites}`;
      this.elements.stats.textContent = `${report.sprites} sprites · ${image.width}×${image.height}`;
      this.onSkinReady(report);
      this.onStatus(`原版贴图已加载：${report.sprites} 个 sprite`);
      return report;
    } catch (error) {
      this.elements.stats.textContent = '未导出（几何示意）';
      this.console.warn('skin not loaded:', error);
      return null;
    }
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
    const bitmap = await this.createImageBitmap(blob);
    const canvas = this.document.createElement('canvas');
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) return null;
    context.drawImage(bitmap, 0, 0);
    return {
      bitmap,
      canvas,
      context,
      data: context.getImageData(0, 0, bitmap.width, bitmap.height),
      width: bitmap.width,
      height: bitmap.height,
    };
  }
}
