// Pure local-file input classification for the viewer.
//
// The page owns File.text/arrayBuffer and the resulting load operations. This module owns the
// accepted audio extensions and the drag payload selection so picker and drop paths agree.

const AUDIO_EXTENSIONS = /\.(wav|ogg|mp3|flac|m4a|aac)$/i;

export function hasFilePayload(event) {
  return [...(event.dataTransfer?.types ?? [])].includes('Files');
}

export function isAudioFile(file) {
  return Boolean(file) && (file.type?.startsWith('audio/') || AUDIO_EXTENSIONS.test(file.name));
}

export function droppedFiles(files) {
  const entries = [...(files ?? [])];
  return {
    audio: entries.find(isAudioFile) ?? null,
    chart: entries.find((file) => file.name.toLowerCase().endsWith('.json')) ?? null,
  };
}
