// One selection movie follows the browsed song through filtering, scrolling and list rebuilds.
import { ViewerBridge } from './viewer.mjs';

export class CardSelection {
  constructor(createViewer, builtinTouch, columns) {
    this.columns = columns;
    this.createViewer = createViewer;
    this.builtinTouch = builtinTouch;
    this.frame = document.createElement('div');
    this.frame.className = 'card-selection';
    this.frame.setAttribute('aria-hidden', 'true');
    this.frame.append(document.createElement('i'), document.createElement('i'));
    this.external = true;
    new IntersectionObserver(([entry]) => { this.visible = entry.isIntersecting; }).observe(this.frame);
    new ResizeObserver(([entry]) => {
      this.width = entry.contentRect.width;
      this.height = entry.contentRect.height;
    }).observe(this.frame);
  }

  attach(row) {
    if (row === this.frame.parentElement) return;
    if (row) row.prepend(this.frame);
    else this.frame.remove();
    this.start = null;
    this.lastTick = -1;
  }

  select(enabled) {
    this.external = enabled;
    this.columns.pitch = enabled && this.importedPitch?.length ? this.importedPitch : [328, 154];
    this.columns.resize();
    const root = document.documentElement.style;
    if (enabled && this.shadowUrl) root.setProperty('--card-shadow', `url("${this.shadowUrl}")`);
    else root.removeProperty('--card-shadow');
    this.frame.classList.toggle('external-skin', enabled);
    this.frame.classList.remove('has-movie');
    this.lastTick = -1;
  }

  touch(row) {
    if (!row) return;
    this.touched?.style.removeProperty('--card-dx');
    this.touched?.style.removeProperty('--card-dy');
    this.touched?.style.removeProperty('--shadow-alpha');
    this.touched = row;
    this.touchStart = null;
    this.touchStep = -1;
  }

  async load(catalog, decode, archives) {
    this.normalTouch = JSON.parse(this.builtinTouch());
    // Older skins supply only the static plate. Preserve its authored alpha below the card.
    const [plate, shadow] = await Promise.all([
      catalog.readUi('card_select').catch(() => null),
      (async () => {
        if (archives.includes('music')) {
          const image = await catalog.animationTexture('music', 'card_base_sdw');
          if (image) return image;
        }
        return catalog.readUi('card_base_sdw');
      })().catch(() => null),
    ]);
    this.viewer?.raw.free();
    this.viewer = this.importedPitch = this.importedTouch = null;
    this.frame.querySelector('canvas')?.remove();
    this.frame.style.removeProperty('--external-plate');
    if (this.shadowUrl) URL.revokeObjectURL(this.shadowUrl);
    if (this.plateUrl) URL.revokeObjectURL(this.plateUrl);
    this.shadowUrl = shadow ? URL.createObjectURL(shadow) : null;
    this.plateUrl = plate ? URL.createObjectURL(plate) : null;
    this.hasStatic = Boolean(plate || shadow);
    if (plate) this.frame.style.setProperty('--external-plate', `url("${this.plateUrl}")`);
    if (!archives.includes('music')) return 0;
    const canvas = document.createElement('canvas');
    const viewer = new ViewerBridge(await this.createViewer(canvas));
    try {
      const count = await viewer.loadAnimations(catalog, decode, ['music']);
      this.importedTouch = JSON.parse(viewer.raw.card_touch_frames());
      this.importedPitch = viewer.raw.card_pitch();
      const metadata = Number(Boolean(this.importedTouch)) + Number(this.importedPitch.length === 2);
      if (count) {
        this.viewer = viewer;
        this.frame.append(canvas);
        return count + metadata;
      }
      return metadata;
    } finally {
      if (!this.viewer) viewer.raw.free();
    }
  }

  draw(now) {
    if (this.touched && this.normalTouch) {
      this.touchStart ??= now;
      const step = Math.floor((now - this.touchStart) * 60 / 1000);
      const poses = (this.external && this.importedTouch) || this.normalTouch;
      if (step !== this.touchStep) {
        this.touchStep = step;
        const [x, y, alpha] = poses[Math.min(step, poses.length - 1)];
        const style = this.touched.style;
        style.setProperty('--card-dx', `${100 * x / 322}%`);
        style.setProperty('--card-dy', `${100 * y / 152}%`);
        style.setProperty('--shadow-alpha', alpha);
      }
      if (step >= poses.length - 1 || !this.touched.isConnected) this.touched = null;
    }
    if (!this.viewer || !this.external || !this.visible || !this.frame.isConnected) return;
    const width = Math.round(this.width * devicePixelRatio);
    const height = Math.round(this.height * devicePixelRatio);
    if (!(width > 0 && height > 0)) return;
    this.start ??= now;
    const tick = Math.floor((now - this.start) * 60 / 1000);
    if (tick === this.lastTick && width === this.lastWidth && height === this.lastHeight) return;
    try {
      this.viewer.raw.draw_card_selection(tick, width, height);
      this.frame.classList.add('has-movie');
      this.lastTick = tick;
      this.lastWidth = width;
      this.lastHeight = height;
    } catch (error) {
      this.frame.classList.remove('has-movie');
      this.viewer.raw.free();
      this.viewer = null;
      console.warn('Selection movie failed to render', error);
    }
  }
}
