// Pure keyboard shortcut mapping for the viewer page.
//
// The page decides what each action can do with its current playback state. This module owns key
// names, input-field filtering and the stable shortcut payloads.

const EDITABLE_TAGS = new Set(['INPUT', 'SELECT', 'TEXTAREA']);
const DIFFICULTIES = ['b', 'm', 'h', 'w'];

export function keyboardShortcut(event, { settingsOpen = false, hasBrowse = false } = {}) {
  if (event.key === 'Escape') return { type: 'close-settings', preventDefault: false };
  if (EDITABLE_TAGS.has(event.target?.tagName)) return null;

  if (event.code === 'Space') return { type: 'toggle-play', preventDefault: true };
  if (event.key === 'ArrowLeft') {
    return { type: 'seek', delta: event.shiftKey ? -1 / 60 : -2, preventDefault: true };
  }
  if (event.key === 'ArrowRight') {
    return { type: 'seek', delta: event.shiftKey ? 1 / 60 : 2, preventDefault: true };
  }
  if (event.key === 'ArrowUp') return { type: 'seek', delta: -10, preventDefault: true };
  if (event.key === 'ArrowDown') return { type: 'seek', delta: 10, preventDefault: true };
  if (event.key === 'Home') return { type: 'seek-home', preventDefault: true };
  if (event.key === 'Enter') {
    return !settingsOpen && hasBrowse ? { type: 'decide', preventDefault: true } : null;
  }

  switch (String(event.key ?? '').toLowerCase()) {
    case 'r':
      return { type: 'seek-home', preventDefault: false };
    case 'a':
      return { type: 'cycle-loop', preventDefault: false };
    case 'c':
      return { type: 'toggle-settings', preventDefault: false };
    case 'l':
      return { type: 'toggle-library', preventDefault: false };
    case 'o':
      return { type: 'toggle-opponent', preventDefault: false };
    case 'h':
      return { type: 'cycle-hi-speed', direction: event.shiftKey ? -1 : 1, preventDefault: false };
    default:
      break;
  }

  const difficultyIndex = Number(event.key) - 1;
  if (difficultyIndex >= 0 && difficultyIndex < DIFFICULTIES.length) {
    return {
      type: 'select-difficulty',
      diff: DIFFICULTIES[difficultyIndex],
      preventDefault: false,
    };
  }
  return null;
}
