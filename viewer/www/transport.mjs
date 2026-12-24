// Pure playback clock and boundary rules for the viewer.
//
// AudioEngine supplies an optional authoritative time. The page owns starting and stopping
// external resources, while this module keeps fallback clock progression and chart boundaries
// deterministic and independent from the browser.

const MAX_WALL_CLOCK_STEP = 0.25;

const clamp = (value, lo, hi) => Math.min(hi, Math.max(lo, value));

/// Advance the fallback wall clock. The optional `out` object lets the render loop reuse its
/// result storage instead of allocating on every frame.
export function advanceClock({ time, lastNow, now, speed, audioTime = null, tempo = null }, out = {}) {
  out.lastNow = now;
  if (audioTime != null) {
    out.time = audioTime;
    return out;
  }
  const previous = lastNow || now;
  const elapsed = clamp((now - previous) / 1000, 0, MAX_WALL_CLOCK_STEP);
  out.time =
    tempo && !tempo.isIdentity()
      ? tempo.chartAtRealFrom(time, elapsed * speed)
      : time + elapsed * speed;
  return out;
}

export function resolveBoundary({ time, first, end, loop }, out = {}) {
  if (loop?.a != null && loop?.b != null && time >= loop.b) {
    out.time = loop.a;
    out.action = 'loop';
    return out;
  }
  if (time >= end) {
    out.time = end;
    out.action = 'stop';
    return out;
  }
  if (time < first) {
    out.time = first;
    out.action = 'clamp';
    return out;
  }
  out.time = time;
  out.action = 'continue';
  return out;
}
