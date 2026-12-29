// Precompiled AFP gauge frames. Header offsets delimit frames; each triangle contains
// texture, blend, multiply/add RGBA and three normalized (x, y, u, v) vertices.
export function paintGauge(ctx, clip, fraction, x, y, width, height) {
  if (!clip) return false;
  const { data, images } = clip;
  const frame = Math.round(Math.max(0, Math.min(1, fraction)) * (data[0] - 2));
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(width, height);
  const alpha = ctx.globalAlpha;
  for (let i = data[frame]; i < data[frame + 1]; i += 22) {
    const texture = images[data[i]];
    const x0 = data[i + 10], y0 = data[i + 11], u = data[i + 12], v = data[i + 13];
    const dx = data[i + 14] - x0, dy = data[i + 15] - y0;
    const ex = data[i + 18] - x0, ey = data[i + 19] - y0;
    ctx.save();
    ctx.globalAlpha = alpha * Math.min(1, Math.max(0, data[i + 5] + data[i + 9]));
    ctx.globalCompositeOperation = data[i + 1] === 8 ? 'lighter' : data[i + 1] === 3 ? 'multiply' : 'source-over';
    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.lineTo(x0 + dx, y0 + dy);
    ctx.lineTo(x0 + ex, y0 + ey);
    ctx.closePath();
    if (texture) {
      const du = data[i + 16] - u, dv = data[i + 17] - v;
      const eu = data[i + 20] - u, ev = data[i + 21] - v;
      const det = du * ev - dv * eu;
      if (Math.abs(det) > 1e-10) {
        const a = (dx * ev - ex * dv) / det, b = (dy * ev - ey * dv) / det;
        const c = (ex * du - dx * eu) / det, d = (ey * du - dy * eu) / det;
        ctx.clip();
        ctx.transform(a, b, c, d, x0 - a * u - c * v, y0 - b * u - d * v);
        ctx.drawImage(texture, 0, 0, 1, 1);
      }
    } else if (data[i] === -1) {
      const channel = n => Math.round((data[i + n] + data[i + n + 4]) * 255);
      ctx.fillStyle = `rgb(${channel(2)},${channel(3)},${channel(4)})`;
      ctx.fill();
    }
    ctx.restore();
  }
  ctx.restore();
  return true;
}
