// DOM view for local chart/audio inputs and external resource imports.
//
// files.mjs owns single-file classification; importer.mjs owns package/skin/sfx
// classification for ZIP and folder drops. This module owns picker/drop event wiring
// and the drag overlay, while page callbacks decide how each selection is applied.

import { entriesFromDrop } from './importer.mjs';
import { droppedFiles, hasFilePayload } from './files.mjs';

export class FileInputView {
  constructor({ controls, onChartFile, onAudioFile, onImportFiles, windowRef = globalThis.window }) {
    this.controls = controls;
    this.onChartFile = onChartFile;
    this.onAudioFile = onAudioFile;
    this.onImportFiles = onImportFiles ?? null;
    this.window = windowRef;
    this.dragDepth = 0;
  }

  bind() {
    this.controls.openChart.addEventListener('click', () => this.openChart());
    this.controls.chartFile.addEventListener('change', () => {
      const file = this.controls.chartFile.files?.[0];
      if (file) this.onChartFile(file);
    });
    this.controls.openImport?.addEventListener('click', () => this.controls.importZip?.click());
    this.controls.importZip?.addEventListener('change', () => {
      const files = [...(this.controls.importZip.files ?? [])];
      this.controls.importZip.value = '';
      if (files.length > 0) this.onImportFiles?.({ files });
    });
    this.controls.openImportDir?.addEventListener('click', () => this.controls.importDir?.click());
    this.controls.importDir?.addEventListener('change', () => {
      const files = [...(this.controls.importDir.files ?? [])];
      this.controls.importDir.value = '';
      if (files.length > 0) this.onImportFiles?.({ files });
    });
    this.window.addEventListener('dragenter', (event) => {
      if (!hasFilePayload(event)) return;
      event.preventDefault();
      this.dragDepth += 1;
      this.controls.dragOverlay.classList.remove('hidden');
    });
    this.window.addEventListener('dragover', (event) => {
      if (hasFilePayload(event)) event.preventDefault();
    });
    this.window.addEventListener('dragleave', () => {
      this.dragDepth -= 1;
      if (this.dragDepth <= 0) {
        this.dragDepth = 0;
        this.controls.dragOverlay.classList.add('hidden');
      }
    });
    this.window.addEventListener('drop', async (event) => {
      event.preventDefault();
      this.dragDepth = 0;
      this.controls.dragOverlay.classList.add('hidden');
      if (this.onImportFiles) {
        const entries = await entriesFromDrop(event.dataTransfer);
        const looksImported = entries.some((entry) => /\.zip$/i.test(entry.path))
          || entries.some(entry => ['skin.json', 'atlas.json'].includes(entry.path))
          || entries.length > 2
          || entries.some((entry) => entry.path.includes('/'));
        if (looksImported && entries.length > 0) {
          this.onImportFiles({ entries });
          return;
        }
      }
      const { audio, chart } = droppedFiles(event.dataTransfer?.files);
      if (audio) this.onAudioFile(audio);
      if (chart) this.onChartFile(chart);
    });
  }

  openChart() {
    this.controls.chartFile.click();
  }
}
