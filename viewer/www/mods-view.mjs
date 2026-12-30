// DOM adapter for viewer play mods.
//
// mods.mjs owns the value conversion, conflict rules, rate invariants and snapshot shape. This
// module owns the settings grid, rate controls, HUD pills and localized labels, while page
// callbacks apply backend and audio side effects.

import { t } from './i18n.mjs';
import {
  DEFAULT_RATES,
  MODS,
  MOD_CATEGORIES,
  activeRateMod,
  clearMods,
  createModState,
  formatMultiplier,
  formatMultiplierRange,
  isUnranked,
  rateLabel,
  scoreMultiplierRange,
  setModRate,
  singleModMultiplier,
  toggleMod,
} from './mods.mjs';

const round2 = (value) => Math.round(value * 100) / 100;

const RATE_LIMITS = {
  half_time: [0.5, 0.99],
  double_time: [1.01, 2],
  nightcore: [1.01, 2],
  custom_speed: [0.5, 2],
  wind_up: [0.5, 2],
  wind_down: [0.5, 2],
};

export class ModsView {
  constructor({
    controls,
    initialState = createModState(),
    onModsChange,
    documentRef = globalThis.document,
  }) {
    this.controls = controls;
    this.state = initialState;
    this.onModsChange = onModsChange;
    this.document = documentRef;
    this.chips = new Map();
    this.groupTitles = new Map();
    this.hud = null;
    this.swap = null;
    this.focusedId = null;
    this.bound = false;
  }

  bind() {
    if (this.bound) return;
    this.bound = true;
    this.controls.clear?.addEventListener('click', () => {
      this.swap = null;
      this.focusedId = null;
      this.commit(clearMods());
    });
    this.buildGrid();
    this.render();
  }

  buildGrid() {
    const grid = this.controls.grid;
    if (!grid) return;
    const doc = this.document;
    grid.replaceChildren();
    this.chips.clear();
    this.groupTitles.clear();
    for (const category of MOD_CATEGORIES) {
      const group = doc.createElement('div');
      group.className = 'mod-group';
      group.dataset.category = category;
      const title = doc.createElement('div');
      title.className = 'mod-group-title';
      title.textContent = t(`mods.category.${category}`);
      group.appendChild(title);
      const chips = doc.createElement('div');
      chips.className = 'mod-chips';
      for (const descriptor of MODS.filter((mod) => mod.category === category)) {
        const button = doc.createElement('button');
        button.type = 'button';
        button.className = `mod-chip cat-${descriptor.category}`;
        button.setAttribute('data-mod', descriptor.id);
        const code = doc.createElement('span');
        code.className = 'mod-code';
        code.textContent = descriptor.code;
        const name = doc.createElement('span');
        name.className = 'mod-name';
        const mult = doc.createElement('span');
        mult.className = 'mod-mult mono';
        button.appendChild(code);
        button.appendChild(name);
        button.appendChild(mult);
        button.addEventListener('click', () => this.toggle(descriptor.id));
        button.addEventListener('mouseenter', () => this.previewMod(descriptor.id));
        button.addEventListener('focus', () => this.previewMod(descriptor.id));
        chips.appendChild(button);
        this.chips.set(descriptor.id, { button, code, name, mult, descriptor });
      }
      group.appendChild(chips);
      grid.appendChild(group);
      this.groupTitles.set(category, title);
    }
  }

  previewMod(id) {
    if (this.focusedId === id) return;
    this.focusedId = id;
    this.renderDetail();
  }

  toggle(id) {
    const { state, removedConflicts } = toggleMod(this.state, id);
    const added = !this.state.enabled.has(id);
    this.focusedId = id;
    this.swap =
      removedConflicts.length > 0 ? { added: id, removed: removedConflicts } : null;
    this.commit(state);
    return added;
  }

  commit(nextState) {
    this.state = nextState;
    this.render();
    this.onModsChange?.(this.state);
  }

  setState(state) {
    this.state = state;
    this.render();
  }

  updateHud(hud) {
    this.hud = hud;
    this.renderHud();
  }

  refreshLocalized() {
    this.render();
  }

  nameOf(id) {
    return t(`mods.item.${id}.name`);
  }

  singleModifierLabel(id) {
    if (id === 'autoplay') return t('mods.unranked_chip');
    const descriptor = MODS.find((mod) => mod.id === id);
    if (descriptor?.isRate) {
      return formatMultiplierRange({
        enabled: new Set([id]),
        rates: this.state?.rates ?? DEFAULT_RATES,
      });
    }
    return formatMultiplier(singleModMultiplier(this.state, id));
  }

  render() {
    this.renderGrid();
    this.renderSummary();
    this.renderDetail();
    this.renderRateControls();
    this.renderHud();
  }

  renderGrid() {
    if (this.controls.grid) {
      for (const [category, title] of this.groupTitles) {
        title.textContent = t(`mods.category.${category}`);
      }
    }
    for (const [id, entry] of this.chips) {
      const enabled = this.state?.enabled?.has(id) ?? false;
      const conflicts = entry.descriptor.conflicts.some((other) =>
        this.state?.enabled?.has(other),
      );
      entry.button.classList.toggle('on', enabled);
      entry.button.classList.toggle('conflict', !enabled && conflicts);
      entry.button.setAttribute('aria-pressed', enabled ? 'true' : 'false');
      const multiplierLabel = this.singleModifierLabel(id);
      const multiplierText =
        id === 'autoplay' ? multiplierLabel : `${t('mods.multiplier')} ${multiplierLabel}`;
      entry.button.title =
        t(`mods.item.${id}.desc`) +
        ` · ${multiplierText}` +
        (!enabled && conflicts ? ` · ${t('mods.conflict_hint')}` : '');
      entry.code.textContent = entry.descriptor.code;
      entry.name.textContent = this.nameOf(id);
      entry.mult.textContent = multiplierLabel;
    }
  }

  renderSummary() {
    const count = this.state?.enabled?.size ?? 0;
    if (this.controls.summary) {
      this.controls.summary.textContent =
        count === 0 ? t('mods.summary_none') : t('mods.summary_active', { count });
      this.controls.summary.classList.toggle('active', count > 0);
    }
    if (this.controls.multiplier) {
      this.controls.multiplier.textContent = `${t('mods.multiplier')} ${formatMultiplierRange(this.state)}`;
      this.controls.multiplier.classList.toggle('hidden', isUnranked(this.state));
    }
    if (this.controls.unranked) {
      this.controls.unranked.textContent = t('mods.unranked');
      this.controls.unranked.classList.toggle('hidden', !isUnranked(this.state));
    }
    if (this.controls.clear) this.controls.clear.disabled = count === 0;
    if (this.controls.swapNote) {
      if (this.swap && this.swap.removed.length > 0) {
        const removed = this.swap.removed.map((id) => this.nameOf(id)).join(t('mods.list_separator'));
        this.controls.swapNote.textContent = t('mods.swap_note', {
          added: this.nameOf(this.swap.added),
          removed,
        });
        this.controls.swapNote.classList.remove('hidden');
      } else {
        this.controls.swapNote.textContent = '';
        this.controls.swapNote.classList.add('hidden');
      }
    }
  }

  renderDetail() {
    const detail = this.controls.detail;
    if (!detail) return;
    detail.replaceChildren();
    const doc = this.document;
    const focus = this.focusedId ? MODS.find((mod) => mod.id === this.focusedId) : null;
    if (!focus) {
      const idle = doc.createElement('span');
      idle.className = 'mods-detail-idle';
      idle.textContent = t('mods.detail_idle');
      detail.appendChild(idle);
      return;
    }
    const badge = doc.createElement('span');
    badge.className = `mods-detail-code cat-${focus.category}`;
    badge.textContent = focus.code;
    const title = doc.createElement('strong');
    title.className = 'mods-detail-name';
    title.textContent = this.nameOf(focus.id);
    const desc = doc.createElement('span');
    desc.className = 'mods-detail-desc';
    const conflicts = focus.conflicts.filter((other) => this.state?.enabled?.has(other));
    const conflictNote =
      !this.state?.enabled?.has(focus.id) && conflicts.length > 0
        ? ` · ${t('mods.conflict_hint')}`
        : '';
    desc.textContent = `${t(`mods.item.${focus.id}.desc`)}${conflictNote}`;
    const mult = doc.createElement('span');
    mult.className = 'mods-detail-mult mono';
    mult.textContent =
      focus.id === 'autoplay'
        ? t('mods.unranked_chip')
        : `${t('mods.multiplier')} ${this.singleModifierLabel(focus.id)}`;
    detail.appendChild(badge);
    detail.appendChild(title);
    detail.appendChild(mult);
    detail.appendChild(desc);
  }

  appendRateRow(container, { label, min, max, value, key }) {
    const doc = this.document;
    const row = doc.createElement('div');
    row.className = 'crow mods-rate-row';
    const labelEl = doc.createElement('label');
    labelEl.className = 'cname';
    labelEl.textContent = label;
    const minus = doc.createElement('button');
    minus.type = 'button';
    minus.className = 'pill pill-small mods-step-btn';
    minus.textContent = '−';
    minus.setAttribute('aria-label', t('mods.rate.step_down'));
    minus.disabled = value <= min + 1e-6;
    minus.addEventListener('click', () => {
      const next = setModRate(this.state, { [key]: round2(Number(value) - 0.05) });
      this.swap = null;
      this.commit(next);
    });
    const input = doc.createElement('input');
    input.type = 'range';
    input.className = 'mods-rate-slider';
    input.min = String(min);
    input.max = String(max);
    input.step = '0.01';
    input.value = String(value);
    input.disabled = max <= min + 1e-6;
    input.setAttribute('aria-label', label);
    const plus = doc.createElement('button');
    plus.type = 'button';
    plus.className = 'pill pill-small mods-step-btn';
    plus.textContent = '+';
    plus.setAttribute('aria-label', t('mods.rate.step_up'));
    plus.disabled = value >= max - 1e-6;
    plus.addEventListener('click', () => {
      const next = setModRate(this.state, { [key]: round2(Number(value) + 0.05) });
      this.swap = null;
      this.commit(next);
    });
    const readout = doc.createElement('span');
    readout.className = 'cvalue mono';
    readout.textContent = `${Number(value).toFixed(2)}×`;
    input.addEventListener('input', () => {
      readout.textContent = `${Number(input.value).toFixed(2)}×`;
    });
    input.addEventListener('change', () => {
      const next = setModRate(this.state, { [key]: Number(input.value) });
      this.swap = null;
      this.commit(next);
    });
    row.appendChild(labelEl);
    row.appendChild(minus);
    row.appendChild(input);
    row.appendChild(plus);
    row.appendChild(readout);
    container.appendChild(row);
  }

  renderRateControls() {
    const container = this.controls.rateControls;
    if (!container) return;
    container.replaceChildren();
    const active = activeRateMod(this.state);
    container.classList.toggle('hidden', !active);
    if (!active) return;
    const config = this.state.rates[active.id];
    const doc = this.document;
    const head = doc.createElement('div');
    head.className = 'mods-rate-head';
    const name = doc.createElement('span');
    name.className = 'mods-rate-name';
    name.textContent = this.nameOf(active.id);
    const readout = doc.createElement('span');
    readout.className = 'mods-rate-value mono';
    readout.textContent = rateLabel(this.state);
    head.appendChild(name);
    head.appendChild(readout);
    container.appendChild(head);

    const limits = RATE_LIMITS[active.id];
    if (active.id === 'wind_up' || active.id === 'wind_down') {
      const step = 0.01;
      let initialMin = limits[0];
      let initialMax = limits[1];
      let finalMin = limits[0];
      let finalMax = limits[1];
      if (active.id === 'wind_up') {
        initialMax = Math.min(limits[1], Math.max(limits[0], round2(config.final_rate - step)));
        finalMin = Math.max(limits[0], Math.min(limits[1], round2(config.initial + step)));
      } else {
        initialMin = Math.max(limits[0], Math.min(limits[1], round2(config.final_rate + step)));
        finalMax = Math.min(limits[1], Math.max(limits[0], round2(config.initial - step)));
      }
      this.appendRateRow(container, {
        label: t('mods.rate.initial'),
        min: initialMin,
        max: Math.max(initialMin, initialMax),
        value: config.initial,
        key: 'initial',
      });
      this.appendRateRow(container, {
        label: t('mods.rate.final'),
        min: Math.min(finalMin, finalMax),
        max: finalMax,
        value: config.final_rate,
        key: 'final_rate',
      });
    } else {
      this.appendRateRow(container, {
        label: t('mods.rate.rate'),
        min: limits[0],
        max: limits[1],
        value: config.rate,
        key: 'rate',
      });
    }

    const foot = doc.createElement('div');
    foot.className = 'crow mods-rate-foot';
    const pitch = this.state.rates[active.id]?.pitch ?? active.defaultPitch;
    const pitchLabel = doc.createElement('span');
    pitchLabel.className = 'cnote mods-rate-pitch';
    pitchLabel.textContent = t('mods.rate.pitch_label', {
      pitch: t(pitch === 'follow_rate' ? 'mods.pitch.follow_rate' : 'mods.pitch.preserve'),
    });
    const reset = doc.createElement('button');
    reset.type = 'button';
    reset.className = 'pill pill-small';
    reset.textContent = t('mods.rate.reset');
    reset.addEventListener('click', () => {
      const next = setModRate(this.state, DEFAULT_RATES[active.id]);
      this.swap = null;
      this.commit(next);
    });
    foot.appendChild(pitchLabel);
    foot.appendChild(reset);
    container.appendChild(foot);
  }

  renderHud() {
    const hudEl = this.controls.hud;
    if (!hudEl) return;
    hudEl.replaceChildren();
    const enabled = MODS.filter((descriptor) => this.state?.enabled?.has(descriptor.id));
    const failure = this.hud?.game?.mod_failure;
    const failureKey =
      failure === 'perfect'
        ? 'mods.failure.perfect'
        : failure === 'sudden_death'
          ? 'mods.failure.sudden_death'
          : null;
    const unranked = isUnranked(this.state);
    if (enabled.length === 0 && !failureKey) {
      hudEl.classList.add('hidden');
      return;
    }
    const doc = this.document;
    hudEl.classList.remove('hidden');
    const activeRate = rateLabel(this.state);
    for (const descriptor of enabled) {
      const pill = doc.createElement('span');
      pill.className = `hud-mod-pill cat-${descriptor.category}`;
      pill.textContent =
        descriptor.isRate && activeRate ? `${descriptor.code} ${activeRate}` : descriptor.code;
      pill.title = this.nameOf(descriptor.id);
      hudEl.appendChild(pill);
    }
    if (failureKey) {
      const fail = doc.createElement('span');
      fail.className = 'hud-fail-pill';
      fail.textContent = t(failureKey);
      hudEl.appendChild(fail);
    }
    const [multiplierStart, multiplierEnd] = scoreMultiplierRange(this.state);
    const hasMultiplier =
      Math.abs(multiplierStart - 1) > 1e-9 || Math.abs(multiplierEnd - 1) > 1e-9;
    if (!unranked && hasMultiplier) {
      const multiplier = doc.createElement('span');
      multiplier.className = 'hud-mod-pill hud-mult-pill';
      multiplier.textContent = formatMultiplierRange(this.state);
      multiplier.title = t('mods.multiplier');
      hudEl.appendChild(multiplier);
    }
    if (unranked) {
      const pill = doc.createElement('span');
      pill.className = 'hud-mod-pill hud-unranked';
      pill.textContent = t('mods.unranked');
      hudEl.appendChild(pill);
    }
  }
}
