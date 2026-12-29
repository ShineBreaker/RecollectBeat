// JavaScript boundary for the wasm viewer binding.
//
// The generated binding exposes several snapshots as JSON strings. This adapter parses those
// strings once at the platform boundary and keeps the page independent from generated method names.
// Judgement polling also has a packed Float64Array path that avoids JSON entirely.

import { collectionRecord } from './collection.mjs';
import { localizedError } from './i18n.mjs';

export const PACKED_EVENTS_HEADER = 2;
export const PACKED_EVENT_STRIDE = 8;
export const PACKED_SFX_SCHEDULE_STRIDE = 4;
export const EVENT_KIND = Object.freeze({
  hit: 0,
  headMiss: 1,
  tickKeep: 2,
  tickMiss: 3,
  tailKeep: 4,
  tailMiss: 5,
  pointKeep: 6,
  pointMiss: 7,
  autoMiss: 8,
});

const DEFAULT_ENUMS = Object.freeze({
  CollectionVisibility: Object.freeze({ Hidden: 0, Shown: 1 }),
  FeatureToggle: Object.freeze({ Disabled: 0, Enabled: 1 }),
  HitStyleChoice: Object.freeze({ Standard: 0, Alternate: 1 }),
  MultiFxChoice: Object.freeze({ Standard: 0, Classic: 1 }),
  OpponentVisibilityChoice: Object.freeze({ Hidden: 0, Shown: 1 }),
});

function parseJson(value) {
  return typeof value === 'string' ? JSON.parse(value) : value;
}

export class ViewerBridge {
  constructor(raw, enums = DEFAULT_ENUMS) {
    this.raw = raw;
    this.enums = enums;
  }

  backend() {
    return this.raw.backend();
  }

  state() {
    return parseJson(this.raw.state_json());
  }

  hud() {
    if (typeof this.raw.hud_json !== 'function') return this.state();
    return parseJson(this.raw.hud_json());
  }

  calibration(audioDriven, contaminated) {
    if (typeof this.raw.calibration_json !== 'function') return null;
    return parseJson(this.raw.calibration_json(Boolean(audioDriven), Boolean(contaminated)));
  }

  clearChart() {
    if (typeof this.raw.clear_chart !== 'function') return false;
    this.raw.clear_chart();
    this.chartKey = null;
    return true;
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
    const loaded = parseJson(this.raw.set_options(
      seed,
      side,
      opponent ? this.enums.OpponentVisibilityChoice.Shown : this.enums.OpponentVisibilityChoice.Hidden,
      mode,
      hiSpeed,
    ));
    this.playerSide = side;
    this.loadCollection(this.collectionEnabled);
    return loaded;
  }

  setFallMode(mode) {
    if (typeof this.raw.set_fall_mode !== 'function') return this.loaded();
    return parseJson(this.raw.set_fall_mode(mode));
  }

  setMods(snapshot) {
    if (typeof this.raw.set_mods !== 'function') return this.loaded();
    return parseJson(this.raw.set_mods(JSON.stringify(snapshot)));
  }

  runReport(player = 0) {
    if (typeof this.raw.run_report_json !== 'function') return null;
    return parseJson(this.raw.run_report_json(player));
  }

  profile(rows) {
    if (typeof this.raw.profile_json !== 'function') return null;
    return parseJson(this.raw.profile_json(JSON.stringify(rows)));
  }

  analyzeChart(text, corpus = []) {
    if (typeof this.raw.analyze_chart_json !== 'function') return null;
    return parseJson(this.raw.analyze_chart_json(text, JSON.stringify(corpus)));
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
    this.raw.apply_collection('{}', this.enums.CollectionVisibility.Hidden);
    if (!enabled) return;
    try {
      const row = await collectionRecord(this.recordKey);
      if (generation === this.collectionGeneration) {
        this.raw.apply_collection(row, this.enums.CollectionVisibility.Shown);
      }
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

  hudFrame(rate = 1) {
    const ptr = this.raw.hud_frame(rate);
    if (!ptr) return null;
    if (this.words?.buffer !== this.memory.buffer || this.words?.byteOffset !== ptr) {
      this.words = new Int32Array(this.memory.buffer, ptr, 64);
    }
    return this.words;
  }

  setFallbackSkin(manifest, pixels, width, height) {
    this.raw.set_fallback_skin(manifest, pixels, width, height);
  }

  setSkin(manifest, pixels, width, height) {
    return parseJson(this.raw.set_skin(manifest, pixels, width, height));
  }

  async loadAnimations(catalog, decode, archives) {
    const install = await this.stageAnimations(catalog, decode, archives);
    return install();
  }

  async stageAnimations(catalog, decode, archives) {
    const gauges = new Map();
    try {
      for (const archive of archives ?? await catalog.animationArchives()) {
        const json = await catalog.animationScene(archive);
        const binding = catalog.bindings?.get(archive);
        const textures = parseJson(binding
          ? this.raw.selected_archive(binding.archive, json, JSON.stringify(binding))
          : this.raw.animation_archive(archive, json));
        const names = Object.entries(parseJson(this.raw.pending_gauges?.() ?? '{}'));
        const images = new Map();
        for (const name of textures) {
          const blob = await catalog.animationTexture(archive, name);
          if (!blob) continue; // The archive compiler checks required images at finish.
          const image = await decode(blob);
          if (!image) throw localizedError('viewer.animation_image_decode_failed', { name });
          this.raw.animation_image(name, image.width, image.height, new Uint8Array(image.data.data.buffer));
          if (names.some(([, list]) => list.includes(name))) images.set(name, image.canvas);
          image.bitmap.close?.();
        }
        for (const [role, list] of names) {
          gauges.set(role, { data: this.raw.bake_gauge(role), images: list.map(name => images.get(name)) });
        }
        this.raw.finish_animation_archive();
      }
      return () => {
        const count = this.raw.install_animations();
        this.gauges = gauges;
        return count + gauges.size;
      };
    } catch (error) {
      this.raw.cancel_animation_import();
      throw error;
    }
  }

  enableAnimations(enabled) {
    this.raw.enable_animations(enabled ? this.enums.FeatureToggle.Enabled : this.enums.FeatureToggle.Disabled);
  }

  timeline(bins) {
    if (typeof this.raw.timeline_json !== 'function') return null;
    return parseJson(this.raw.timeline_json(bins));
  }

  events(since = 0) {
    if (typeof this.raw.events_json !== 'function') return { total: 0, events: [] };
    return parseJson(this.raw.events_json(since));
  }

  // Header: [total, row_count]; each row:
  // [frame, player, note_index, kind, grade, x, y, sfx].
  eventsPacked(since = 0) {
    if (typeof this.raw.events_packed !== 'function') return null;
    const value = this.raw.events_packed(since);
    if (value == null) return null;
    const packed = value instanceof Float64Array ? value : Float64Array.from(value);
    if (packed.length < PACKED_EVENTS_HEADER) {
      throw new Error('invalid packed judgement event header');
    }
    const total = packed[0];
    const count = packed[1];
    if (
      !Number.isInteger(total) ||
      total < count ||
      !Number.isInteger(count) ||
      count < 0 ||
      packed.length !== PACKED_EVENTS_HEADER + count * PACKED_EVENT_STRIDE
    ) {
      throw new Error('invalid packed judgement event rows');
    }
    return packed;
  }

  // Header: [row_count]; each row: [frame, player, sound_key, is_hit].
  sfxSchedule() {
    if (typeof this.raw.sfx_schedule_packed !== 'function') return null;
    const value = this.raw.sfx_schedule_packed();
    if (value == null) return null;
    const packed = value instanceof Float64Array ? value : Float64Array.from(value);
    if (packed.length < 1) throw new Error('invalid SFX schedule header');
    const count = packed[0];
    if (
      !Number.isInteger(count) ||
      count < 0 ||
      packed.length !== 1 + count * PACKED_SFX_SCHEDULE_STRIDE
    ) {
      throw new Error('invalid SFX schedule rows');
    }
    return packed;
  }

  // Header: [row_count]; each row: [chart_s, voice_code].
  nightcoreSchedule() {
    if (typeof this.raw.nightcore_schedule_packed !== 'function') return null;
    const value = this.raw.nightcore_schedule_packed();
    if (value == null) return null;
    const packed = value instanceof Float64Array ? value : Float64Array.from(value);
    if (packed.length < 1) return null;
    const count = packed[0];
    if (!Number.isInteger(count) || count < 0 || packed.length !== 1 + count * 2) {
      throw new Error('invalid Nightcore schedule rows');
    }
    return packed;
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

  step(time, onStep) {
    if (!this.raw.step) {
      this.raw.advance(time);
      const total = this.events(0xffffffff).total;
      if (onStep) onStep(total);
      return total;
    }
    const total = this.raw.step(time);
    if (onStep) onStep(total);
    return total;
  }

  advance(time, onStep) {
    if (!this.raw.step) return this.step(time, onStep);
    try {
      const total = this.raw.step(time);
      if (onStep) onStep(total);
      return total;
    } finally {
      this.raw.draw_pending();
    }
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
    this.raw.set_skin_enabled(enabled ? this.enums.FeatureToggle.Enabled : this.enums.FeatureToggle.Disabled);
  }

  setObjectScale(scale) {
    this.raw.set_object_scale(scale);
  }

  setPerspective(enabled, tiltDeg, laneCoverPercent, sceneScale) {
    this.raw.set_perspective(Boolean(enabled), tiltDeg, laneCoverPercent, sceneScale);
  }

  setMultiFxClassic(classic) {
    this.raw.set_multi_fx_classic(
      classic ? this.enums.MultiFxChoice.Classic : this.enums.MultiFxChoice.Standard,
    );
  }

  setHitStyles(alternateLower, alternateUpper) {
    this.raw.set_hit_styles(
      alternateLower ? this.enums.HitStyleChoice.Alternate : this.enums.HitStyleChoice.Standard,
      alternateUpper ? this.enums.HitStyleChoice.Alternate : this.enums.HitStyleChoice.Standard,
    );
  }

  // Style -1 is the plain default; `>>> 0` maps it to the renderer's u32::MAX sentinel.
  setBackgroundStyle(style) {
    this.raw.set_background_style(style >>> 0);
  }

  setFrameStyle(style) {
    this.raw.set_frame_style(style >>> 0);
  }

  setJudgeAreaOverlay(enabled) {
    this.raw.set_judge_area_overlay(
      enabled ? this.enums.FeatureToggle.Enabled : this.enums.FeatureToggle.Disabled,
    );
  }

  setRingXs(xs) {
    this.raw.set_ring_xs(Float32Array.from(xs));
  }
}
