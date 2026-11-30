// Browser audio lifecycle for the viewer.
//
// The page owns playback intent and status messages. This module owns WebAudio objects, decoded
// buffers, source replacement, clock offsets, and hit-sound playback. It has no DOM dependency.

export class AudioEngine {
  constructor(resources, contextFactory = defaultContextFactory) {
    this.resources = resources;
    this.contextFactory = contextFactory;
    this.context = null;
    this.masterGain = null;
    this.buffer = null;
    this.source = null;
    this.kind = null;
    this.src = null;
    this.ok = false;
    this.pending = false;
    this.token = 0;
    this.startOffset = 0;
    this.startContext = 0;
    this.offset = 0;
    this.volume = 0.8;
    this.sfxBuffers = new Map();
    this.sfxToken = 0;
    this.sfxLoading = null;
    this.sfxSet = 'default1';
    this.sfxPlayed = 0;
  }

  ensureContext() {
    if (!this.context) {
      const Context = this.contextFactory();
      if (!Context) return null;
      this.context = new Context();
      this.masterGain = this.context.createGain();
      this.masterGain.gain.value = this.volume;
      this.masterGain.connect(this.context.destination);
    }
    if (this.context.state === 'suspended') this.context.resume().catch(() => {});
    return this.context;
  }

  setVolume(volume) {
    this.volume = volume;
    if (this.masterGain) this.masterGain.gain.value = volume;
  }

  hasBuffer() {
    return this.buffer !== null;
  }

  isPlaying() {
    return this.source !== null;
  }

  isPending() {
    return this.pending;
  }

  kindName() {
    return this.kind;
  }

  sfxSetName() {
    return this.sfxSet;
  }

  setSfxSetName(set) {
    this.sfxSet = String(set);
  }

  sfxCount() {
    return this.sfxBuffers.size;
  }

  sfxPlayedCount() {
    return this.sfxPlayed;
  }

  setOffset(offset) {
    this.offset = Number.isFinite(offset) ? offset : 0;
  }

  clockTime(fallback, speed) {
    if (!this.context) return fallback;
    return this.startOffset + (this.context.currentTime - this.startContext) * speed + this.offset;
  }

  async loadFile(file, options) {
    const token = ++this.token;
    try {
      const data = await file.arrayBuffer();
      await this.decode(data, 'file', file.name, null, token, options);
    } catch (error) {
      if (token === this.token) {
        this.ok = false;
        options.onReadError?.(error);
      }
    }
  }

  async loadSong(song, options) {
    const token = ++this.token;
    try {
      const resource = await this.resources.audioData(song);
      if (resource) {
        await this.decode(resource.data, 'song', song.title, resource.url, token, options);
      }
    } catch (error) {
      if (token === this.token) {
        this.ok = false;
        options.onReadError?.(error);
      }
    }
  }

  async decode(data, kind, label, src, token, options) {
    const context = this.ensureContext();
    if (!context) return;
    try {
      const buffer = await context.decodeAudioData(data);
      if (token !== this.token) return;
      this.stopSource();
      this.buffer = buffer;
      this.kind = kind;
      this.src = src;
      this.ok = true;
      this.pending = false;
      this.startOffset = Math.max(0, Math.min(options.time, buffer.duration));
      this.startContext = context.currentTime;
      if (options.playing) this.startAt(options.time, options.speed);
    } catch (error) {
      if (token === this.token) {
        this.ok = false;
        options.onDecodeError?.(label, error);
      }
    }
  }

  seek(time, playing, speed) {
    if (!this.buffer) return;
    if (time < 0) {
      this.stopSource();
      this.pending = playing;
    } else if (playing) {
      this.startAt(time, speed);
    } else {
      this.stopSource();
      this.startOffset = Math.max(0, Math.min(time - this.offset, this.buffer.duration));
      this.startContext = this.context ? this.context.currentTime : 0;
      this.pending = false;
    }
  }

  startAt(time, speed) {
    const context = this.ensureContext();
    if (!context || !this.buffer) return;
    this.stopSource();
    if (time < 0) {
      this.pending = true;
      return;
    }
    const offset = Math.max(0, Math.min(time - this.offset, this.buffer.duration));
    const source = context.createBufferSource();
    source.buffer = this.buffer;
    source.playbackRate.value = speed;
    source.connect(this.masterGain || context.destination);
    source.onended = () => {
      if (this.source === source) this.source = null;
    };
    source.start(0, offset);
    this.source = source;
    this.startOffset = offset;
    this.startContext = context.currentTime;
    this.pending = false;
  }

  stopSource() {
    const source = this.source;
    this.source = null;
    if (!source) return;
    try {
      source.onended = null;
      source.stop();
    } catch {
      // The source may have ended between clearing the reference and stopping it.
    }
    source.disconnect();
  }

  clear() {
    this.token += 1;
    this.stopSource();
    this.buffer = null;
    this.src = null;
    this.kind = null;
    this.ok = false;
    this.pending = false;
  }

  async loadSfxSet(set, manifest) {
    this.sfxSet = String(set);
    const token = ++this.sfxToken;
    const context = this.ensureContext();
    if (!manifest || !context) {
      this.sfxBuffers = new Map();
      return;
    }
    const entries = await Promise.all(
      Object.entries(manifest).map(async ([key, file]) => {
        try {
          const data = await this.resources.sfxData(file);
          const buffer = await context.decodeAudioData(data);
          return [key, buffer];
        } catch {
          return null;
        }
      }),
    );
    if (this.sfxToken !== token) return;
    this.sfxBuffers = new Map(entries.filter(Boolean));
    this.sfxSet = set;
  }

  clearSfx() {
    this.sfxToken += 1;
    this.sfxBuffers = new Map();
  }

  ensureSfxLoaded(enabled, set, manifest) {
    if (!enabled || this.sfxBuffers.size > 0 || this.sfxLoading) return;
    this.sfxLoading = this.loadSfxSet(set, manifest).finally(() => {
      this.sfxLoading = null;
    });
  }

  playEvent(row, enabled) {
    if (!enabled || !this.context || this.sfxBuffers.size === 0) return;
    const [, player, , kind, grade] = row;
    let key = null;
    if (kind === 'hit') key = ['just', 'great', 'good'][grade] ?? null;
    else if (kind === 'tail-keep') key = 'long_end';
    else if (kind === 'point-keep') key = 'just';
    if (!key) return;
    let buffer = this.sfxBuffers.get(key) || null;
    if (!buffer && key === 'long_end') buffer = this.sfxBuffers.get('just') || null;
    if (!buffer) return;
    if (player === 1 && kind === 'hit') buffer = this.sfxBuffers.get('rival') || buffer;
    const source = this.context.createBufferSource();
    source.buffer = buffer;
    const gain = this.context.createGain();
    gain.gain.value = player === 0 ? 0.75 : 0.45;
    source.connect(gain).connect(this.masterGain || this.context.destination);
    source.start();
    this.sfxPlayed += 1;
  }

  snapshot(useSongAudio, useSfx) {
    return {
      kind: this.kind,
      src: this.src,
      ok: this.ok,
      pending: this.pending,
      playing: this.isPlaying(),
      duration: this.buffer?.duration ?? null,
      startOffset: this.startOffset,
      context: this.context?.state ?? null,
      contextTime: this.context?.currentTime ?? null,
      sfxSet: this.sfxSet,
      sfxLoaded: this.sfxBuffers.size,
      sfxPlayed: this.sfxPlayed,
      useSongAudio,
      useSfx,
    };
  }
}

function defaultContextFactory() {
  return globalThis.AudioContext || globalThis.webkitAudioContext || null;
}
