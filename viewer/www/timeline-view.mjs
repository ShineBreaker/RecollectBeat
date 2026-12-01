// Canvas view for the viewer timeline.
//
// This module owns timeline geometry, density bars, A-B markers, playhead and hover feedback. It
// consumes a small page-owned snapshot and never mutates playback or viewer state directly.

import { binAtTime, timeAtX, xAtTime } from './timeline.mjs';

const clamp = (value, lo, hi) => Math.min(hi, Math.max(lo, value));

export class TimelineView {
  constructor({
    canvas,
    wrap,
    tip,
    getSnapshot,
    setHoverTime,
    formatClock,
    onResize,
    windowRef = globalThis.window,
  }) {
    this.canvas = canvas;
    this.wrap = wrap;
    this.tip = tip;
    this.getSnapshot = getSnapshot;
    this.setHoverTime = setHoverTime;
    this.formatClock = formatClock;
    this.onResize = onResize;
    this.window = windowRef;
  }

  resize() {
    const dpr = Math.min(this.window.devicePixelRatio || 1, 2);
    const width = Math.max(1, Math.round(this.wrap.clientWidth * dpr));
    const height = Math.max(1, Math.round(this.wrap.clientHeight * dpr));
    if (this.canvas.width === width && this.canvas.height === height) return;
    this.canvas.width = width;
    this.canvas.height = height;
    this.onResize?.();
  }

  timeAt(event) {
    const snapshot = this.getSnapshot();
    const rect = this.wrap.getBoundingClientRect();
    return timeAtX(event.clientX - rect.left, rect.width, snapshot.first, snapshot.end);
  }

  updateTip(event) {
    const snapshot = this.getSnapshot();
    if (!snapshot.loaded) return;
    const rect = this.wrap.getBoundingClientRect();
    const x = clamp(event.clientX - rect.left, 0, rect.width);
    const hoverTime = timeAtX(x, rect.width, snapshot.first, snapshot.end);
    this.setHoverTime(hoverTime);
    let text = this.formatClock(hoverTime);
    if (snapshot.density?.counts?.length) {
      const bin = binAtTime(hoverTime, snapshot.first, snapshot.end, snapshot.density.counts.length);
      const count = snapshot.density.counts[bin];
      if (count) text += ` · ${count} obj`;
    }
    this.tip.textContent = text;
    this.tip.style.left = `${clamp(x, 36, rect.width - 36)}px`;
    this.tip.classList.remove('hidden');
    this.draw();
  }

  hideTip() {
    this.setHoverTime(null);
    this.tip.classList.add('hidden');
    this.draw();
  }

  draw() {
    const snapshot = this.getSnapshot();
    const ctx = this.canvas.getContext('2d');
    if (!ctx) return;
    const width = this.canvas.width;
    const height = this.canvas.height;
    const dpr = Math.min(this.window.devicePixelRatio || 1, 2);
    ctx.clearRect(0, 0, width, height);

    ctx.fillStyle = '#14100a';
    ctx.fillRect(0, 0, width, height);

    if (!snapshot.density || !Array.isArray(snapshot.density.counts) || snapshot.density.counts.length === 0) {
      ctx.strokeStyle = '#3a2c14';
      ctx.lineWidth = Math.max(1, dpr);
      ctx.beginPath();
      ctx.moveTo(0, height / 2);
      ctx.lineTo(width, height / 2);
      ctx.stroke();
      return;
    }

    const counts = snapshot.density.counts;
    const bins = counts.length;
    const max = Math.max(1, snapshot.density.max || 1);
    const logMax = Math.log1p(max);
    const baseline = height - 7 * dpr;
    const usable = Math.max(4 * dpr, baseline - 3 * dpr);
    const barWidth = width / bins;
    const gap = Math.min(dpr, barWidth * 0.35);

    if (snapshot.ab.a != null && snapshot.ab.b != null && snapshot.ab.b > snapshot.ab.a) {
      const x1 = xAtTime(snapshot.ab.a, width, snapshot.first, snapshot.end);
      const x2 = xAtTime(snapshot.ab.b, width, snapshot.first, snapshot.end);
      ctx.fillStyle = 'rgba(240, 200, 90, 0.12)';
      ctx.fillRect(x1, 0, x2 - x1, height);
    }

    for (let i = 0; i < bins; i += 1) {
      const count = counts[i];
      if (!count) continue;
      const time = snapshot.first + ((i + 0.5) / bins) * (snapshot.end - snapshot.first);
      const norm = Math.log1p(count) / logMax;
      const barHeight = 2 * dpr + norm * usable;
      const x = i * barWidth;
      ctx.fillStyle = time <= snapshot.time ? '#f0c55e' : '#4a3a1c';
      ctx.fillRect(x, baseline - barHeight, Math.max(1, barWidth - gap), barHeight);
    }

    if (snapshot.ab.a != null) {
      const x = xAtTime(snapshot.ab.a, width, snapshot.first, snapshot.end);
      ctx.fillStyle = '#8cd060';
      ctx.fillRect(x, 0, 2 * dpr, height);
      ctx.font = `${10 * dpr}px monospace`;
      ctx.fillText('A', Math.min(width - 10 * dpr, x + 4 * dpr), 11 * dpr);
    }
    if (snapshot.ab.b != null) {
      const x = xAtTime(snapshot.ab.b, width, snapshot.first, snapshot.end);
      ctx.fillStyle = '#ff7a6b';
      ctx.fillRect(x, 0, 2 * dpr, height);
      ctx.font = `${10 * dpr}px monospace`;
      ctx.fillText('B', Math.max(0, x - 12 * dpr), 11 * dpr);
    }

    if (snapshot.hoverTime != null && !snapshot.timelineDragging) {
      const x = xAtTime(snapshot.hoverTime, width, snapshot.first, snapshot.end);
      ctx.fillStyle = 'rgba(255,255,255,0.16)';
      ctx.fillRect(x, 0, Math.max(1, dpr), height);
    }

    const playhead = xAtTime(snapshot.time, width, snapshot.first, snapshot.end);
    ctx.fillStyle = '#ffe9a8';
    ctx.fillRect(playhead - Math.max(1, dpr), 0, Math.max(2, 2 * dpr), height);
    ctx.beginPath();
    ctx.moveTo(playhead - 4 * dpr, 0);
    ctx.lineTo(playhead + 4 * dpr, 0);
    ctx.lineTo(playhead, 5 * dpr);
    ctx.closePath();
    ctx.fill();
  }
}
