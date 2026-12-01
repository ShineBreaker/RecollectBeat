// DOM event adapter for playback controls and timeline gestures.
//
// The page owns clock, audio and seek side effects. This module owns the interaction state that
// connects transport controls with timeline dragging, including pause/resume recovery.

export class PlaybackControlsView {
  constructor({
    controls,
    timeline,
    getState,
    onOpenChart,
    onPlay,
    onPause,
    onSeek,
    onSetSpeed,
    onCycleAb,
    onDecide,
    onRunToEnd,
  }) {
    this.controls = controls;
    this.timeline = timeline;
    this.getState = getState;
    this.onOpenChart = onOpenChart;
    this.onPlay = onPlay;
    this.onPause = onPause;
    this.onSeek = onSeek;
    this.onSetSpeed = onSetSpeed;
    this.onCycleAb = onCycleAb;
    this.onDecide = onDecide;
    this.onRunToEnd = onRunToEnd;
    this.dragging = false;
    this.resumeAfterDrag = false;
  }

  bind() {
    this.controls.playPause.addEventListener('click', () => this.togglePlayback());
    this.controls.restart.addEventListener('click', () => {
      const { loaded, first } = this.getState();
      if (loaded) this.onSeek(first);
    });
    this.controls.stop.addEventListener('click', () => {
      const { loaded, first } = this.getState();
      if (!loaded) return;
      this.onPause();
      this.onSeek(first);
    });
    this.controls.abLoop.addEventListener('click', () => this.onCycleAb());
    this.controls.speed.addEventListener('change', () => this.onSetSpeed(this.controls.speed.value));
    this.bindTimeline();
    this.controls.decide.addEventListener('click', () => this.onDecide());
    this.controls.runToEnd.addEventListener('click', () => this.onRunToEnd());
  }

  isDragging() {
    return this.dragging;
  }

  syncSpeed(speed) {
    this.controls.speed.value = String(speed);
  }

  togglePlayback() {
    const { loaded, playing } = this.getState();
    if (!loaded) {
      this.onOpenChart();
    } else if (playing) {
      this.onPause();
    } else {
      this.onPlay();
    }
  }

  bindTimeline() {
    const wrap = this.controls.timelineWrap;
    wrap.addEventListener('pointerdown', (event) => {
      const { loaded, playing } = this.getState();
      if (!loaded) return;
      event.preventDefault();
      try {
        wrap.setPointerCapture(event.pointerId);
      } catch {
        /* synthetic events and some pointer types have no capture target */
      }
      this.dragging = true;
      this.resumeAfterDrag = playing;
      if (playing) this.onPause();
      this.onSeek(this.timeline.timeAt(event));
      this.timeline.updateTip(event);
    });
    wrap.addEventListener('pointermove', (event) => {
      if (!this.getState().loaded) return;
      if (this.dragging) this.onSeek(this.timeline.timeAt(event));
      this.timeline.updateTip(event);
    });
    wrap.addEventListener('pointerup', (event) => {
      if (!this.dragging) return;
      this.dragging = false;
      try {
        wrap.releasePointerCapture(event.pointerId);
      } catch {
        /* pointer may already be released */
      }
      if (this.resumeAfterDrag) {
        this.resumeAfterDrag = false;
        this.onPlay();
      }
    });
    wrap.addEventListener('pointercancel', () => {
      this.dragging = false;
      this.resumeAfterDrag = false;
      this.timeline.hideTip();
    });
    wrap.addEventListener('pointerleave', () => {
      if (!this.dragging) this.timeline.hideTip();
    });
  }
}
