// Pure playback clock and boundary rules for the viewer.
//
// AudioEngine supplies an optional authoritative time. The page owns starting and stopping
// external resources, while this module keeps fallback clock progression and chart boundaries
// deterministic and independent from the browser.

const MAX_WALL_CLOCK_STEP = 0.25;

const clamp = (value, lo, hi) => Math.min(hi, Math.max(lo, value));

export function advanceClock({ time, lastNow, now, speed, audioTime = null }) {
  if (audioTime != null) return { time: audioTime, lastNow };
  const previous = lastNow || now;
  const elapsed = clamp((now - previous) / 1000, 0, MAX_WALL_CLOCK_STEP);
  return { time: time + elapsed * speed, lastNow: now };
}

export function resolveBoundary({ time, first, end, loop }) {
  if (loop?.a != null && loop?.b != null && time >= loop.b) {
    return { time: loop.a, action: 'loop' };
  }
  if (time >= end) return { time: end, action: 'stop' };
  if (time < first) return { time: first, action: 'clamp' };
  return { time, action: 'continue' };
}
