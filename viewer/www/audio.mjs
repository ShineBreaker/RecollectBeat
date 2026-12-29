// Browser audio lifecycle for the viewer.
//
// The page owns playback intent and status messages. This module owns WebAudio objects, decoded
// buffers, source replacement, clock offsets, and hit-sound playback. It has no DOM dependency.

import { EVENT_KIND, PACKED_EVENTS_HEADER, PACKED_EVENT_STRIDE } from './viewer.mjs';
import { TempoMap, wsolaStretchChannels } from './mods.mjs';

export class AudioEngine {
  constructor(resources, contextFactory = defaultContextFactory) {
    this.resources = resources;
    this.contextFactory = contextFactory;
    this.context = null;
    this.masterGain = null;
    this.sfxGains = [];
    this.buffer = null;
    this.source = null;
    this.kind = null;
    this.src = null;
    this.ok = false;
    this.token = 0;
    this.startOffset = 0;
    this.startContext = 0;
    this.userOffset = 0;
    this.bufferId = 0;
    this.listeners = new Set();
    this.volume = 0.8;
    this.sfxBuffers = new Map();
    this.sfxToken = 0;
    this.skinCues = new Map();
    this.firstTime = 0;
    this.sfxLoading = null;
    this.sfxSet = 'default1';
    this.sfxPlayed = 0;
    this.seenSfx = new Set();
    this.scheduleRows = null;
    this.scheduleMode = null;
    this.scheduleCursor = 0;
    this.scheduleTimes = null;
    this.scheduledSources = new Set();
    this.scheduleLookahead = 0.25;
    this.sfxEnabled = true;
    this.songGain = null;
    this.songMuted = false;
    this.tempo = TempoMap.identity();
    this.pitchPreserve = true;
    this.stretchedBuffer = null;
    this.stretchedKey = null;
    this.stretchedSource = false;
    this.nightcoreGain = null;
    this.nightcoreBuffers = null;
    this.nightcoreTimes = null;
    this.nightcoreKinds = null;
    this.nightcoreCursor = 0;
    this.scheduledNightcore = new Set();
  }

  ensureContext() {
    if (!this.context) {
      const Context = this.contextFactory();
      if (!Context) return null;
      // Interactive latency hint: hit sounds must land as close to the tap as the
      // browser allows; fall back to the default context where the hint is rejected.
      try {
        this.context = new Context({ latencyHint: 'interactive' });
      } catch {
        this.context = new Context();
      }
      this.masterGain = this.context.createGain();
      this.masterGain.gain.value = this.volume;
      this.masterGain.connect(this.context.destination);
      this.songGain = this.context.createGain();
      this.songGain.gain.value = this.songMuted ? 0 : 1;
      this.songGain.connect(this.masterGain);
      this.nightcoreGain = this.context.createGain();
      this.nightcoreGain.gain.value = 0.28;
      this.nightcoreGain.connect(this.songGain);
      this.context.onstatechange = () => {
        this.emit({
          type: 'context',
          reason: 'statechange',
          resource: this.resource(),
          driving: this.isDrivingClock(),
        });
      };
    }
    if (this.context.state === 'suspended') this.context.resume().catch(() => {});
    return this.context;
  }

  subscribe(listener) {
    this.listeners.add(listener);
    return () => this.unsubscribe(listener);
  }

  unsubscribe(listener) {
    this.listeners.delete(listener);
  }

  emit(event) {
    for (const listener of [...this.listeners]) {
      try {
        listener(event);
      } catch {
        // One broken listener must never fail the calling audio operation or decode.
      }
    }
  }

  /// Wait until the context is actually running (covers the async suspended -> running window).
  async ensureRunning(timeoutMs = 500) {
    if (!this.context) return false;
    if (this.context.state === 'running') return true;
    let timer = null;
    const timeout = new Promise((resolve) => {
      timer = setTimeout(resolve, timeoutMs);
    });
    try {
      await Promise.race([
        Promise.resolve()
          .then(() => this.context.resume())
          .catch(() => {}),
        timeout,
      ]);
    } finally {
      clearTimeout(timer);
    }
    return this.context.state === 'running';
  }

  setVolume(volume) {
    this.volume = volume;
    if (this.masterGain) this.masterGain.gain.value = volume;
  }

  setSongMuted(muted) {
    this.songMuted = Boolean(muted);
    if (this.songGain) this.songGain.gain.value = this.songMuted ? 0 : 1;
  }

  setTempo(tempo, pitchPreserve = true) {
    const next = tempo ?? TempoMap.identity();
    const preserve = Boolean(pitchPreserve);
    const previousKey = this.tempo?.key?.() ?? '';
    const nextKey = next?.key?.() ?? '';
    const changed = previousKey !== nextKey || this.pitchPreserve !== preserve;
    this.tempo = next;
    this.pitchPreserve = preserve;
    if (changed) {
      this.stretchedBuffer = null;
      this.stretchedKey = null;
    }
    return changed;
  }

  hasBuffer() {
    return this.buffer !== null;
  }

  isPlaying() {
    return this.source !== null;
  }

  /// Whether the song source is live and its context is actually running the clock.
  isDrivingClock() {
    return (
      this.source !== null &&
      this.context !== null &&
      this.context.state === 'running'
    );
  }

  resource() {
    const duration = this.buffer?.duration ?? null;
    return {
      id: this.bufferId,
      kind: this.kind,
      src: this.src,
      hasBuffer: this.buffer !== null,
      duration,
      endChartTime: duration === null ? null : duration - this.userOffset,
    };
  }

  isPending() {
    return this.isPlaying() && this.context.currentTime < this.startContext;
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

  setUserOffset(offset) {
    this.userOffset = Number.isFinite(offset) ? offset : 0;
  }

  clockTime(fallback, speed) {
    if (!this.context) return fallback;
    if (!this.tempo.isIdentity()) {
      const real =
        this.startOffset +
        (this.context.currentTime - this.startContext) * speed;
      return this.tempo.chartAtReal(real) - this.userOffset;
    }
    return (
      this.startOffset +
      (this.context.currentTime - this.startContext) * speed -
      this.userOffset
    );
  }

  syncPlaybackRate(chartTime, speed) {
    if (!this.source) return false;
    if (this.tempo.isIdentity() || this.stretchedSource) {
      this.source.playbackRate.value = speed;
      return true;
    }
    const position = Math.max(0, chartTime + this.userOffset);
    this.source.playbackRate.value = this.tempo.rateAtChart(position) * speed;
    return true;
  }

  activeSongBuffer() {
    if (!this.buffer) return { buffer: null, stretched: false };
    if (this.tempo.isIdentity() || !this.pitchPreserve || !this.context) {
      return { buffer: this.buffer, stretched: false };
    }
    const key = `${this.bufferId}:${this.tempo.key?.() ?? ''}`;
    if (this.stretchedBuffer && this.stretchedKey === key) {
      return { buffer: this.stretchedBuffer, stretched: true };
    }
    if (
      typeof this.context.createBuffer !== 'function' ||
      typeof this.buffer.getChannelData !== 'function' ||
      !(this.buffer.numberOfChannels > 0) ||
      !(this.buffer.sampleRate > 0)
    ) {
      return { buffer: this.buffer, stretched: false };
    }
    const channelCount = this.buffer.numberOfChannels;
    const channels = [];
    for (let channel = 0; channel < channelCount; channel += 1) {
      channels.push(this.buffer.getChannelData(channel));
    }
    const stretched = wsolaStretchChannels(channels, this.buffer.sampleRate, this.tempo);
    let created;
    try {
      created = this.context.createBuffer(
        channelCount,
        Math.max(1, stretched.length),
        this.buffer.sampleRate,
      );
    } catch {
      return { buffer: this.buffer, stretched: false };
    }
    for (let channel = 0; channel < channelCount; channel += 1) {
      const data = stretched.channels[channel] ?? new Float32Array(stretched.length);
      if (typeof created.copyToChannel === 'function') created.copyToChannel(data, channel);
      else if (typeof created.getChannelData === 'function') {
        created.getChannelData(channel).set(data);
      }
    }
    this.stretchedBuffer = created;
    this.stretchedKey = key;
    return { buffer: created, stretched: true };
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
    let decoded = false;
    try {
      const buffer = await context.decodeAudioData(data);
      if (token !== this.token) return;
      this.stopSource();
      this.buffer = buffer;
      this.kind = kind;
      this.src = src;
      this.ok = true;
      this.bufferId += 1;
      this.stretchedBuffer = null;
      this.stretchedKey = null;
      this.stretchedSource = false;
      decoded = true;
      const playback = options.getPlayback?.() ?? options;
      this.seek(playback.time, playback.playing, playback.speed);
    } catch (error) {
      if (token === this.token) {
        this.ok = false;
        options.onDecodeError?.(label, error);
      }
      return;
    }
    if (decoded && token === this.token) {
      this.emit({
        type: 'buffer',
        reason: 'decoded',
        resource: this.resource(),
        driving: this.isDrivingClock(),
      });
    }
  }

  seek(time, playing, speed) {
    if (!this.buffer) return;
    if (playing) {
      this.startAt(time, speed);
    } else {
      this.stopSource();
      const position = Math.max(
        0,
        Math.min(time + this.userOffset, this.buffer.duration),
      );
      this.startOffset = this.tempo.isIdentity()
        ? position
        : this.tempo.realAtChart(position);
      this.startContext = this.context ? this.context.currentTime : 0;
    }
  }

  startAt(time, speed) {
    const context = this.ensureContext();
    if (!context || !this.buffer) return false;
    const hadSource = this.source !== null;
    if (hadSource) this.detachSource();
    const position = time + this.userOffset;
    if (position >= this.buffer.duration) {
      if (hadSource) {
        this.emit({
          type: 'source',
          reason: 'stopped',
          resource: this.resource(),
          driving: false,
        });
      }
      return false;
    }
    const offset = Math.max(0, position);
    const identity = this.tempo.isIdentity();
    const selected = this.activeSongBuffer();
    const source = context.createBufferSource();
    source.buffer = selected.buffer;
    const connectTarget = this.songGain || this.masterGain || context.destination;
    let startOffset;
    let clockOffset;
    let start;
    if (identity) {
      source.playbackRate.value = speed;
      startOffset = offset;
      clockOffset = offset;
      const now = context.currentTime;
      start = now + Math.max(0, -position) / speed;
    } else {
      const realPosition = this.tempo.realAtChart(position);
      if (selected.stretched) {
        source.playbackRate.value = speed;
        startOffset = this.tempo.realAtChart(Math.max(0, position));
        clockOffset = startOffset;
      } else {
        source.playbackRate.value =
          this.tempo.rateAtChart(Math.max(0, position)) * speed;
        startOffset = offset;
        clockOffset = this.tempo.realAtChart(Math.max(0, position));
      }
      this.stretchedSource = selected.stretched;
      const now = context.currentTime;
      start = now + Math.max(0, -realPosition) / speed;
    }
    source.connect(connectTarget);
    source.onended = () => {
      if (this.source !== source) return;
      this.source = null;
      this.emit({
        type: 'source',
        reason: 'natural',
        resource: this.resource(),
        driving: false,
      });
    };
    source.start(start, startOffset);
    this.source = source;
    this.startOffset = clockOffset;
    this.startContext = start;
    if (identity) this.stretchedSource = false;
    // State is committed before the event: listeners see the new source already driving.
    this.emit({
      type: 'source',
      reason: 'restart',
      resource: this.resource(),
      driving: this.isDrivingClock(),
    });
    return true;
  }

  detachSource() {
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

  stopSource(reason = 'stopped') {
    this.stopScheduledNightcore();
    const hadSource = this.source !== null;
    this.detachSource();
    if (!hadSource) return;
    this.emit({
      type: 'source',
      reason,
      resource: this.resource(),
      driving: false,
    });
  }

  clear() {
    this.token += 1;
    this.stopScheduledSfx();
    this.stopScheduledNightcore();
    this.nightcoreTimes = null;
    this.nightcoreKinds = null;
    this.nightcoreCursor = 0;
    this.stopSource();
    this.buffer = null;
    this.src = null;
    this.kind = null;
    this.ok = false;
    this.bufferId += 1;
    this.stretchedBuffer = null;
    this.stretchedKey = null;
    this.stretchedSource = false;
    this.emit({
      type: 'clear',
      resource: this.resource(),
      driving: false,
    });
  }

  // Decode before committing the preset. The selected hit family remains a per-key fallback.
  async decodeCues(cues) {
    const decoded = new Map();
    if (!cues.size) return decoded;
    const context = this.ensureContext();
    if (!context) return decoded;
    for (const [name, cue] of cues) {
      const key = name.replace(/^hit_(just|great|good|rival)$/, '$1');
      const buffer = await context.decodeAudioData(await cue.blob.arrayBuffer());
      decoded.set(key, { buffer, gain: cue.gain ?? 1, align: cue.align, offset: (cue.offset_ms ?? 0) / 1000 });
    }
    return decoded;
  }

  playCue(key, chartTime = 0, speed = 1) {
    const cue = this.skinCues.get(key);
    if (!cue || !this.sfxEnabled || !this.context || !cue.gain) return;
    let delay = cue.offset;
    if (key === 'countdown') {
      // Voice playback is real-time, independent of song rate. On seek/resume start
      // inside the decoded clip instead of replaying the beginning or shifting the song.
      if (cue.align === 'end_at_song_start') {
        delay += this.tempo.realTimeFrom(chartTime + this.userOffset, 0) / speed - cue.buffer.duration;
      } else delay += this.tempo.realTimeFrom(chartTime, this.firstTime) / speed;
    }
    if (delay <= -cue.buffer.duration) return;
    const source = this.context.createBufferSource();
    source.buffer = cue.buffer;
    const gain = this.context.createGain();
    gain.gain.value = cue.gain;
    source.connect(gain);
    gain.connect(this.masterGain);
    if (key !== 'decide') {
      this.scheduledSources.add(source);
      source.onended = () => this.scheduledSources.delete(source);
    }
    source.start(this.context.currentTime + Math.max(0, delay), Math.max(0, -delay));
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
    this.stopScheduledSfx();
    this.sfxBuffers = new Map();
  }

  ensureSfxLoaded(enabled, set, manifest) {
    if (!enabled || this.sfxBuffers.size > 0 || this.sfxLoading) return;
    this.sfxLoading = this.loadSfxSet(set, manifest).finally(() => {
      this.sfxLoading = null;
    });
  }

  playEvent(row, enabled) {
    if (!enabled || !this.context || (this.sfxBuffers.size === 0 && this.skinCues.size === 0)) return;
    if (row[7] === 0) return;
    const [, player, , kind, grade] = row;
    if (!this.loggedPlayerAudible()) return;
    const kindCode = legacyKindCode(kind);
    const key = sfxKey(kindCode, grade);
    if (key == null) return;
    this.startSfx(player, kindCode === EVENT_KIND.hit, key);
  }

  /// Play a packed judgement snapshot (`[total, count, rows...]`) with one source per exact
  /// `(frame, player, key)` group. Sources start immediately; the return value is the log total.
  playEvents(packed, enabled) {
    const total = packed.length >= PACKED_EVENTS_HEADER ? packed[0] : 0;
    if (!enabled || !this.context || (this.sfxBuffers.size === 0 && this.skinCues.size === 0)) return total;
    const count = packed[1];
    if (
      !Number.isInteger(count) ||
      count < 0 ||
      packed.length < PACKED_EVENTS_HEADER + count * PACKED_EVENT_STRIDE
    ) {
      return total;
    }
    if (this.scheduleMode === 'auto') return total;
    const seen = this.seenSfx;
    seen.clear();
    for (let index = 0; index < count; index += 1) {
      const offset = PACKED_EVENTS_HEADER + index * PACKED_EVENT_STRIDE;
      const frame = packed[offset];
      const player = packed[offset + 1];
      if (packed[offset + 7] === 0) continue;
      if (!this.loggedPlayerAudible()) continue;
      const kind = packed[offset + 3];
      const key = sfxKey(kind, packed[offset + 4]);
      if (key == null) continue;
      const isHit = kind === EVENT_KIND.hit;
      // frame and player are integers; 1024 leaves room for all u8 players and four sound keys.
      // Match AutomaticSfx::voice: rival hit and point voices at one frame stay distinct.
      const group = (frame * 1024 + player * 4 + key) * 2 + (player === 1 && isHit ? 1 : 0);
      if (seen.has(group)) continue;
      seen.add(group);
      this.startSfx(player, isHit, key);
    }
    return total;
  }

  /// Replace the automatic one-shot schedule. The wasm side packs rows as
  /// `[count, (frame, player, sound_key, is_hit) * count]`, already sorted by frame.
  setSfxSchedule(packed, mode = null) {
    this.stopScheduledSfx();
    this.scheduleRows = null;
    this.scheduleTimes = null;
    this.scheduleCursor = 0;
    this.scheduleMode = mode === 'auto' || mode === 'game' ? mode : null;
    if (!packed) return;
    const count = packed[0];
    if (!Number.isInteger(count) || count < 0 || packed.length !== 1 + count * 4) {
      this.scheduleMode = null;
      throw new Error('invalid SFX schedule');
    }
    const rows = new Float64Array(count * 4);
    const times = new Float64Array(count);
    for (let index = 0; index < count; index += 1) {
      const source = 1 + index * 4;
      const target = index * 4;
      rows[target] = packed[source];
      rows[target + 1] = packed[source + 1];
      rows[target + 2] = packed[source + 2];
      rows[target + 3] = packed[source + 3];
      times[index] = packed[source] / 60;
    }
    this.scheduleRows = rows;
    this.scheduleTimes = times;
  }

  hasSfxSchedule() {
    return this.scheduleRows !== null;
  }

  /// AutoPlay voices are all submitted ahead of time, so the page does not need to poll
  /// judgement events for sound. Manual play still polls local touches and live reflections.
  automaticSfxOnly() {
    return this.scheduleMode === 'auto';
  }

  setSfxEnabled(enabled) {
    this.sfxEnabled = Boolean(enabled);
    if (!this.sfxEnabled) this.stopScheduledSfx();
  }

  /// Move the schedule cursor to `chartTime` and cancel sources that were queued for the old
  /// transport position. Call after play, pause, seek, loop, speed or audio-offset changes.
  resetSfxSchedule(chartTime, playing = false, speed = 1) {
    this.stopScheduledSfx();
    this.resetNightcoreSchedule(chartTime, playing, speed);
    if (playing) this.playCue('countdown', chartTime, speed);
    if (!this.scheduleTimes) return;
    const time = Number.isFinite(chartTime) ? chartTime : 0;
    let lo = 0;
    let hi = this.scheduleTimes.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (this.scheduleTimes[mid] < time - 1e-9) lo = mid + 1;
      else hi = mid;
    }
    this.scheduleCursor = lo;
    if (playing) this.pumpSfxSchedule(time, speed, true);
  }

  /// Install or clear the synthesized Nightcore drum schedule `[count, (chart_s, voice) * count]`.
  setNightcoreSchedule(packed) {
    this.stopScheduledNightcore();
    this.nightcoreTimes = null;
    this.nightcoreKinds = null;
    this.nightcoreCursor = 0;
    if (!packed || packed.length < 1) return;
    const count = packed[0];
    if (!Number.isInteger(count) || count <= 0 || packed.length !== 1 + count * 2) return;
    const times = new Float64Array(count);
    const kinds = new Uint8Array(count);
    for (let index = 0; index < count; index += 1) {
      times[index] = packed[1 + index * 2];
      kinds[index] = packed[2 + index * 2];
    }
    this.nightcoreTimes = times;
    this.nightcoreKinds = kinds;
  }

  ensureNightcoreBuffers() {
    if (this.nightcoreBuffers) return this.nightcoreBuffers;
    if (!this.context || typeof this.context.createBuffer !== 'function') return null;
    const rate = this.context.sampleRate || 48000;
    const makeBuffer = (samples) => {
      const buffer = this.context.createBuffer(1, samples.length, rate);
      if (typeof buffer.copyToChannel === 'function') buffer.copyToChannel(samples, 0);
      else if (typeof buffer.getChannelData === 'function') buffer.getChannelData(0).set(samples);
      return buffer;
    };
    this.nightcoreBuffers = [
      makeBuffer(synthNightcoreKick(rate)),
      makeBuffer(synthNightcoreHat(rate)),
      makeBuffer(synthNightcoreClap(rate)),
      makeBuffer(synthNightcoreFinish(rate)),
    ];
    return this.nightcoreBuffers;
  }

  resetNightcoreSchedule(chartTime, playing = false, speed = 1) {
    this.stopScheduledNightcore();
    if (!this.nightcoreTimes) return;
    const songPos = (Number.isFinite(chartTime) ? chartTime : 0) + this.userOffset;
    let lo = 0;
    let hi = this.nightcoreTimes.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (this.nightcoreTimes[mid] < songPos - 1e-9) lo = mid + 1;
      else hi = mid;
    }
    this.nightcoreCursor = lo;
    if (playing) this.pumpNightcoreSchedule(chartTime, speed, true);
  }

  pumpNightcoreSchedule(chartNow, speed, playing) {
    if (
      !playing ||
      !this.nightcoreTimes ||
      !this.context ||
      !Number.isFinite(chartNow) ||
      !Number.isFinite(speed) ||
      speed <= 0 ||
      this.context.state !== 'running'
    ) {
      return;
    }
    const buffers = this.ensureNightcoreBuffers();
    if (!buffers) return;
    const songNow = chartNow + this.userOffset;
    const until = this.tempo.isIdentity()
      ? songNow + this.scheduleLookahead * speed
      : this.tempo.chartAtRealFrom(songNow, this.scheduleLookahead * speed);
    let index = this.nightcoreCursor;
    const target = this.nightcoreGain || this.songGain || this.masterGain || this.context.destination;
    while (index < this.nightcoreTimes.length && this.nightcoreTimes[index] <= until) {
      const beatTime = this.nightcoreTimes[index];
      const buffer = buffers[this.nightcoreKinds[index]];
      if (buffer) {
        const delay = this.tempo.isIdentity()
          ? (beatTime - songNow) / speed
          : this.tempo.realTimeFrom(songNow, beatTime) / speed;
        const when = delay <= 0.003 ? undefined : this.context.currentTime + delay;
        const source = this.context.createBufferSource();
        source.buffer = buffer;
        source.connect(target);
        if (when == null) {
          source.start();
        } else {
          this.scheduledNightcore.add(source);
          source.onended = () => this.scheduledNightcore.delete(source);
          source.start(when);
        }
      }
      index += 1;
    }
    this.nightcoreCursor = index;
  }

  stopScheduledNightcore() {
    for (const source of this.scheduledNightcore) {
      try {
        source.onended = null;
        source.stop();
      } catch {
        // The queued drum source may have already ended or been stopped.
      }
      source.disconnect();
    }
    this.scheduledNightcore.clear();
  }

  /// Submit every automatic one-shot in the lookahead window to the audio clock. This runs after
  /// the render clock samples `chartNow`, so a dropped animation frame cannot delay a voice that
  /// was already queued with `start(when)`.
  pumpSfxSchedule(chartNow, speed, playing) {
    this.pumpNightcoreSchedule(chartNow, speed, playing);
    if (
      !playing ||
      !this.sfxEnabled ||
      !this.context ||
      !this.scheduleRows ||
      (this.sfxBuffers.size === 0 && this.skinCues.size === 0) ||
      !Number.isFinite(chartNow) ||
      !Number.isFinite(speed) ||
      speed <= 0 ||
      this.context.state !== 'running'
    ) {
      return;
    }
    const until = this.tempo.isIdentity()
      ? chartNow + this.scheduleLookahead * speed
      : this.tempo.chartAtRealFrom(chartNow, this.scheduleLookahead * speed);
    let index = this.scheduleCursor;
    while (
      index < this.scheduleTimes.length &&
      this.scheduleTimes[index] <= until
    ) {
      const eventTime = this.scheduleTimes[index];
      const offset = index * 4;
      const delay = this.tempo.isIdentity()
        ? (eventTime - chartNow) / speed
        : this.tempo.realTimeFrom(chartNow, eventTime) / speed;
      const when = delay <= 0.003 ? undefined : this.context.currentTime + delay;
      this.startSfx(
        this.scheduleRows[offset + 1],
        this.scheduleRows[offset + 3] !== 0,
        this.scheduleRows[offset + 2],
        when,
      );
      index += 1;
    }
    this.scheduleCursor = index;
  }

  stopScheduledSfx() {
    for (const source of this.scheduledSources) {
      try {
        source.onended = null;
        source.stop();
      } catch {
        // The queued start may already have ended or been stopped by the browser.
      }
      source.disconnect();
    }
    this.scheduledSources.clear();
  }

  /// AutoPlay logs yield to the pre-schedule. Manual play relies on the Rust gate's per-event
  /// sfx flag: opponent source objects are flagged inaudible, while unpaired rival reflection
  /// targets remain live.
  loggedPlayerAudible() {
    return this.scheduleMode !== 'auto';
  }

  startSfx(player, isHit, key, when = null) {
    let name = SFX_KEYS[key];
    const has = key => this.skinCues.has(key) || this.sfxBuffers.has(key);
    if (player === 1 && isHit && has('rival')) name = 'rival';
    else if (!has(name) && key === SFX_KEY_LONG_END) name = 'just';
    const cue = this.skinCues.get(name);
    const buffer = cue?.buffer ?? this.sfxBuffers.get(name);
    if (!buffer || cue?.gain === 0) return;
    const source = this.context.createBufferSource();
    source.buffer = buffer;
    const side = player === 0 ? 0 : 1;
    if (!this.sfxGains[side]) {
      const gain = this.context.createGain();
      gain.gain.value = side === 0 ? 0.75 : 0.45;
      gain.connect(this.masterGain);
      this.sfxGains[side] = gain;
    }
    if (cue && cue.gain !== 1) {
      const gain = this.context.createGain();
      gain.gain.value = cue.gain;
      source.connect(gain);
      gain.connect(this.sfxGains[side]);
    } else source.connect(this.sfxGains[side]);
    if (when == null) {
      source.start();
    } else {
      this.scheduledSources.add(source);
      source.onended = () => this.scheduledSources.delete(source);
      source.start(when);
    }
    this.sfxPlayed += 1;
  }

  snapshot(useSongAudio, useSfx) {
    return {
      kind: this.kind,
      src: this.src,
      ok: this.ok,
      pending: this.isPending(),
      playing: this.isPlaying() && !this.isPending(),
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

const SFX_KEY_LONG_END = 3;
const SFX_KEYS = ['just', 'great', 'good', 'long_end'];

function sfxKey(kind, grade) {
  if (kind === EVENT_KIND.hit) return Number.isInteger(grade) && grade >= 0 && grade < 3 ? grade : null;
  if (kind === EVENT_KIND.tailKeep) return SFX_KEY_LONG_END;
  if (kind === EVENT_KIND.pointKeep) return 0;
  return null;
}

function legacyKindCode(kind) {
  if (typeof kind === 'number') return kind;
  if (kind === 'hit') return EVENT_KIND.hit;
  if (kind === 'tail-keep') return EVENT_KIND.tailKeep;
  if (kind === 'point-keep') return EVENT_KIND.pointKeep;
  return -1;
}

function nextNoise(rng) {
  let x = rng.state >>> 0;
  x ^= (x << 13) >>> 0;
  x ^= x >>> 17;
  x ^= (x << 5) >>> 0;
  rng.state = x >>> 0;
  return (rng.state / 0xffffffff) * 2 - 1;
}

function synthNightcoreKick(rate) {
  const len = Math.max(1, Math.floor((rate * 155) / 1000));
  const out = new Float32Array(len);
  let phase = 0;
  for (let i = 0; i < len; i += 1) {
    const t = i / rate;
    const freq = 46 + 119 * Math.exp(-t / 0.032);
    phase += (Math.PI * 2 * freq) / rate;
    const body = Math.sin(phase) * Math.exp(-t / 0.068);
    const click = Math.sin(Math.PI * 2 * 1350 * t) * Math.exp(-t / 0.0045) * 0.42;
    const attack = Math.min(1, t / 0.0015);
    out[i] = Math.tanh((body * 1.35 + click) * attack) * 0.92;
  }
  return out;
}

function synthNightcoreHat(rate) {
  const len = Math.max(1, Math.floor((rate * 52) / 1000));
  const out = new Float32Array(len);
  const rng = { state: 0x51a79e31 };
  let prev = 0;
  for (let i = 0; i < len; i += 1) {
    const t = i / rate;
    const n = nextNoise(rng);
    const hp = n - prev * 0.85;
    prev = n;
    const metal =
      (Math.sin(Math.PI * 2 * 7120 * t) + Math.sin(Math.PI * 2 * 10480 * t)) * 0.22;
    const env = Math.min(1, t / 0.001) * Math.exp(-t / 0.017);
    out[i] = Math.max(-1, Math.min(1, (hp * 0.72 + metal) * env * 0.65));
  }
  return out;
}

function synthNightcoreClap(rate) {
  const len = Math.max(1, Math.floor((rate * 150) / 1000));
  const out = new Float32Array(len);
  const rng = { state: 0x73c92b4d };
  let prev = 0;
  let lp = 0;
  let kickPhase = 0;
  const taps = [
    [0.0, 0.95, 0.011],
    [0.01, 0.85, 0.013],
    [0.021, 1.0, 0.036],
  ];
  for (let i = 0; i < len; i += 1) {
    const t = i / rate;
    const n = nextNoise(rng);
    const hp = n - prev * 0.72;
    prev = n;
    lp += 0.42 * (hp - lp);
    let clapEnv = 0;
    for (const [offset, weight, decay] of taps) {
      if (t >= offset) clapEnv += weight * Math.exp(-(t - offset) / decay);
    }
    const snareBody = Math.sin(Math.PI * 2 * 195 * t) * Math.exp(-t / 0.022) * 0.28;
    const kickFreq = 48 + 105 * Math.exp(-t / 0.028);
    kickPhase += (Math.PI * 2 * kickFreq) / rate;
    const kick = Math.sin(kickPhase) * Math.exp(-t / 0.055) * 0.52;
    out[i] = Math.tanh(lp * clapEnv * 0.82 + snareBody + kick) * 0.9;
  }
  return out;
}

function synthNightcoreFinish(rate) {
  const kick = synthNightcoreKick(rate);
  const len = Math.max(kick.length, Math.floor((rate * 320) / 1000));
  const out = new Float32Array(len);
  const rng = { state: 0x9e3779b9 };
  let prev = 0;
  for (let i = 0; i < len; i += 1) {
    const t = i / rate;
    const n = nextNoise(rng);
    const hp = n - prev * 0.88;
    prev = n;
    const shimmer = hp * Math.min(1, t / 0.003) * Math.exp(-t / 0.11) * 0.34;
    out[i] = Math.max(-1, Math.min(1, (kick[i] ?? 0) + shimmer));
  }
  return out;
}
