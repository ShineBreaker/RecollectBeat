// K178. music/card_all supplies both pitches. The folder driver positions
// the visible songs and advances the scroll at 60 steps per second.
export class CardColumns {
  constructor(list) {
    this.list = list;
    this.media = matchMedia('(max-width: 900px)');
    this.media.addEventListener('change', () => this.resize());
    this.pitch = [328, 154];
    new ResizeObserver(() => this.resize()).observe(list);
    list.addEventListener('pointerdown', e => {
      if (!this.media.matches || !e.isPrimary || e.button !== 0) return;
      this.cancel();
      this.suppressClick = false;
      this.drag = { id: e.pointerId, x: e.clientX, left: list.scrollLeft, moved: false };
    });
    list.addEventListener('pointermove', e => {
      const drag = this.drag;
      if (drag?.id !== e.pointerId || !e.buttons) return;
      const delta = drag.x - e.clientX;
      if (!drag.moved && Math.abs(delta) < 6) return;
      if (!drag.moved) list.setPointerCapture(e.pointerId);
      drag.moved = true;
      list.scrollLeft = drag.left + delta;
    });
    const release = e => {
      if (this.drag?.id !== e.pointerId) return;
      if (this.drag.moved) {
        this.suppressClick = true;
        this.snap();
      }
      this.drag = null;
    };
    list.addEventListener('pointerup', release);
    list.addEventListener('pointercancel', release);
    list.addEventListener('lostpointercapture', release);
    list.addEventListener('dragstart', e => { if (this.media.matches) e.preventDefault(); });
    list.addEventListener('click', e => {
      if (this.suppressClick && e.detail) e.stopImmediatePropagation();
      this.suppressClick = false;
    }, true);
    list.addEventListener('wheel', e => {
      if (!this.media.matches || e.ctrlKey || list.scrollWidth <= list.clientWidth) return;
      this.cancel();
      const units = [1, 16, list.clientWidth][e.deltaMode] ?? 1;
      list.scrollLeft += (Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY) * units;
      e.preventDefault();
      this.wheelTimer = setTimeout(() => this.snap(), 100);
    }, { passive: false });
  }

  resize() {
    const positionInColumns = this.columnWidth ? (this.target ?? this.list.scrollLeft) / this.columnWidth : 0;
    this.cancel();
    this.drag = null;
    if (!this.media.matches) {
      this.columnWidth = 0;
      return;
    }
    const list = this.list, css = getComputedStyle(list);
    const h = list.clientHeight - parseFloat(css.paddingTop) - parseFloat(css.paddingBottom);
    const w = Math.min(768, list.clientWidth - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight));
    const [column, row] = this.pitch;
    const scale = Math.min(w / 744, h / (152 + 2 * row));
    if (!(scale > 0)) return;
    this.columnWidth = column * scale;
    list.style.setProperty('--card-width', `${322 * scale}px`);
    list.style.setProperty('--card-height', `${152 * scale}px`);
    list.style.setProperty('--column-pitch', `${this.columnWidth}px`);
    list.style.setProperty('--row-pitch', `${row * scale}px`);
    list.scrollLeft = positionInColumns * this.columnWidth;
  }

  cancel() {
    clearTimeout(this.wheelTimer);
    cancelAnimationFrame(this.frame);
    this.target = null;
  }

  snap() {
    if (this.columnWidth) this.move(Math.round(this.list.scrollLeft / this.columnWidth) * this.columnWidth);
  }

  reveal(row) {
    if (!this.media.matches) {
      row.scrollIntoView({ block: 'nearest' });
      return;
    }
    const box = row.getBoundingClientRect(), view = this.list.getBoundingClientRect();
    this.move(this.list.scrollLeft + box.left - view.left + (box.width - this.list.clientWidth) / 2);
  }

  move(target) {
    this.cancel();
    const list = this.list, origin = list.scrollLeft;
    target = Math.max(0, Math.min(target, list.scrollWidth - list.clientWidth));
    if (Math.abs(target - origin) < 0.5) return;
    this.target = target;
    const start = performance.now();
    const advance = now => {
      const step = Math.max(0, Math.min(40, Math.floor((now - start) * 60 / 1000)));
      list.scrollLeft = origin + (target - origin) * Math.sin(step * Math.PI / 80);
      if (step < 40) this.frame = requestAnimationFrame(advance);
      else this.target = null;
    };
    this.frame = requestAnimationFrame(advance);
  }
}
