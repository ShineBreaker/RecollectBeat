// DOM view for the viewer audio settings.
//
// AudioEngine owns decoded resources and playback sources. This module owns the settings controls
// and translates their values into the engine contract, while page callbacks retain playback state
// and status handling.

const clamp = (value, lo, hi) => Math.min(hi, Math.max(lo, value));

export class AudioView {
  constructor({
    audio,
    catalog,
    controls,
    getPlayback,
    onSongAudioChange,
    onSfxChange,
    onAudioFile,
    onStatus,
    documentRef = globalThis.document,
  }) {
    this.audio = audio;
    this.catalog = catalog;
    this.controls = controls;
    this.getPlayback = getPlayback;
    this.onSongAudioChange = onSongAudioChange;
    this.onSfxChange = onSfxChange;
    this.onAudioFile = onAudioFile;
    this.onStatus = onStatus;
    this.document = documentRef;
  }

  bind() {
    this.controls.useSongAudio.addEventListener('change', () => {
      this.onSongAudioChange(this.controls.useSongAudio.checked);
    });
    this.controls.useSfx.addEventListener('change', () => {
      this.onSfxChange(this.controls.useSfx.checked);
    });
    this.controls.sfxSet.addEventListener('change', () => {
      this.loadSfxSet(this.controls.sfxSet.value);
    });
    this.controls.audioFile.addEventListener('change', () => {
      const file = this.controls.audioFile.files?.[0];
      if (file) this.onAudioFile(file);
    });
    this.controls.clearAudio.addEventListener('click', () => {
      this.audio.clear();
      this.controls.audioFile.value = '';
      this.onStatus('已移除音频，使用墙钟');
    });
    this.controls.audioOffset.addEventListener('change', () => {
      this.audio.setOffset((Number(this.controls.audioOffset.value) || 0) / 1000);
      const playback = this.getPlayback();
      if (!this.audio.hasBuffer()) return;
      if (playback.playing) this.audio.startAt(playback.time, playback.speed);
      else this.audio.stopSource();
    });
    this.controls.volume.addEventListener('input', () => {
      const value = Number(this.controls.volume.value) || 0;
      this.audio.setVolume(clamp(value / 100, 0, 1));
      this.controls.volumeValue.textContent = String(value);
    });
  }

  populateSfxSets() {
    const sets = Object.keys(this.catalog.sfxManifest?.sets || {});
    const select = this.controls.sfxSet;
    select.replaceChildren();
    for (const set of sets) {
      const option = this.document.createElement('option');
      option.value = set;
      option.textContent = set;
      select.appendChild(option);
    }
    if (sets.length === 0) {
      select.disabled = true;
      this.controls.useSfx.checked = false;
      this.controls.useSfx.disabled = true;
      this.controls.audioHint.textContent =
        '未导出打击音：先运行 scripts/export_library.py（需要 ffmpeg）。曲目音频仍会从曲包的 audio.ogg 加载。';
      this.onSfxChange(false);
      return;
    }
    select.disabled = false;
    this.controls.useSfx.disabled = false;
    if (!sets.includes(this.audio.sfxSetName())) {
      this.audio.setSfxSetName(sets.includes('default1') ? 'default1' : sets[0]);
    }
    select.value = this.audio.sfxSetName();
  }

  setSfxSet(name) {
    const set = String(name);
    this.controls.sfxSet.value = set;
    return this.loadSfxSet(set).then(() => this.audio.sfxCount());
  }

  loadSfxSet(set) {
    this.audio.clearSfx();
    return this.audio.loadSfxSet(set, this.catalog.sfxManifest?.sets?.[set]);
  }
}
