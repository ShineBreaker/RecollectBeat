// Presentation only: all scores, charge, timing samples and shake come from HudFrame.
import { t } from './i18n.mjs';
import { paintGauge } from './hud-gauge.mjs';

const ranks = ['C', 'B', 'A', 'AA', 'AAA', 'AAA+', 'S'];
const grades = ['JUST', 'GREAT', 'GOOD', 'KEEP', 'MISS'];
const clamp = n => Math.max(0, Math.min(1, n));
const color = (value, fallback) => /^#[0-9a-f]{6}$/i.test(value) ? value : fallback;

export function hudLayout(layout, width, height, solve, dual = false) {
  const scale = Math.min(width / 768, height / 1360);
  const field = [(width - scale * 768) / 2, (height - scale * 1360) / 2, scale * 768, scale * 1360];
  const wide = field[0] >= 175;
  const unit = Math.min(1, width / 340, height / 460);
  const left = wide ? 60 : 38;
  const w = Math.max(1, Math.min(200, wide ? field[0] - left - 12 : width / 2 - left - 4));
  const right = width - w - left;
  const top = wide ? height * 0.36 : Math.min(height * 0.18, 106);
  const bottom = height - 12;
  const base = {
    score: [left, top, w, 46 * unit],
    combo: [left, top + 50 * unit, w, 36 * unit],
    rival_score: [right, top, w, 46 * unit],
    rival_combo: [right, top + 50 * unit, w, 36 * unit],
    just_reflec_gauge: [left, top + 90 * unit, w, 13 * unit],
    rival_jr_gauge: [right, top + 90 * unit, w, 13 * unit],
    accuracy_rank: [right, bottom - 82 * unit, w, 26 * unit],
    clear_life_gauge: [left, bottom - 82 * unit, w, 26 * unit],
    judge_counts: [(width - Math.max(1, Math.min(width - 22, 400))) / 2, bottom - 47 * unit, Math.max(1, Math.min(width - 22, 400)), 36 * unit],
    timing_error_bar: [(width - w) / 2, bottom - 9 * unit, w, 8 * unit],
    waiting: [width / 2 - 60, height * 0.63, 120, 26 * unit],
  };
  const orientation = dual ? 'dual' : width > height ? 'landscape' : 'portrait';
  const source = layout?.profiles?.[`gameplay.${orientation}`] ?? layout ?? [];
  const overrides = source.widgets ?? (Array.isArray(source) ? source : []);
  if (!Array.isArray(overrides)) throw new Error('Invalid gameplay widgets');
  const items = overrides.map(item => {
    const stickerHeight = item.props?.image ? 120 : 32;
    const sticker = item.type === 'custom_widget' ? [width / 2 - 60, (height - stickerHeight) / 2, 120, stickerHeight] : undefined;
    return { ...item, base: Object.hasOwn(base, item.type) ? base[item.type] : item.base ?? sticker };
  });
  for (const [type, box] of Object.entries(base)) {
    if (!items.some(item => item.type === type)) items.push({ type, base: box });
  }
  const byId = new Map(items.map(item => [item.instance_id ?? item.type, item]));
  const result = JSON.parse(solve(JSON.stringify({ safe: [0, 0, width, height], playfield: field, widgets: items })));
  return result.widgets.map(box => ({ ...byId.get(box.instance_id), ...box })).sort((a, b) => a.z_index - b.z_index);
}

function sprite(entry, name) {
  return entry?.atlas.sprites?.[entry.atlas.roles?.[name] ?? name];
}

function digits(ctx, atlases, value, combo, rival, blue, gold, w, h) {
  const prefix = combo ? `combo_${rival ? 'small' : 'big'}_as_${gold ? 'yellow' : 'white'}`
    : `score_as_small_${blue ? 'blue' : 'red'}`;
  const row = combo ? 2 + Number(gold) : Number(blue);
  const dw = Math.min(w / value.length, h * 0.8);
  let x = -dw * value.length / 2;
  for (const digit of value) {
    let drawn = false;
    for (const atlas of atlases) {
      const single = sprite(atlas, `${prefix}_0${digit}`);
      const rect = single ?? sprite(atlas, 'hud_digits');
      if (!rect) continue;
      const sw = single ? rect.w : rect.w / 10, sh = single ? rect.h : rect.h / 4;
      ctx.drawImage(atlas.canvas, rect.x + (single ? 0 : Number(digit) * sw), rect.y + (single ? 0 : row * sh), sw, sh, x, -h / 2, dw, h);
      drawn = true;
      break;
    }
    if (!drawn) ctx.fillText(digit, x + dw / 2, 0, dw);
    x += dw;
  }
}

export class GameplayHud {
  constructor(canvas, solve) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.solve = solve;
    this.configure();
  }

  configure(preset = {}, atlases = [], gauges = new Map()) {
    this.preset = preset;
    this.atlases = atlases;
    this.gauges = gauges;
    this.nodes = null;
    this.last = new Int32Array(64);
    const palette = preset.theme?.colors ?? preset.theme;
    this.ink = color(palette?.ink_primary, '#fff8dd');
    this.local = color(palette?.local_color, '#ff8173');
    this.rival = color(palette?.opponent_color, '#78cdff');
    this.gold = color(palette?.gold_bright, '#ffda73');
    this.danger = color(palette?.danger_color, '#ff464d');

  }

  draw(viewer, state) {
    const { canvas, ctx } = this;
    if (!state.loaded) {
      if (!canvas.hidden) canvas.hidden = true;
      return;
    }
    canvas.hidden = false;
    const width = Math.max(1, canvas.clientWidth), height = Math.max(1, canvas.clientHeight);
    const ratio = Math.min(2, globalThis.devicePixelRatio || 1);
    const side = viewer.playerSide;
    const resize = !this.nodes || this.width !== width || this.height !== height || this.ratio !== ratio || side !== this.side;
    if (resize) {
      this.width = width;
      this.height = height;
      this.side = side;
      this.ratio = ratio;
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
      this.nodes = hudLayout(this.preset.layout, width, height, this.solve, side === 2);
    }
    const f = viewer.hudFrame(state.speed);
    if (!f) { canvas.hidden = true; return; }
    if (!resize && this.last.every((v, i) => v === f[i])) return;
    const reset = resize || f[0] !== this.last[0] || f[1] !== this.last[1] || f[2] < this.last[2];
    if (reset || this.last[4] !== f[4]) this.comboFrame = f[2];
    if (reset || this.last[6] !== f[6]) this.rivalFrame = f[2];
    this.last.set(f);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, width, height);
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    const scale = Math.min(width / 768, height / 1360);
    for (const node of this.nodes) {
      if (!node.visible || (node.type.startsWith('rival_') && !(f[21] & 16))) continue;
      const { width: w, height: h, type } = node;
      const dx = f[type === 'clear_life_gauge' ? 48 : 47] * scale / 1000;
      ctx.save();
      ctx.translate(node.x + w / 2 + dx, node.y + h / 2);
      ctx.rotate(node.rotation_deg * Math.PI / 180);
      ctx.globalAlpha = node.alpha;
      this.paint(ctx, node, f, state);
      ctx.restore();
    }
  }

  paint(ctx, node, f, state) {
    const { width: w, height: h, type, props } = node;
    const style = props?.style ?? this.preset.style;

    const rival = type.startsWith('rival_');
    const blue = (this.side === 1) !== rival;
    const tint = blue ? this.rival : this.local;
    const gold = Boolean(f[21] & (rival ? 8 : 4));
    const text = (value, x, y, size, fill = this.ink, max = w - 4) => {
      ctx.font = `bold ${size}px system-ui, sans-serif`;
      ctx.fillStyle = fill;
      ctx.shadowColor = '#000';
      ctx.shadowBlur = 4 * (this.ratio || 1);
      ctx.shadowOffsetY = this.ratio || 1;
      ctx.fillText(value, x, y, max);
      ctx.shadowColor = 'transparent';
    };
    const bar = (x, y, width, height, value, fill, role, reverse = false) => {
      if ((!style || style === 'arcade_afp') && paintGauge(ctx, this.gauges.get(role), value, x, y, width, height)) return;
      ctx.fillStyle = '#30364b';
      ctx.fillRect(x, y, width, height);
      ctx.fillStyle = fill;
      const extent = width * clamp(value);
      ctx.fillRect(reverse ? x + width - extent : x, y, extent, height);
    };
    switch (type) {
      case 'score': case 'rival_score': case 'combo': case 'rival_combo': {
        const combo = type.endsWith('combo');
        const value = f[(rival ? 5 : 3) + Number(combo)];
        if (combo && !value) return;
        const fill = combo ? gold ? this.gold : this.ink : tint;
        text(combo ? 'COMBO' : t(rival ? 'hud.rival_score' : 'hud.score'), 0, -h * 0.31, h * 0.25, fill);
        ctx.translate(0, h * 0.13);
        const bounce = combo ? 1 + 0.15 * clamp(1 - (f[2] - (rival ? this.rivalFrame : this.comboFrame)) / 8) : 1;
        const size = h * 0.59 * bounce;
        if (style?.startsWith('arcade_') && this.atlases.length) {
          digits(ctx, this.atlases, String(value), combo, rival, blue, gold, w, size);
        } else text(String(value), 0, 0, size, fill);
        break;
      }
      case 'accuracy_rank':
        text(`${(f[7] / 100).toFixed(2)}%  ${ranks[f[8]] ?? '—'}`, 0, -h * 0.05, h * 0.62);
        bar(-w / 2, h * 0.4, w, h * 0.1, f[7] / 10000, this.gold);
        break;
      case 'clear_life_gauge': {
        if (f[21] & 1) {
          const versus = Boolean(f[21] & 16);
          const span = versus ? w / 2 : w;
          const hp = f[12] / Math.max(1, f[13]);
          const danger = f[21] & 32;
          bar(-w / 2, 0, span, h * 0.5, hp, danger ? this.danger : tint, 'LifeGaugeYou', versus);
          if (versus) bar(0, 0, span, h * 0.5, f[14] / Math.max(1, f[15]), blue ? this.local : this.rival, 'LifeGaugeRival');
          // Life is stored in tenths; use the same nearest-point display as rbsim.
          const life = index => Math.round(f[index] / 10);
          text(`HP ${life(12)} / ${life(13)}${versus ? `   ·   ${life(14)} / ${life(15)}` : ''}`, 0, -h * 0.24, h * 0.46, danger ? this.danger : this.ink);
        } else {
          const fill = f[21] & 2 ? this.gold : tint;
          // 阶梯式两段条：0..70% 矮段（60% 高度），66..70% 斜坡，70..100% 满高；矩形外框描边。
          const barH = h * 0.5;
          const low = barH * 0.6;
          const rampStart = w * 0.66;
          const rampEnd = w * 0.70;
          ctx.fillStyle = '#30364b';
          ctx.fillRect(-w / 2, 0, w, barH);
          const fraction = clamp(f[9] / 1000);
          if (fraction > 0) {
            const shape = () => {
              ctx.beginPath();
              ctx.moveTo(-w / 2, barH);
              ctx.lineTo(-w / 2, barH - low);
              ctx.lineTo(-w / 2 + rampStart, barH - low);
              ctx.lineTo(-w / 2 + rampEnd, 0);
              ctx.lineTo(w / 2, 0);
              ctx.lineTo(w / 2, barH);
              ctx.closePath();
            };
            ctx.save();
            ctx.beginPath();
            ctx.rect(-w / 2, 0, w * fraction, barH);
            ctx.clip();
            shape();
            ctx.fillStyle = fill;
            ctx.fill();
            ctx.restore();
          }
          const stroke = Math.max(1, barH / 13);
          ctx.save();
          ctx.globalAlpha *= 0.22;
          ctx.strokeStyle = this.ink;
          ctx.lineWidth = stroke;
          ctx.strokeRect(-w / 2 + stroke / 2, stroke / 2, w - stroke, barH - stroke);
          ctx.restore();
          ctx.save();
          ctx.globalAlpha *= 0.5;
          ctx.strokeStyle = this.ink;
          ctx.lineWidth = stroke;
          ctx.beginPath();
          ctx.moveTo(-w / 2 + stroke / 2, barH - low);
          ctx.lineTo(-w / 2 + rampStart, barH - low);
          ctx.lineTo(-w / 2 + rampEnd, stroke / 2);
          ctx.stroke();
          ctx.restore();
          text(`CLEAR  ${(f[9] / 10).toFixed(1)}%`, 0, -h * 0.24, h * 0.46, fill);
        }
        break;
      }
      case 'just_reflec_gauge': case 'rival_jr_gauge': {
        const charge = f[rival ? 11 : 10];
        const step = w * 0.16;
        text('JR', -w * 0.41, 0, h * 0.85, this.gold, w * 0.16);
        for (let i = 0; i < 5; i++) {
          const value = clamp(charge / 100 - i);
          bar(-w * 0.3 + i * step, -h / 2, step * 0.91, h, value, value === 1 ? this.gold : tint, blue ? 'GaugeBlue' : 'GaugeRed');
        }
        break;
      }
      case 'judge_counts':
        for (let i = 0; i < 5; i++) {
          const x = (i - 2) * w / 5;
          text(grades[i], x, -h * 0.22, h * 0.3, i === 4 ? this.danger : this.gold, w / 5);
          text(String(f[16 + i]), x, h * 0.19, h * 0.44, this.ink, w / 5);
        }
        break;
      case 'timing_error_bar': {
        if (!f[26]) break;
        const offset = delta => w * (clamp(0.5 + delta / 3000) - 0.5);
        for (let i = 0; i < f[29]; i++) {
          ctx.fillStyle = f[30 + i] < 0 ? this.rival : this.local;
          ctx.fillRect(offset(f[30 + i]), -h / 2, 2, h);
        }
        ctx.fillStyle = this.gold;
        ctx.fillRect(offset(f[27]), -h / 2, 3, h);
        break;
      }
      case 'timing_text': text(`${f[27] / 10} ms · UR ${f[28] / 10}`, 0, 0, h * 0.65); break;
      case 'song_progress': bar(-w / 2, -h / 2, w, h, f[23] / Math.max(f[24], 1), this.gold); break;
      case 'song_info': text(state.trackMeta?.title ?? '', 0, 0, h * 0.6); break;
      case 'debug_perf': text(`${Math.round(state.fps)} fps`, 0, 0, h * 0.6); break;
      case 'custom_widget': {
        const image = this.preset.images?.get(props?.image);
        if (image) {
          const fit = Math.min(w / image.width, h / image.height);
          const dw = image.width * fit, dh = image.height * fit;
          ctx.drawImage(image, -dw / 2, -dh / 2, dw, dh);
        }
        if (props?.text) text(String(props.text), 0, 0, h * 0.6);
        break;
      }
      case 'waiting':
        if (f[23] < 0) {
            text(`${t('hud.waiting')}  ${(-f[23] / 1000).toFixed(1)} s`, 0, 0, h * 0.53);
        }
        break;
    }
  }
}
