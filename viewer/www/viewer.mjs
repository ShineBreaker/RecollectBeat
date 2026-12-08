// JavaScript boundary for the wasm viewer binding.
//
// The generated binding exposes several snapshots as JSON strings. This adapter parses those
// strings once at the platform boundary and keeps the page independent from generated method names.

import { collectionRecord } from './collection.mjs';

function parseJson(value) {
  return typeof value === 'string' ? JSON.parse(value) : value;
}

export class ViewerBridge {
  constructor(raw) {
    this.raw = raw;
  }

  backend() {
    return this.raw.backend();
  }

  state() {
    return parseJson(this.raw.state_json());
  }

  loaded() {
    return parseJson(this.raw.loaded_json());
  }

  debug() {
    return parseJson(this.raw.debug_json());
  }

  diagnostics() {
    return parseJson(this.raw.diagnostics_json());
  }

  runToEnd() {
    return parseJson(this.raw.run_to_end());
  }

  setChart(text, name, identity = name) {
    const loaded = parseJson(this.raw.set_chart(text, name));
    this.chartKey = this.raw.collection_key(identity, text);
    this.loadCollection(this.collectionEnabled);
    return loaded;
  }

  setOptions(seed, side, opponent, mode, hiSpeed) {
    const loaded = parseJson(this.raw.set_options(seed, side, opponent, mode, hiSpeed));
    this.playerSide = side;
    this.loadCollection(this.collectionEnabled);
    return loaded;
  }

  // Older wasm bundles predate the gauge selection; keep working until www/pkg is rebuilt.
  setGaugeMode(gauge) {
    if (typeof this.raw.set_gauge_mode !== 'function') return this.loaded();
    return parseJson(this.raw.set_gauge_mode(gauge));
  }

  async loadCollection(enabled) {
    this.collectionEnabled = enabled;
    const generation = this.collectionGeneration = (this.collectionGeneration ?? 0) + 1;
    if (!this.chartKey) return;
    this.raw.apply_collection('{}', false);
    if (!enabled) return;
    try {
      const row = await collectionRecord(this.recordKey);
      if (generation === this.collectionGeneration) this.raw.apply_collection(row, true);
    } catch (error) {
      console.warn('Just Collection record unavailable', error);
    }
  }

  get recordKey() {
    return this.chartKey + '/' + (this.playerSide ?? 0);
  }

  async finishCollection() {
    const result = this.raw.completed_collection();
    if (!result || !this.chartKey) return;
    const key = this.recordKey;
    try {
      await collectionRecord(key, old => this.raw.merge_collections(old, result));
      if (this.recordKey === key && this.collectionEnabled) await this.loadCollection(true);
    } catch (error) {
      console.warn('Just Collection record could not be saved', error);
    }
  }

  setSkin(manifest, pixels, width, height) {
    return parseJson(this.raw.set_skin(manifest, pixels, width, height));
  }

  async loadAnimations(catalog, decode, archives) {
    try {
      for (const archive of archives ?? await catalog.animationArchives()) {
        const json = await catalog.animationScene(archive);
        const textures = parseJson(this.raw.animation_archive(archive, json));
        for (const name of textures) {
          const blob = await catalog.animationTexture(archive, name);
          if (!blob) continue; // The archive compiler checks required images at finish.
          const image = await decode(blob);
          if (!image) throw new Error(`Animation image failed to decode: ${name}`);
          this.raw.animation_image(name, image.width, image.height, new Uint8Array(image.data.data.buffer));
          image.bitmap.close?.();
        }
        this.raw.finish_animation_archive();
      }
      return this.raw.install_animations();
    } catch (error) {
      this.raw.cancel_animation_import();
      throw error;
    }
  }

  enableAnimations(enabled) { this.raw.enable_animations(enabled); }

  timeline(bins) {
    if (typeof this.raw.timeline_json !== 'function') return null;
    return parseJson(this.raw.timeline_json(bins));
  }

  events(since = 0) {
    if (typeof this.raw.events_json !== 'function') return { total: 0, events: [] };
    return parseJson(this.raw.events_json(since));
  }

  validateCapture(observationsJson, frameOffset) {
    return parseJson(this.raw.validate_capture(observationsJson, frameOffset));
  }

  validateRouteCapture(observationsJson) {
    return parseJson(this.raw.validate_route_capture(observationsJson));
  }

  needsRender() {
    return this.raw.needs_render();
  }

  advance(time) {
    this.raw.advance(time);
  }

  pointer(id, kind, x, y, time) {
    return this.raw.pointer(id, kind, x, y, time);
  }

  clearInput() {
    this.raw.clear_input();
  }

  resize(width, height) {
    this.raw.resize(width, height);
  }

  setSpeed(speed) {
    this.raw.set_speed(speed);
  }

  setSkinEnabled(enabled) {
    this.raw.set_skin_enabled(enabled);
  }

  setObjectScale(scale) {
    this.raw.set_object_scale(scale);
  }

  setMultiFxClassic(classic) {
    this.raw.set_multi_fx_classic(classic);
  }

  setHitStyles(alternateLower, alternateUpper) {
    this.raw.set_hit_styles(alternateLower, alternateUpper);
  }

  setBackgroundStyle(style) {
    this.raw.set_background_style(style);
  }

  setFrameStyle(style) {
    this.raw.set_frame_style(style);
  }

  setRingXs(xs) {
    this.raw.set_ring_xs(Float32Array.from(xs));
  }
}
