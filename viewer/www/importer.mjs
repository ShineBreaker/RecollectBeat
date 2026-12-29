// External resource import for the browser viewer.
//
// Mirrors the Android importer's package semantics (player SongLibrary.kt):
// - song packages are directories (or ZIP entries) whose root holds song.json plus the
//   flat chart/audio/cover files it references; every path must be safe (no leading '/',
//   no backslashes, no '..' segments);
// - skin.json scopes a v2 pack; v1 uses the legacy atlas/ui/animation tails;
// - sound packs contribute the hit/ and ui/ trees (one wrapping directory tolerated).
// Everything stays in the browser: entries become Blobs, persistence lives in
// import-store.mjs, and catalogs consume the classified result.

import { errorDescriptor, localizedError } from './i18n.mjs';

function importError(key, params = {}) {
  return { i18nKey: key, i18nParams: params };
}

const MAX_ZIP_ENTRIES = 20000;
const MAX_ZIP_BYTES = 1024 * 1024 * 1024;

export function isUnsafePath(name) {
  return (
    name.startsWith('/') ||
    name.includes('\\') ||
    name.split('/').some((segment) => segment === '..')
  );
}

function sanitizeName(name) {
  const cleaned = name.replace(/[/\\\u0000-\u001f]/g, '_').trim();
  return cleaned || 'imported';
}

// Same acceptance rules as the Android skin importer, minus the platform file handling.
export function skinRelativePath(name) {
  if (name.includes('\\') || name.startsWith('/')) return null;
  const parts = name.split('/').filter((part) => part.length > 0);
  if (parts.length === 0 || parts.some((part) => part === '..' || part === '.')) return null;
  const file = parts[parts.length - 1];
  const parent = parts[parts.length - 2];
  const anim = parts.lastIndexOf('anim');
  if (anim >= 0) {
    const tail = parts.slice(anim);
    const accepted = tail.length === 2
      ? file.endsWith('.anim.json')
      : tail.length === 4 && tail[1] === 'textures' && file.endsWith('.png');
    return accepted ? tail.join('/') : null;
  }
  if (file === 'atlas.png' || file === 'atlas.json' || file === 'assets-manifest.json') return file;
  if (parent === 'ui' && file.endsWith('.png')) return `ui/${file}`;
  return null;
}

// Same tail normalization as the Android sound-pack importer.
export function sfxRelativePath(name) {
  const normalized = name.replaceAll('\\', '/').replace(/^\/+/, '');
  if (normalized.split('/').includes('..')) return null;
  let tail = null;
  if (normalized.startsWith('hit/') || normalized.startsWith('ui/')) tail = normalized;
  else if (normalized.includes('/hit/')) tail = `hit/${normalized.split('/hit/').pop()}`;
  else if (normalized.includes('/ui/')) tail = `ui/${normalized.split('/ui/').pop()}`;
  if (tail === null || tail.endsWith('/') || tail.includes('..')) return null;
  return tail;
}

async function streamToBlob(stream, expected, name) {
  const reader = stream.getReader();
  const chunks = [];
  let actual = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    actual += value.byteLength;
    if (actual > expected) {
      await reader.cancel();
      throw localizedError('import_error.size_mismatch', { name, actual, expected });
    }
    chunks.push(value);
  }
  return new Blob(chunks);
}

function findEndOfCentralDirectory(view, bytes) {
  const min = Math.max(0, bytes.byteLength - 65557);
  for (let i = bytes.byteLength - 22; i >= min; i -= 1) {
    if (view.getUint32(i, true) === 0x06054b50) return i;
  }
  throw localizedError('import_error.not_zip');
}

function zip64Value(extra, wanted) {
  // Extra fields: sequence of (id u16, size u16, data). ZIP64 (0x0001) stores, in order,
  // whichever of uncompressed size / compressed size / local offset / disk are.
  let offset = 0;
  while (offset + 4 <= extra.byteLength) {
    const id = extra.getUint16(offset, true);
    const size = extra.getUint16(offset + 2, true);
    if (id === 0x0001) {
      let cursor = offset + 4;
      const values = [];
      while (cursor + 8 <= offset + 4 + size) {
        values.push(Number(extra.getBigUint64(cursor, true)));
        cursor += 8;
      }
      return values[wanted] ?? null;
    }
    offset += 4 + size;
  }
  return null;
}

// Minimal ZIP reader: central-directory driven, stored + deflate entries.
export async function parseZip(blob) {
  const buffer = await blob.arrayBuffer();
  const bytes = new Uint8Array(buffer);
  const view = new DataView(buffer);
  const eocd = findEndOfCentralDirectory(view, bytes);
  const count = view.getUint16(eocd + 10, true);
  let cdSize = view.getUint32(eocd + 12, true);
  let cdOffset = view.getUint32(eocd + 16, true);
  if (count >= 0xffff || cdSize === 0xffffffff || cdOffset === 0xffffffff) {
    // ZIP64 end of central directory locator sits just before the EOCD.
    const locator = eocd - 20;
    if (locator < 0 || view.getUint32(locator, true) !== 0x07064b50) {
      throw localizedError('import_error.zip64_locator');
    }
    const zip64Eocd = Number(view.getBigUint64(locator + 8, true));
    cdSize = Number(view.getBigUint64(zip64Eocd + 32, true));
    cdOffset = Number(view.getBigUint64(zip64Eocd + 48, true));
  }
  if (count > MAX_ZIP_ENTRIES) throw localizedError('import_error.too_many_entries', { count });

  const entries = [];
  let total = 0;
  let cursor = cdOffset;
  const decoder = new TextDecoder();
  for (let n = 0; n < count; n += 1) {
    if (view.getUint32(cursor, true) !== 0x02014b50) throw localizedError('import_error.corrupt_central_directory');
    const method = view.getUint16(cursor + 10, true);
    let compressed = view.getUint32(cursor + 20, true);
    let uncompressed = view.getUint32(cursor + 24, true);
    const nameLen = view.getUint16(cursor + 28, true);
    const extraLen = view.getUint16(cursor + 30, true);
    const commentLen = view.getUint16(cursor + 32, true);
    let localOffset = view.getUint32(cursor + 42, true);
    const nameBytes = bytes.subarray(cursor + 46, cursor + 46 + nameLen);
    const name = decoder.decode(nameBytes);
    const extra = new DataView(buffer, cursor + 46 + nameLen, extraLen);
    const which = [];
    if (uncompressed === 0xffffffff) which.push(0);
    if (compressed === 0xffffffff) which.push(1);
    if (localOffset === 0xffffffff) which.push(2);
    if (which.length > 0) {
      for (const index of which) {
        const value = zip64Value(extra, index);
        if (value === null) throw localizedError('import_error.corrupt_zip64_extra');
        if (index === 0) uncompressed = value;
        else if (index === 1) compressed = value;
        else localOffset = value;
      }
    }
    cursor += 46 + nameLen + extraLen + commentLen;
    if (name.endsWith('/')) continue;
    total += uncompressed;
    if (total > MAX_ZIP_BYTES) throw localizedError('import_error.size_limit');
    if (view.getUint32(localOffset, true) !== 0x04034b50) {
      throw localizedError('import_error.corrupt_local_header', { name });
    }
    const localNameLen = view.getUint16(localOffset + 26, true);
    const localExtraLen = view.getUint16(localOffset + 28, true);
    const dataStart = localOffset + 30 + localNameLen + localExtraLen;
    const data = bytes.subarray(dataStart, dataStart + compressed);
    let fileBlob;
    if (method === 0) {
      fileBlob = new Blob([data.slice()]);
    } else if (method === 8) {
      if (typeof DecompressionStream === 'undefined') {
        throw localizedError('import_error.deflate_unsupported');
      }
      const stream = new Blob([data.slice()]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
      fileBlob = await streamToBlob(stream, uncompressed, name);
    } else {
      throw localizedError('import_error.unsupported_compression', { method, name });
    }
    if (fileBlob.size !== uncompressed) {
      throw localizedError('import_error.size_mismatch', {
        name,
        actual: fileBlob.size,
        expected: uncompressed,
      });
    }
    entries.push({ path: name, blob: fileBlob });
  }
  return entries;
}

function isZipFile(file) {
  return /\.zip$/i.test(file.name ?? '') || file.type === 'application/zip' || file.type === 'application/x-zip-compressed';
}

export function entriesFromFiles(files) {
  return [...(files ?? [])].map((file) => ({ path: file.webkitRelativePath || file.name, blob: file }));
}

async function walkEntry(entry, prefix, out) {
  if (entry.isFile) {
    const file = await new Promise((resolve, reject) => entry.file(resolve, reject));
    out.push({ path: prefix + entry.name, blob: file });
    return;
  }
  if (!entry.isDirectory) return;
  const reader = entry.createReader();
  for (;;) {
    const children = await new Promise((resolve, reject) => reader.readEntries(resolve, reject));
    if (children.length === 0) break;
    for (const child of children) await walkEntry(child, `${prefix + entry.name}/`, out);
  }
}

export async function entriesFromDrop(dataTransfer) {
  const items = [...(dataTransfer?.items ?? [])];
  const entries = items.filter((item) => typeof item.webkitGetAsEntry === 'function');
  if (entries.length > 0) {
    const out = [];
    for (const item of entries) {
      const entry = item.webkitGetAsEntry();
      if (entry) await walkEntry(entry, '', out);
    }
    if (out.length > 0) return out;
  }
  return entriesFromFiles(dataTransfer?.files ?? []);
}

async function packageFromManifest(root, manifest, filesByName, errors) {
  const label = root === '' ? 'imported' : sanitizeName(root.split('/').pop());
  const labelParam = label === 'imported' ? importError('import.root_fallback') : label;
  const charts = manifest?.charts;
  if (!manifest || typeof manifest !== 'object' || !charts || typeof charts !== 'object' || Object.keys(charts).length === 0) {
    errors.push(importError('import_error.missing_charts', { label: labelParam }));
    return null;
  }
  for (const [diff, fileName] of Object.entries(charts)) {
    if (typeof fileName !== 'string' || fileName.includes('/') || fileName.includes('..') || !filesByName.has(fileName)) {
      errors.push(importError('import_error.chart_missing', { label: labelParam, diff, file: fileName }));
      return null;
    }
  }
  const clean = { ...manifest };
  for (const field of ['audio', 'cover']) {
    const value = clean[field];
    if (typeof value === 'string' && (value.includes('/') || value.includes('..') || !filesByName.has(value))) {
      delete clean[field];
    }
  }
  const id = typeof clean.id === 'string' && clean.id.trim() !== '' ? clean.id : label;
  return {
    key: `${id}|${label}`,
    manifest: clean,
    files: filesByName,
  };
}

// Keep wrapped packs and separate ZIPs isolated even if they contain the same paths.
// A manifest owns its subtree; v1 files infer their root from the legacy tail rules.
function collectSkins(entries, errors) {
  const roots = new Set(entries.filter(e => /(^|\/)skin\.json$/.test(e.path))
    .map(e => `${e.archive ?? ''}:${e.path.slice(0, -9)}`));
  const packs = new Map();
  const rejected = new Set();
  const remaining = [];
  for (const entry of entries) {
    const { path, blob } = entry;
    const scope = `${entry.archive ?? ''}:`;
    let prefix = path.slice(0, path.lastIndexOf('/') + 1);
    while (prefix && !roots.has(scope + prefix)) {
      prefix = prefix.slice(0, prefix.lastIndexOf('/', prefix.length - 2) + 1);
    }
    const v2 = roots.has(scope + prefix);
    const rel = v2 ? path.slice(prefix.length) : skinRelativePath(path);
    if (!rel) {
      remaining.push(entry);
      continue;
    }
    if (v2 && !/\.(json|png|webp|wav|ogg|ttf|otf)$/i.test(rel)) continue;
    const key = scope + path.slice(0, -rel.length);
    const files = packs.get(key) ?? new Map();
    if (files.has(rel) || rel.split('/').some(part => !part || part === '.') || /[\x00-\x1f]/.test(rel)) {
      errors.push(importError('import_error.unsafe_path', { path }));
      rejected.add(key);
      continue;
    }
    files.set(rel, blob);
    packs.set(key, files);
  }
  for (const key of rejected) packs.delete(key);
  return { skinPacks: [...packs.values()], remaining };
}

// Classify loose files / folder trees / ZIP contents into packages, skin and sfx.
export async function classifyEntries(entries) {
  const errors = [];
  const usable = [];
  for (const entry of entries ?? []) {
    if (entry?.archive == null && entry?.blob && /^[^/\\]+\.zip$/i.test(entry.path)) {
      try {
        const archive = usable.length;
        for (const item of await parseZip(entry.blob)) {
          if (isUnsafePath(item.path)) errors.push(importError('import_error.unsafe_path', { path: item.path }));
          else usable.push({ ...item, archive });
        }
      } catch (error) {
        errors.push(importError('import_error.zip_file', { file: entry.path, reason: errorDescriptor(error) }));
      }
      continue;
    }
    if (!entry?.path || !entry.blob) continue;
    if (isUnsafePath(entry.path)) {
      errors.push(importError('import_error.unsafe_path', { path: entry.path }));
      continue;
    }
    usable.push(entry);
  }

  const roots = new Map(); // root -> Map(fileName -> blob)
  // Android shares a root preset.json plus optional skins/<id>/ trees. Preserve the
  // directory id for embedded v1 packs, which have no skin.json of their own.
  const bundles = new Map();
  for (const { path, archive, blob } of usable) {
    if (path !== 'preset.json') continue;
    if (bundles.has(archive)) throw localizedError('import_error.unsafe_path', { path });
    bundles.set(archive, { profile: new Map([['preset.json', blob]]), packs: new Map() });
  }
  const ordinary = [];
  for (const entry of usable) {
    const bundle = bundles.get(entry.archive);
    if (!bundle) { ordinary.push(entry); continue; }
    if (entry.path === 'preset.json') continue;
    const match = /^skins\/([^/]+)\/(.+)$/.exec(entry.path);
    if (!match) continue;
    const [, id, path] = match;
    const files = bundle.packs.get(id) ?? new Map();
    if (files.has(path)) throw localizedError('import_error.unsafe_path', { path });
    files.set(path, entry.blob);
    bundle.packs.set(id, files);
  }
  const { skinPacks, remaining } = collectSkins(ordinary, errors);
  const embeddedIds = new Map();
  for (const { profile, packs } of bundles.values()) {
    skinPacks.unshift(profile);
    for (const [id, files] of packs) {
      embeddedIds.set(files, id);
      skinPacks.push(files);
    }
  }
  const sfx = new Map();
  for (const entry of remaining) {
    const sfxRel = sfxRelativePath(entry.path);
    if (sfxRel) sfx.set(sfxRel, entry.blob);
    const slash = entry.path.lastIndexOf('/');
    const fileName = slash >= 0 ? entry.path.slice(slash + 1) : entry.path;
    const root = slash >= 0 ? entry.path.slice(0, slash) : '';
    const bucket = roots.get(root) ?? new Map();
    bucket.set(fileName, entry.blob);
    roots.set(root, bucket);
  }

  const packages = [];
  for (const [root, filesByName] of roots) {
    const manifestBlob = filesByName.get('song.json');
    if (!manifestBlob) continue;
    let manifest;
    try {
      manifest = JSON.parse(await manifestBlob.text());
    } catch {
      errors.push(importError('import_error.invalid_manifest', { root: root || importError('import.root_fallback') }));
      continue;
    }
    const pkg = await packageFromManifest(root, manifest, filesByName, errors);
    if (pkg) packages.push(pkg);
  }
  return { packages, skinPacks, embeddedIds, skin: skinPacks.length === 1 ? skinPacks[0] : new Map(), sfx, errors };
}

export async function importFromFiles(files) {
  const entries = [];
  const errors = [];
  for (const file of files ?? []) {
    if (isZipFile(file)) {
      try {
        const archive = entries.length;
        for (const entry of await parseZip(file)) entries.push({ ...entry, archive });
      } catch (error) {
        errors.push(importError('import_error.zip_file', { file: file.name, reason: errorDescriptor(error) }));
      }
    } else {
      entries.push({ path: file.webkitRelativePath || file.name, blob: file });
    }
  }
  const classified = await classifyEntries(entries);
  return { ...classified, errors: [...errors, ...classified.errors] };
}
