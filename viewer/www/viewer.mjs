// JavaScript boundary for the wasm viewer binding.
//
// The generated binding exposes several snapshots as JSON strings. This adapter parses those
// strings once at the platform boundary and keeps the page independent from generated method names.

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

  setChart(text, name) {
    return parseJson(this.raw.set_chart(text, name));
  }

  setOptions(seed, side, opponent, mode, hiSpeed) {
    return parseJson(this.raw.set_options(seed, side, opponent, mode, hiSpeed));
  }

  setSkin(manifest, pixels, width, height) {
    return parseJson(this.raw.set_skin(manifest, pixels, width, height));
  }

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

  setRingXs(xs) {
    this.raw.set_ring_xs(Float32Array.from(xs));
  }
}
