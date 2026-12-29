import init, { SkinCompiler } from './pkg/rbviewer.js';
import { ImportStore } from './import-store.mjs';
import { compile } from './skin-packs.mjs';

self.onmessage = async ({ data }) => {
  try {
    await init();
    self.postMessage(await compile(data, SkinCompiler, new ImportStore()));
  } catch (error) { self.postMessage({ error: String(error) }); }
};
