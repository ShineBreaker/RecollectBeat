// Pure timeline calculations shared by the viewer's canvas and pointer handlers.
//
// The page owns canvas drawing and DOM geometry. This module owns chart density and the mapping
// between chart time and a normalized timeline coordinate.

const clamp = (value, lo, hi) => Math.min(hi, Math.max(lo, value));

export const LOGIC_FPS = 60;

export function frameAtTime(time) {
  return Math.floor(Number(time) * LOGIC_FPS + 1e-9);
}

export function densityFromChart(chart, first, end, bins) {
  const counts = new Array(bins).fill(0);
  const span = Math.max(1e-9, end - first);
  for (const note of chart.notes || []) {
    const time = (Number(note.starttime) + Number(note.flytime || 0)) / 1000;
    const index = Math.floor(((time - first) / span) * bins);
    if (index >= 0 && index < bins) counts[index] += 1;
  }
  return { bins, first_time: first, end_time: end, counts };
}

export function timeAtX(x, width, first, end) {
  return first + clamp(x / Math.max(1, width), 0, 1) * (end - first);
}

export function xAtTime(time, width, first, end) {
  const span = Math.max(1e-9, end - first);
  return clamp((time - first) / span, 0, 1) * width;
}

export function binAtTime(time, first, end, bins) {
  const span = Math.max(1e-9, end - first);
  return Math.floor(((time - first) / span) * bins);
}
