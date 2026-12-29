// Read-only multi-pack resource boundary. Never resolve a pack reference as a URL.
export function asset(packs, ref) {
  const [id, path] = ref.split('#');
  const blob = packs.get(id)?.files.get(path);
  if (!blob) throw new Error(`Missing asset: ${ref}`);
  return blob;
}

async function hash(data) {
  const digest = await crypto.subtle.digest('SHA-256', data);
  return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
}

async function fingerprint(meta, sources) {
  if (!globalThis.crypto?.subtle) return null;
  const entries = [];
  for (const key of [...sources.keys()].sort()) {
    entries.push([key, await hash(await sources.get(key).arrayBuffer())]);
  }
  return hash(new TextEncoder().encode(JSON.stringify([meta, entries])));
}

async function json(blob) {
  if (!blob) return undefined;
  if (blob.size > 32 * 1024 * 1024) throw new Error('JSON > 32 MiB');
  return JSON.parse(await blob.text());
}

export async function describePack(files, legacyId) {
  if (files.has('preset.json') && files.size === 1 && !legacyId) {
    const bundle = await json(files.get('preset.json'));
    const profile = bundle?.profile;
    if (bundle?.schema_version !== 1 || !profile || typeof profile !== 'object' || Array.isArray(profile)) {
      throw new Error('Invalid preset.json');
    }
    const digest = await fingerprint('rbpreset', files);
    const id = 'preset-' + (digest ?? crypto.getRandomValues(new Uint32Array(2)).join('-'));
    const name = bundle.name || id;
    const { slots, params, theme, layout_snapshots: snapshots } = profile;
    const layouts = { ...profile.layouts };
    files = new Map(files);
    for (const screen of ['gameplay', 'select', 'ready', 'result']) {
      const snapshot = snapshots?.[screen];
      if (!snapshot) continue;
      const path = 'layouts/' + screen + '.json';
      files.set(path, new Blob([JSON.stringify(snapshot)], { type: 'application/json' }));
      layouts[screen] = '@self#' + path;
    }
    const preset = { id: 'default', name, slots, params, theme, layouts };
    const manifest = { schema_version: 2, id, name, presets: [preset] };
    files.set('skin.json', new Blob([JSON.stringify(manifest)]));
  }
  const manifest = await json(files.get('skin.json'));
  if (files.has('skin.json') && (!manifest?.id || manifest.id === 'legacy-imported')) {
    throw new Error('Invalid skin.json id');
  }
  const id = manifest?.id ?? legacyId ?? `v1-${(await fingerprint('v1', files))?.slice(0, 20) ?? crypto.getRandomValues(new Uint32Array(2)).join('-')}`;
  const atlas = await json(files.get('atlas.json'));
  return { id, files, source: { id, files: [...files.keys()].sort(), manifest, atlas } };
}

export function resolvePacks(packs, preset, resolve) {
  const input = { packs: [...packs.values()].map(pack => pack.source), profile: { preset } };
  return JSON.parse(resolve(JSON.stringify(input)));
}

async function toPng(blob) {
  const image = await createImageBitmap(blob);
  try {
    if (image.width > 8192 || image.height > 8192) throw new Error('WebP > 8192');
    const canvas = new OffscreenCanvas(image.width, image.height);
    canvas.getContext('2d').drawImage(image, 0, 0);
    return await canvas.convertToBlob({ type: 'image/png' });
  } finally { image.close(); }
}

export async function compile({ resolved, sources, edge }, Compiler, store) {
  const key = await fingerprint(['rbskin-1', edge, resolved], sources);
  const cached = await store.atlas(key);
  if (cached) return cached;
  const compiler = new Compiler();
  try {
    for (const [ref, blob] of sources) {
      const [pack, path] = ref.split('#');
      const png = /\.webp$/i.test(path) ? await toPng(blob) : blob;
      compiler.source(pack, path, new Uint8Array(await png.arrayBuffer()));
    }
    const manifest = compiler.compile(resolved, edge);
    const blob = new Blob([compiler.take_png()], { type: 'image/png' });
    const output = { manifest, blob };
    await store.atlas(key, output);
    return output;
  } finally { compiler.free(); }
}

export function atlasRequest(packs, plan, edge) {
  const sources = new Map();
  for (const { pack, src } of Object.values(plan.sprites)) {
    const ref = `${pack}#${src}`;
    sources.set(ref, asset(packs, ref));
  }
  // Inactive catalog entries and warnings are not compiler inputs.
  const { catalog, warnings, ...resolved } = plan;
  return { sources, edge, resolved: JSON.stringify(resolved) };
}

export async function bake(request, Compiler, store) {
  // Module workers may be unavailable on older browsers or blocked by a static host's CSP.
  if (typeof Worker !== 'undefined') {
    let worker;
    try {
      worker = new Worker(new URL('./skin-worker.mjs', import.meta.url), { type: 'module' });
      const result = await new Promise((resolve, reject) => {
        worker.onmessage = event => resolve(event.data);
        worker.onerror = reject;
        worker.onmessageerror = reject;
        worker.postMessage(request);
      });
      if (result.error) throw new Error(result.error);
      return result;
    } catch (error) {
      if (error instanceof Error && error.name === 'Error') throw error;
      console.warn('Skin worker unavailable', error);
    } finally { worker?.terminate(); }
  }
  return compile(request, Compiler, store);
}

// Pack-qualified archive keys also disambiguate equal movie/texture names across slots.
export class PresetCatalog {
  constructor(packs, plan) {
    this.packs = packs;
    this.ui = plan.ui;
    this.bindings = new Map();
    const group = (pack, archive) => {
      const key = archive === 'music' ? 'music' : `${pack}#${archive}`;
      if (!this.bindings.has(key)) {
        this.bindings.set(key, { pack, archive, slots: [], roles: Object.create(null) });
      }
      return this.bindings.get(key);
    };
    for (const [slot, component] of Object.entries(plan.components)) {
      const { pack, legacy_archive, legacy_music } = component;
      if (legacy_archive) group(pack, legacy_archive).slots.push(slot);
      if (legacy_music) group(pack, legacy_music).slots.push(slot);
    }
    for (const [role, { pack, archive, scene, optional }] of Object.entries(plan.animations)) {
      const binding = group(pack, archive);
      binding.roles[role] = scene;
      if (optional === true) (binding.optional ??= []).push(role);
    }
  }

  async animationScene(key) {
    const { pack, archive } = this.bindings.get(key);
    return asset(this.packs, `${pack}#anim/${archive}.anim.json`).text();
  }

  async animationTexture(key, name) {
    const { pack, archive } = this.bindings.get(key);
    return this.packs.get(pack).files.get(`anim/textures/${archive}/${name}.png`) ?? null;
  }

  async readUi(name) {
    return this.ui[name] ? asset(this.packs, this.ui[name]) : null;
  }
}

// Only referenced local images are decoded. Copy to small canvases, so invalidating a
// preset does not leave ImageBitmap resources alive or trigger decoding during play.
export async function layoutImages(packs, layout, decode = globalThis.createImageBitmap?.bind(globalThis)) {
  const images = new Map();
  if (!layout || !decode) return images;
  const profiles = layout.profiles ?? {};
  let pixels = 0;
  for (const profile of [layout, profiles['gameplay.portrait'], profiles['gameplay.landscape'], profiles['gameplay.dual']]) {
    const items = profile?.widgets ?? profile;
    if (!Array.isArray(items)) continue;
    for (const node of items) {
      const ref = node?.props?.image;
      if (node?.type !== 'custom_widget' || typeof ref !== 'string' || images.has(ref)) continue;
      if (!/^[\w.-]+#[^#:]+\.(?:png|webp)$/i.test(ref) || ref.includes('\\') || ref.split('#')[1].split('/').some(s => !s || s === '.' || s === '..')) {
        throw new Error('Invalid layout image reference');
      }
      const [pack, path] = ref.split('#');
      const source = packs.get(pack)?.files.get(path);
      if (!source) continue; // Config-only imports keep the editable text fallback.
      if (images.size >= 64 || source.size > 32 * 1024 * 1024) throw new Error('Layout image limit exceeded');
      const bitmap = await decode(source);
      try {
        const scale = Math.min(1, 1024 / Math.max(bitmap.width, bitmap.height));
        const w = Math.max(1, Math.round(scale * bitmap.width));
        const h = Math.max(1, Math.round(scale * bitmap.height));
        pixels += w * h;
        if (pixels > 8 * 1024 * 1024) throw new Error('Layout pixel budget exceeded');
        const surface = document.createElement('canvas');
        surface.width = w;
        surface.height = h;
        surface.getContext('2d').drawImage(bitmap, 0, 0, w, h);
        images.set(ref, surface);
      } finally { bitmap.close(); }
    }
  }
  return images;
}

export async function preparePreset(packs, plan) {
  const layout = plan.layouts?.gameplay?.startsWith('builtin#') ? null : plan.layouts?.gameplay;
  const theme = plan.theme?.startsWith('builtin#') ? null : plan.theme;
  const audio = new Map();
  for (const [key, cue] of Object.entries(plan.audio)) {
    audio.set(key, { ...cue, blob: asset(packs, `${cue.pack}#${cue.src}`) });
  }
  const layoutData = layout && await json(asset(packs, layout));
  return {
    layout: layoutData,
    images: await layoutImages(packs, layoutData),
    theme: theme && await json(asset(packs, theme)),
    style: plan.components['hud.style']?.style,
    audio,
  };
}
