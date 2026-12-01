// DOM view for the viewer's drawer and settings layout.
//
// This module owns body classes, settings overlay state, drawer controls and transport height
// measurement. Playback and library code only call the stable actions exposed here.

export class LayoutView {
  constructor({ controls, documentRef = globalThis.document }) {
    this.controls = controls;
    this.document = documentRef;
    this.settingsOpen = false;
    this.libraryCollapsed = false;
    this.transportCollapsed = false;
  }

  bind() {
    this.controls.settingsToggle.addEventListener('click', () => {
      this.setSettingsOpen(!this.settingsOpen);
    });
    this.controls.settingsClose.addEventListener('click', () => this.setSettingsOpen(false));
    this.controls.settingsOverlay.addEventListener('pointerdown', (event) => {
      if (event.target === this.controls.settingsOverlay) this.setSettingsOpen(false);
    });
    this.controls.libraryToggle.addEventListener('click', () => this.toggleLibrary());
    this.controls.libraryClose.addEventListener('click', () => this.setLibraryCollapsed(true));
    this.controls.libraryTab.addEventListener('click', () => this.setLibraryCollapsed(false));
    this.controls.transportClose.addEventListener('click', () => this.setTransportCollapsed(true));
    this.controls.transportTab.addEventListener('click', () => this.setTransportCollapsed(false));
  }

  isSettingsOpen() {
    return this.settingsOpen;
  }

  setSettingsOpen(open) {
    this.settingsOpen = Boolean(open);
    this.controls.settingsOverlay.classList.toggle('hidden', !this.settingsOpen);
    this.controls.settingsToggle.setAttribute('aria-expanded', String(this.settingsOpen));
  }

  setLibraryCollapsed(collapsed) {
    this.libraryCollapsed = Boolean(collapsed);
    this.document.body.classList.toggle('library-collapsed', this.libraryCollapsed);
    this.controls.libraryToggle.textContent = this.libraryCollapsed ? '›' : '‹';
  }

  toggleLibrary() {
    this.setLibraryCollapsed(!this.libraryCollapsed);
  }

  setTransportCollapsed(collapsed) {
    this.transportCollapsed = Boolean(collapsed);
    this.document.body.classList.toggle('transport-collapsed', this.transportCollapsed);
    this.measure();
  }

  measure() {
    const push = this.transportCollapsed ? 0 : this.controls.transport.offsetHeight;
    this.document.documentElement.style.setProperty('--tp-push', push + 'px');
  }
}
