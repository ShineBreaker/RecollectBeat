// One serialized activation queue for restores, imports, toggles, clearing and preset changes.
// A bad plan/PNG/layout cannot overwrite either the active pack or its last good DB row.
import { atlasRequest, bake, describePack, preparePreset, PresetCatalog, resolvePacks } from './skin-packs.mjs';
import { hudLayout } from './gameplay-hud.mjs';
import { t } from './i18n.mjs';

export class SkinSelector {
  constructor({ store, view, audio, hud, select, toggle, resolve, solve, Compiler, changed }) {
    Object.assign(this, { store, view, audio, hud, select, toggle, resolve, solve, Compiler, changed });
    this.builtinPacks = new Map();
    this.packs = new Map();
    this.tail = Promise.resolve();
    this.edge = 4096;
  }

  allPacks(packs = this.packs) {
    return new Map([...this.builtinPacks, ...packs]);
  }

  run(action) {
    const next = this.tail.then(async () => {
      this.select.disabled = this.toggle.disabled = true;
      try { return await action(); }
      finally {
        this.toggle.checked = Boolean(this.enabled);
        this.toggle.disabled = !this.view.hasArcade();
        this.select.disabled = !this.allPacks().size;
        this.select.value = this.enabled ? this.preset : '';
      }
    });
    this.tail = next.catch(() => {});
    return next;
  }

  presetLabel(pack, preset) {
    const ref = `${pack.id}#${preset.id}`;
    if (ref === 'builtin-bar#bar-notes') return t('skin.preset_builtin_bar');
    return preset.name === pack.name ? pack.name : `${pack.name} · ${preset.name}`;
  }

  refresh() {
    const items = [new Option(t('skin.badge_builtin_plain'), '')];
    for (const pack of this.catalog ?? []) {
      for (const preset of pack.presets) {
        items.push(new Option(this.presetLabel(pack, preset) || pack.id, `${pack.id}#${preset.id}`));
      }
    }
    this.select.replaceChildren(...items);
    this.select.value = this.enabled ? this.preset : '';
    this.hud.nodes = null;
  }

  async restore(snapshot) {
    await this.view.load();
    this.builtinPacks = new Map();
    const rawBuiltins = await this.view.catalog?.readBuiltinPacks?.();
    if (rawBuiltins) {
      for (const [id, files] of rawBuiltins) {
        try {
          const pack = await describePack(files, id);
          if (pack.id === id) this.builtinPacks.set(id, pack);
        } catch (error) {
          console.warn('Built-in skin pack skipped', id, error);
        }
      }
    }
    this.packs = new Map(
      [...(snapshot?.skins ?? new Map())].filter(([id]) => !this.builtinPacks.has(id)),
    );
    this.catalog = [];
    this.preset = '';
    this.config = null;
    this.cues = new Map();
    this.sync(this.view.hasArcade());
    const combined = this.allPacks();
    if (combined.size) {
      this.catalog = resolvePacks(combined, '', this.resolve).catalog;
    }
    this.refresh();
    if (snapshot?.skin?.size && !this.packs.size) {
      await this.add([snapshot.skin], 'legacy-imported');
      return;
    }
    const active = snapshot?.active;
    if (active?.preset && combined.size) {
      await this.apply(this.packs, active.preset, [], active.enabled);
    }
  }

  async add(groups, legacyId, embeddedIds = new Map()) {
    const additions = [];
    const packs = new Map(this.packs);
    for (const files of groups) {
      const expected = embeddedIds.get(files);
      const pack = await describePack(files, expected ?? legacyId);
      if (expected && pack.id !== expected) throw new Error('Pack id mismatch: ' + expected);
      if (this.builtinPacks.has(pack.id)) throw new Error(`Reserved built-in skin: ${pack.id}`);
      if (additions.some(p => p.id === pack.id)) throw new Error(`Duplicate skin: ${pack.id}`);
      additions.push(pack);
      packs.set(pack.id, pack);
    }
    const { catalog, warnings } = resolvePacks(this.allPacks(packs), '', this.resolve);
    for (const pack of additions) {
      if (!catalog.some(p => p.id === pack.id)) throw new Error(warnings.join('; ') || pack.id);
    }
    const pack = catalog.find(p => p.id === additions[0].id);
    await this.apply(packs, `${pack.id}#${pack.presets[0].id}`, additions);
  }

  async apply(packs, preset, additions = [], enabled = true) {
    if (!preset) return this.enable(false);
    const combined = this.allPacks(packs);
    const plan = resolvePacks(combined, preset, this.resolve);
    if (!plan.catalog.some(pack => pack.presets.some(p => `${pack.id}#${p.id}` === preset))) {
      throw new Error(plan.warnings.join('; ') || preset);
    }
    const config = await preparePreset(combined, plan);
    if (config.layout) {
      for (const [w, h, dual] of [[360, 640, false], [640, 360, false], [640, 360, true]]) {
        hudLayout(config.layout, w, h, this.solve, dual);
      }
    }
    const asset = await bake(atlasRequest(combined, plan, this.edge), this.Compiler, this.store);
    const cues = await this.audio.decodeCues(config.audio);
    await this.view.install(asset, new PresetCatalog(combined, plan));
    this.packs = packs;
    this.catalog = plan.catalog;
    this.preset = preset;
    this.config = config;
    this.cues = cues;
    if (!enabled) this.view.select(false);
    this.sync(enabled);
    this.refresh();
    await this.store.select(additions, { preset, enabled });
    if (plan.warnings.length) console.warn('Skin warnings', plan.warnings);
  }

  async enable(enabled) {
    this.view.select(enabled);
    this.sync(enabled);
    if (this.preset) await this.store.select([], { preset: this.preset, enabled });
  }

  sync(enabled) {
    this.enabled = enabled;
    this.toggle.checked = enabled;
    const cache = this.view.cache;
    const atlases = enabled ? [cache.arcade, cache.builtin] : [cache.builtin];
    this.hud.configure(enabled ? this.config ?? {} : {}, atlases.filter(Boolean), enabled ? this.view.getViewer().gauges : undefined);
    this.audio.skinCues = enabled ? this.cues : new Map();
    this.changed();
  }
}
