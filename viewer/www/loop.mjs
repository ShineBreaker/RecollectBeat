// Pure A-B loop transition rules for the viewer transport.
//
// The page owns status text and redraws. This module owns loop state normalization and the
// thresholds that decide whether a click updates A, sets B, or clears the loop.

export const LOOP_UPDATE_THRESHOLD = 0.05;
export const LOOP_MIN_SPAN = 0.01;

const clamp = (value, lo, hi) => Math.min(hi, Math.max(lo, value));

export function cycleLoop(loop, time) {
  if (loop?.a == null) {
    return { loop: { a: time, b: null }, action: 'set-a' };
  }
  if (loop.b == null) {
    if (time <= loop.a + LOOP_UPDATE_THRESHOLD) {
      return { loop: { a: time, b: null }, action: 'update-a' };
    }
    return { loop: { a: loop.a, b: time }, action: 'set-b' };
  }
  return { loop: { a: null, b: null }, action: 'clear' };
}

export function normalizeLoop(a, b, first, end) {
  if (a == null || b == null) return { a: null, b: null };
  const lo = clamp(Math.min(a, b), first, end);
  const hi = clamp(Math.max(a, b), first, end);
  return { a: lo, b: hi > lo + LOOP_MIN_SPAN ? hi : lo + LOOP_MIN_SPAN };
}
