// Persistence for browser imports. Keep a session mirror when storage is denied or full.
const DB_NAME = 'recollectbeat-imports';
const DB_VERSION = 2;
const KEYS = { packages: 'key', skin: 'path', sfx: 'path', skins: 'id', selection: 'key', atlases: 'key' };

function requestToPromise(request) {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

function transactionToPromise(transaction) {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onabort = () => reject(transaction.error);
  });
}

function empty() {
  return { packages: new Map(), skin: new Map(), sfx: new Map(), skins: new Map(), active: null };
}

export class ImportStore {
  constructor({ indexedDBRef = globalThis.indexedDB } = {}) {
    this.indexedDB = indexedDBRef ?? null;
    this.memory = empty();
  }

  memorySnapshot() {
    return {
      packages: [...this.memory.packages.values()].map(pkg => ({ ...pkg, files: new Map(pkg.files) })),
      skin: new Map(this.memory.skin),
      sfx: new Map(this.memory.sfx),
      skins: new Map(this.memory.skins),
      active: this.memory.active,
    };
  }

  open() {
    if (!this.indexedDB) return Promise.resolve(null);
    this.dbPromise ??= new Promise((resolve) => {
      const request = this.indexedDB.open(DB_NAME, DB_VERSION);
      request.onupgradeneeded = () => {
        const db = request.result;
        for (const [name, keyPath] of Object.entries(KEYS)) {
          if (!db.objectStoreNames.contains(name)) db.createObjectStore(name, { keyPath });
        }
      };
      request.onsuccess = () => {
        const db = request.result;
        db.onversionchange = () => db.close();
        resolve(db);
      };
      request.onerror = request.onblocked = () => resolve(null);
    });
    return this.dbPromise;
  }

  async load() {
    try {
      const db = await this.open();
      if (!db) return this.memorySnapshot();
      const names = ['packages', 'skin', 'sfx', 'skins', 'selection'];
      const tx = db.transaction(names, 'readonly');
      const [packages, skin, sfx, skins, selection] = await Promise.all(names.map(name =>
        requestToPromise(tx.objectStore(name).getAll())));
      this.memory = {
        packages: new Map(packages.map(pkg => [pkg.key, { ...pkg, files: new Map(pkg.files) }])),
        skin: new Map(skin.map(row => [row.path, row.blob])),
        sfx: new Map(sfx.map(row => [row.path, row.blob])),
        skins: new Map(skins.map(pack => [pack.id, pack])),
        active: selection[0]?.active ?? null,
      };
    } catch { /* Retain the session mirror. */ }
    return this.memorySnapshot();
  }

  async save(result) {
    const rows = { packages: result.packages ?? [] };
    for (const pkg of rows.packages) this.memory.packages.set(pkg.key, pkg);
    for (const name of ['skin', 'sfx']) {
      rows[name] = [];
      for (const [path, blob] of result[name] ?? []) {
        this.memory[name].set(path, blob);
        rows[name].push({ path, blob });
      }
    }
    await this.write(rows);
  }

  // Commit a validated pack and the selection together. Keep the v1 source intact;
  // the presence of the migrated row makes the upgrade idempotent.
  async select(skins, active) {
    for (const pack of skins) this.memory.skins.set(pack.id, pack);
    this.memory.active = active;
    await this.write({ skins, selection: [{ key: 'current', active }] });
  }

  async write(rows) {
    try {
      const db = await this.open();
      if (!db) return;
      const tx = db.transaction(Object.keys(rows), 'readwrite');
      for (const [name, values] of Object.entries(rows)) {
        for (const value of values) tx.objectStore(name).put(value);
      }
      await transactionToPromise(tx);
    } catch (error) { console.warn('Import persistence unavailable', error); }
  }

  async atlas(key, asset) {
    if (!key) return null;
    try {
      const db = await this.open();
      if (!db) return null;
      const tx = db.transaction('atlases', 'readwrite');
      const store = tx.objectStore('atlases');
      const row = asset ?? await requestToPromise(store.get(key));
      if (!row) return null;
      store.put({ key, manifest: row.manifest, blob: row.blob, used: Date.now() });
      if (asset) {
        const all = await requestToPromise(store.getAll());
        for (const stale of all.sort((a, b) => b.used - a.used).slice(4)) store.delete(stale.key);
      }
      await transactionToPromise(tx);
      return row;
    } catch (error) { console.warn('Atlas cache unavailable', error); return null; }
  }

  async clear() {
    this.memory = empty();
    try {
      const db = await this.open();
      if (!db) return;
      const tx = db.transaction(Object.keys(KEYS), 'readwrite');
      for (const name of Object.keys(KEYS)) tx.objectStore(name).clear();
      await transactionToPromise(tx);
    } catch (error) { console.warn('Cannot clear persistent imports', error); }
  }
}
