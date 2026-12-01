// DOM view for local chart and audio file inputs.
//
// files.mjs owns file classification. This module owns picker/drop event wiring and the drag
// overlay, while page callbacks decide how each selected file enters playback state.

import { droppedFiles, hasFilePayload } from './files.mjs';

export class FileInputView {
  constructor({ controls, onChartFile, onAudioFile, windowRef = globalThis.window }) {
    this.controls = controls;
    this.onChartFile = onChartFile;
    this.onAudioFile = onAudioFile;
    this.window = windowRef;
    this.dragDepth = 0;
  }

  bind() {
    this.controls.openChart.addEventListener('click', () => this.openChart());
    this.controls.chartFile.addEventListener('change', () => {
      const file = this.controls.chartFile.files?.[0];
      if (file) this.onChartFile(file);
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
    this.window.addEventListener('drop', (event) => {
      event.preventDefault();
      this.dragDepth = 0;
      this.controls.dragOverlay.classList.add('hidden');
      const { audio, chart } = droppedFiles(event.dataTransfer?.files);
      if (audio) this.onAudioFile(audio);
      if (chart) this.onChartFile(chart);
    });
  }

  openChart() {
    this.controls.chartFile.click();
  }
}
