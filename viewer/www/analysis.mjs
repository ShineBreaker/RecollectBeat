import { t } from './i18n.mjs';
import { DIFF_NAMES } from './library.mjs';
import { MODS, formatMultiplier } from './mods.mjs';

const colors = ['#763292','#105875','#ba4310','#387016','#b31e58'];
const pct = n => (n / 100).toFixed(2) + '%';
const label = key => t('detail.axis.' + key);
const name = row => DIFF_NAMES[row.diff] || row.diff;
const keyFor = (path, hash) => JSON.stringify([path, hash]);
const packageFor = path => path.slice(0, path.lastIndexOf('/')) || path;
const validInputs = inputs => Array.isArray(inputs) && inputs.length > 0 && inputs.length <= 100000 &&
  inputs.every((item,index) => item && typeof item === 'object' && Number.isSafeInteger(item.id) && item.id >= 0 && item.id <= 0xffffffff &&
    ['down','move','up'].includes(item.kind) && Number.isFinite(item.x) && item.x >= 0 && item.x <= 1 &&
    Number.isFinite(item.y) && item.y >= 0 && item.y <= 1 && Number.isFinite(item.time) &&
    (index === 0 || inputs[index - 1].time <= item.time));
function el(tag, text) {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  return node;
}

const MOD_BY_ID = new Map(MODS.map((mod) => [mod.id, mod]));

function reportModIds(report) {
  return Array.isArray(report?.mods?.enabled) ? report.mods.enabled : [];
}

function reportMultiplier(report) {
  const value = report?.scoreMultiplier;
  return typeof value === 'number' && Number.isFinite(value) ? value : null;
}

function reportModSummary(report) {
  const ids = reportModIds(report);
  const multiplier = reportMultiplier(report);
  const showMultiplier = multiplier !== null && (ids.length > 0 || Math.abs(multiplier - 1) > 1e-9);
  if (ids.length === 0 && !showMultiplier) return '';
  const parts = [];
  if (ids.length > 0) parts.push(ids.map((id) => MOD_BY_ID.get(id)?.code ?? id).join(' '));
  if (showMultiplier) parts.push(formatMultiplier(multiplier));
  return ' · ' + parts.join(' · ');
}

function appendReportMods(parent, report) {
  const ids = reportModIds(report);
  const multiplier = reportMultiplier(report);
  const showMultiplier = multiplier !== null && (ids.length > 0 || Math.abs(multiplier - 1) > 1e-9);
  if (ids.length === 0 && !showMultiplier) return;
  const row = el('div');
  row.className = 'analysis-mods';
  for (const id of ids) {
    const pill = el('span', MOD_BY_ID.get(id)?.code ?? id);
    pill.className = 'analysis-mod-pill';
    pill.title = t(`mods.item.${id}.name`);
    row.append(pill);
  }
  if (showMultiplier) {
    const pill = el('span', `${t('mods.multiplier')} ${formatMultiplier(multiplier)}`);
    pill.className = 'analysis-mult-pill';
    row.append(pill);
  }
  parent.append(row);
}

export function retain(rows, report) {
  if (report.autoplay || report.playerIndex !== 0) return rows;
  const updated = [report, ...rows];
  const bestAchievement = updated.reduce((a,b) => a.achievementBasisPoints >= b.achievementBasisPoints ? a : b);
  const bestScore = updated.reduce((a,b) => a.score >= b.score ? a : b);
  const kept = updated.slice(0,200);
  if (!kept.includes(bestAchievement)) kept.push(bestAchievement);
  if (!kept.includes(bestScore)) kept.push(bestScore);
  const replayable = new Set(updated.slice(0, 20));
  return kept.map(run => replayable.has(run) || !run.inputs?.length ? run : { ...run, inputs: [] });
}

let database;
function openDatabase() {
  database ??= new Promise((resolve, reject) => {
    const request = indexedDB.open('recollectbeat.history', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('runs');
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  return database;
}

async function records(path, hash, report) {
  const db = await openDatabase();
  const key = [path, hash];
  return new Promise((resolve, reject) => {
    const tx = db.transaction('runs', report ? 'readwrite' : 'readonly');
    const store = tx.objectStore('runs');
    const request = store.get(key);
    let rows;
    request.onsuccess = () => {
      rows = request.result ?? [];
      if (report) {
        rows = retain(rows, report);
        store.put(rows, key);
      }
    };
    tx.onabort = () => reject(tx.error);
    tx.oncomplete = () => resolve(rows);
  });
}

async function allRecords() {
  const db = await openDatabase();
  return new Promise((resolve,reject) => {
    const tx = db.transaction('runs','readonly');
    const store = tx.objectStore('runs');
    const keys = store.getAllKeys();
    const values = store.getAll();
    tx.onabort = () => reject(tx.error);
    tx.oncomplete = () => resolve(new Map(keys.result.map((key,index)=>[JSON.stringify(key),values.result[index]])));
  });
}

export function reader(catalog, viewer) {
  let signature = '';
  let dataRef;
  let songsRef;
  const cache = new Map();
  const read = async path => {
    if (!cache.has(path)) {
      const report = viewer.analyzeChart(await catalog.chartText(path), []);
      if (report) {
        cache.set(path, report);
        while (cache.size > 512) cache.delete(cache.keys().next().value);
      }
      return report;
    }
    return cache.get(path);
  };
  read.refresh = () => {
    const next = catalog.source + ':' + catalog.songs.flatMap(song => [song.id,...Object.values(song.charts).map(chart => chart.path)]).join('|');
    if (next !== signature || dataRef !== catalog.data || songsRef !== catalog.songs) {
      signature = next;
      dataRef = catalog.data;
      songsRef = catalog.songs;
      cache.clear();
    }
  };
  return read;
}

function radar(keys, series) {
  const canvas = el('canvas');
  canvas.className = 'analysis-radar';
  canvas.width = 840;
  canvas.height = 580;
  const ctx = canvas.getContext('2d');
  ctx.scale(2,2);
  ctx.font = '13px sans-serif';
  ctx.textAlign = 'center';
  const point = (index, radius) => {
    const angle = 2 * Math.PI * index / keys.length;
    return [210 + Math.sin(angle) * radius,145 - Math.cos(angle) * radius];
  };
  function polygon(values, index) {
    ctx.beginPath();
    keys.forEach((key, slot) => ctx.lineTo(...point(slot,values ? values[key] : index)));
    ctx.closePath();
    ctx.strokeStyle = values ? colors[index] : '#b5975d';
    ctx.lineWidth = values ? 2 : 1;
    ctx.setLineDash(values && index ? [index * 3, 4] : []);
    ctx.stroke();
  }
  for (const radius of [25,50,75,100]) {
    polygon(null, radius);
    ctx.fillText(radius,198,145-radius);
  }
  keys.forEach((key, slot) => ctx.fillText(label(key), ...point(slot,122),145));
  series.forEach((entry,index)=>polygon(entry.values ?? entry,entry.colorIndex ?? index));
  return canvas;
}

function result(parent, report, jump, replay) {
  parent.append(el('h3',[report.rank,pct(report.achievementBasisPoints),report.score,'×'+report.maxCombo,report.clear ? 'CLEAR' : 'FAILED'].join(' · ')));
  appendReportMods(parent, report);
  const gap = report.rankGap;
  if (gap) parent.append(el('p','→ '+gap.nextRank+' '+pct(gap.nextBasisPoints)+' · Δ'+gap.weightNeeded+' · '+
    ['great','good','miss'].map(key => key.toUpperCase()+'→JUST '+(gap[key+'ToJust'] ?? '—')).join(' / ')));
  const grid = el('table');
  const grades = ['just','great','good','keep','miss'];
  const data = [null,report.counters,...report.byNoteKind,...report.bySide,...report.byPosition];
  data.forEach((item,index) => {
    const row = el('tr');
    row.append(el('th',['','Σ','TAP','LONG','SLIDE','SWITCH','SIDE 0','SIDE 1','BOTTOM','TOP'][index]),
      ...grades.map(key => el('td',item ? item[key] : key.toUpperCase())));
    grid.append(row);
  });
  parent.append(grid,el('p','MISS / c0 ≤−3 … ≥3 · '+report.timingBuckets.join(' / ')));
  const bars = el('canvas');
  bars.className = 'analysis-timeline';
  bars.width = 1200;
  bars.height = 120;
  const barsContext = bars.getContext('2d');
  const max = Math.max(1,...report.timingBuckets);
  report.timingBuckets.forEach((count,index)=>{
    const width = 1200/report.timingBuckets.length;
    const height = 90*count/max;
    barsContext.fillStyle = index===0 ? '#e15e72' : '#bd9d5c';
    barsContext.fillRect(index*width+7,105-height,width-14,height);
    barsContext.fillStyle = '#fff';
    barsContext.fillText(String(count),index*width+width/2,100-height);
  });
  parent.append(bars);
  const timing = report.timing;
  if (timing?.samples) parent.append(el('p','μ '+timing.mean_ms.toFixed(2)+' ms · P50 '+timing.median_ms.toFixed(2)+
    ' ms · EARLY / ON TIME / LATE '+[timing.early,timing.on_time,timing.late].join(' / ')));
  const plot = el('canvas');
  plot.className = 'analysis-timeline';
  plot.width = 1200;
  plot.height = 72;
  const plotContext = plot.getContext('2d');
  report.losses.forEach(loss=>{
    const level = ['GREAT','GOOD','MISS'].indexOf(loss.grade);
    plotContext.fillStyle = ['#93baff','#ffc64c','#ff6577'][level];
    plotContext.fillRect(1196*loss.arrivalMs/Math.max(1,report.lengthMs),50-level*16,4,14+level*16);
  });
  plot.onclick = event => jump(report.lengthMs*event.offsetX/plot.clientWidth/1000);
  parent.append(plot);
  report.lossBySection.forEach(index => {
    const section = report.sections[index];
    parent.append(el('div',section.startMs/1000+'–'+section.endMs/1000+' s · −'+section.lostWeight+' · '+(section.accuracy*100).toFixed(2)+'%'));
  });
  const link = el('a','↓ JSON');
  link.download = 'report.json';
  link.href = 'data:application/json;charset=utf-8,'+encodeURIComponent(JSON.stringify(report));
  parent.append(link);
  if (validInputs(report.inputs) && replay) {
    const button = el('button',t('detail.replay'));
    button.type = 'button';
    button.onclick = () => replay(report.inputs);
    parent.append(button);
  }
}

function history(parent,runs,jump,replay) {
  if (!runs.length) return;
  parent.append(el('h3',t('detail.history')+' · PB '+pct(Math.max(...runs.map(run=>run.achievementBasisPoints)))));
  const trend = el('canvas');
  trend.className = 'analysis-timeline';
  trend.width = 1200;
  trend.height = 120;
  const ctx = trend.getContext('2d');
  const points = runs.slice(0,12).reverse();
  const low = Math.min(...points.map(run=>run.achievementBasisPoints));
  const high = Math.max(...points.map(run=>run.achievementBasisPoints),low+1);
  const xy = points.map((run,index)=>[20+1160*index/Math.max(1,points.length-1),110-90*(run.achievementBasisPoints-low)/(high-low)]);
  ctx.beginPath();
  xy.forEach(([x,y])=>ctx.lineTo(x,y));
  ctx.strokeStyle = '#c27a12';
  ctx.lineWidth = 4;
  ctx.stroke();
  xy.forEach(([x,y],index)=>{
    ctx.beginPath();
    ctx.arc(x,y,6,0,Math.PI*2);
    ctx.fillStyle = '#387016';
    ctx.fill();
    ctx.fillStyle = '#302618';
    ctx.fillText(String(index+1),x,10);
  });
  parent.append(trend);
  const picker = el('select');
  const panel = el('div');
  picker.append(new Option('—',''));
  runs.forEach((run,index) => picker.append(new Option(new Date(run.savedAt).toLocaleString()+' · '+pct(run.achievementBasisPoints)+reportModSummary(run),index)));
  picker.onchange = () => {
    panel.replaceChildren();
    if (picker.value !== '') result(panel,runs[picker.value],jump,replay);
  };
  parent.append(picker,panel);
}

export const TIMELINE_TYPES = ['tap', 'long', 'slide', 'slider', 'switchLong'];
export const TIMELINE_COLORS = ['#eec76c', '#a887dc', '#58be9a', '#58d5f5', '#df607a'];

export function timelineTotals(report) {
  const bins = report?.timeline || [];
  const sum = Object.fromEntries(TIMELINE_TYPES.map(type => [type, 0]));
  bins.forEach(bin => {
    TIMELINE_TYPES.forEach(type => {
      sum[type] += bin?.[type] || 0;
    });
  });
  return sum;
}

function renderTimeline(body, report, jump) {
  const canvas = el('canvas');
  canvas.className = 'analysis-timeline';
  canvas.width = 1200;
  canvas.height = 220;
  const ctx = canvas.getContext('2d');
  const bins = report.timeline || [];
  const end = bins.at(-1)?.endMs || 1000;
  const peak = Math.max(1,...bins.map(bin=>bin.count));
  const types = TIMELINE_TYPES;
  const colors = TIMELINE_COLORS;
  const sum = types.map(type => 0);
  ctx.fillStyle = '#f2c85d33';
  ctx.fillRect(1200*report.peakStartMs/end,0,1200*4000/end,220);
  bins.forEach(bin=>{
    let bottom = 210;
    types.forEach((type,kind)=>{
      const value = bin?.[type] || 0;
      sum[kind] += value;
      const height = 180*value/peak;
      ctx.fillStyle = colors[kind];
      ctx.fillRect(1200*bin.startMs/end,bottom-height,1200*1000/end,height);
      bottom -= height;
    });
  });
  ctx.fillStyle = '#fff9';
  (report.bpmChangesMs || []).forEach(ms=>ctx.fillRect(1200*ms/end,0,2,220));
  const totals = timelineTotals(report);
  const key = el('p',types.map(type => type.toUpperCase()+' '+(totals[type] || 0)).join(' · ')+
    ' · TOP '+report.topCount+' · SIDE '+report.sideCounts.join('/')+' · PEAK '+(report.peakStartMs/1000)+' s');
  canvas.onpointermove = event => {
    const ms = end*event.offsetX/canvas.clientWidth;
    const bin = bins.find(item=>item.startMs<=ms&&ms<item.endMs);
    if (bin) canvas.title = (bin.startMs/1000)+' s · '+bin.count+' notes';
  };
  canvas.onclick = event => jump(end*event.offsetX/canvas.clientWidth/1000);
  body.append(key,canvas);
}

export function bindAnalysis({viewer,catalog,getBrowse,getLoadedPath,jump,loadSong,replay}) {
  const button = document.getElementById('analyzeChart');
  const dialog = document.getElementById('chartAnalysis');
  const body = document.getElementById('chartAnalysisBody');
  const read = reader(catalog,viewer);
  let token = 0;
  const runs = new Map();
  let displayedReport = null;
  let displayedPath = null;
  button.addEventListener('click', async () => {
    const browse = getBrowse();
    const song = browse && catalog.findSong(browse.id);
    const path = song?.charts[browse?.diff]?.path;
    const currentToken = ++token;
    if (!path) return;
    read.refresh();
    dialog.showModal();
    body.replaceChildren(el('p',t('detail.analysis_loading')));
    try {
      const report = await read(path);
      const current = getBrowse();
      if (currentToken !== token || !dialog.open || current?.id !== browse.id || current?.diff !== browse.diff) return;
      if (!report) throw new Error('analysis unavailable');
      body.replaceChildren();
      const progress = el('p',t('detail.analysis_progress',{done:0,total:catalog.chartCount()}));
      body.append(progress);
      const paths = [...new Map(catalog.songs.flatMap(item=>Object.entries(item.charts).map(([diff,chart])=>({diff,path:chart.path,packageKey:packageFor(chart.path),title:item.title,id:item.id})).filter(row=>row.path)).map(row=>[row.path,row])).values()];
      const all = [];
      for (let offset=0;offset<paths.length;offset+=8) {
        const chunk = await Promise.all(paths.slice(offset,offset+8).map(async row=>{
          try { return {...row,features:row.path===path ? report : await read(row.path)}; }
          catch { return null; }
        }));
        all.push(...chunk.filter(row=>row?.features));
        progress.textContent = t('detail.analysis_progress',{done:Math.min(offset+8,paths.length),total:paths.length});
        const latest = getBrowse();
        if (currentToken !== token || !dialog.open || latest?.id !== browse.id || latest?.diff !== browse.diff) return;
        await new Promise(resolve=>setTimeout(resolve,0));
      }
      const saved = await allRecords().catch(()=>null);
      if (currentToken !== token || !dialog.open || getBrowse()?.id !== browse.id || getBrowse()?.diff !== browse.diff) return;
      progress.textContent = t(all.length < 4 ? 'detail.analysis_note' : 'detail.analysis_percentile_note', {
        count: report.noteCount, length: report.lengthMs/1000, skipped: paths.length-all.length, samples: all.length,
      });
      async function locate(seconds) {
        dialog.close();
        if (getLoadedPath() !== path && !await loadSong(song,browse.diff)) return;
        if (getLoadedPath() === path) jump(seconds);
      }
      const samples = [];
      for (const row of all) {
        const key = keyFor(row.path,row.features.chartHash);
        const previous = runs.get(key) || saved?.get(JSON.stringify([row.path,row.features.chartHash])) || [];
        runs.set(key,previous);
        const best = previous.reduce((max,item)=>Math.max(max,item.achievementBasisPoints),0);
        samples.push({axes:row.features.axes,achievement:previous.length ? best : null,hash:row.features.chartHash,
          selected:row.packageKey===packageFor(path),level:catalog.findSongByPath(row.path)?.song.charts[row.diff]?.level});
      }
      const profile = viewer.profile ? viewer.profile(samples) : null;
      const compared = all.map((row,index)=>({row,index,percentile:profile?.normalized?.[index] ?? null}));
      body.append(el('p',t('detail.profile_note',{samples:profile?.samples ?? 0})));
      if (profile?.player) body.append(el('p',t('detail.player_profile',{axis:profile.weakAxis ? label(profile.weakAxis) : '—'})),radar(Object.keys(report.axes),[profile.player]));
      if (profile?.practice != null && all[profile.practice]) {
        const suggested = all[profile.practice];
        const practice = el('button',t('detail.practice',{title:suggested.title,difficulty:name(suggested)}));
        practice.type = 'button';
        practice.onclick = () => { dialog.close(); loadSong(catalog.findSongByPath(suggested.path)?.song,suggested.diff); };
        body.append(practice);
      }
      const sameSong = compared.filter(({row})=>row.packageKey===packageFor(path));
      const currentChart = sameSong.find(item=>item.row.path===path);
      const selectedCharts = [currentChart,...sameSong.filter(item=>item!==currentChart)].filter(Boolean);
      const list = el('div');
      const selected = new Set(selectedCharts.filter(item=>item.percentile).slice(0,4).map(item=>item.index));
      selectedCharts.forEach(({row,index,percentile},slot)=>{
        const raw = Object.entries(row.features.axes).map(([key,value])=>label(key)+' '+Number(value).toFixed(2)+(percentile ? ' (P'+percentile[key]+')' : '')).join(' · ');
        const item = el('button',name(row)+' · '+raw);
        item.type = 'button';
        item.className = 'analysis-compare';
        item.style.borderColor = colors[slot % colors.length];
        item.setAttribute('aria-pressed',String(selected.has(index)));
        item.disabled = !percentile;
        item.onclick = () => {
          if (selected.has(index)) selected.delete(index);
          else if (selected.size<4) selected.add(index);
          item.setAttribute('aria-pressed',String(selected.has(index)));
          const values = selectedCharts.flatMap((entry,slot)=>selected.has(entry.index) && entry.percentile
            ? [{values:entry.percentile,colorIndex:slot}] : []);
          if (radarNode) {
            const replacement = radar(Object.keys(report.axes),values);
            radarNode.replaceWith(replacement);
            radarNode = replacement;
          }
        };
        list.append(item);
        const rating = profile?.ratings?.[index];
        if (rating) list.append(el('p',t('detail.rating',{
          structure:rating.structure?.toFixed(2) ?? '—', fitted:rating.fitted?.toFixed(2) ?? '—', count:rating.count,
        })));
      });
      body.append(list);
      const values = selectedCharts.flatMap((item,slot)=>selected.has(item.index) ? [{values:item.percentile,colorIndex:slot}] : []);
      let radarNode = values.length ? radar(Object.keys(report.axes),values) : null;
      if (radarNode) body.append(radarNode);
      else body.append(el('p',t('detail.raw_note',{samples:profile?.samples ?? 0})));
      body.append(el('p',report.tags.map(tag=>t('detail.tag.'+tag)).join(' · ')));
      renderTimeline(body,report,locate);
      history(body,runs.get(keyFor(path,report.chartHash)) || [],locate,events=>{dialog.close();replay(path,browse.diff,events);});
      if (!saved) body.append(el('p',t('detail.history_unavailable')));
      displayedReport = report;
      displayedPath = path;
      if (runs.has(keyFor(path,report.chartHash))) {
        const latest = runs.get(keyFor(path,report.chartHash))?.[0];
        if (latest) {
          const section = el('section');
          section.className = 'analysis-result';
          section.append(el('h2',t('detail.result')));
          result(section,latest,locate,events=>{dialog.close();replay(path,browse.diff,events);});
          body.append(section);
        }
      }
    } catch {
      if (currentToken===token) body.replaceChildren(el('p',t('detail.analysis_unavailable')));
    }
  });
  dialog.addEventListener('close',()=>{token++;});
  return (report, inputs = []) => {
    if (!report || report.autoplay || report.playerIndex!==0) return;
    const path = getLoadedPath?.();
    if (!path) return;
    records(path,report.chartHash,{...report,savedAt:Date.now(),inputs}).then(rows=>{
      runs.set(keyFor(path,report.chartHash),rows);
      if (dialog.open && displayedPath===path && displayedReport?.chartHash===report.chartHash) {
        body.querySelector('.analysis-result')?.remove();
        const section = el('section');
        section.className = 'analysis-result';
        section.append(el('h2',t('detail.result')));
        result(section,rows[0],seconds=>jump(seconds),events=>{dialog.close();replay(path,report.difficulty,events);});
        body.append(section);
      }
    }).catch(()=>{
      if (dialog.open && displayedPath===path) body.append(el('p',t('detail.history_unavailable')));
    });
  };
}
