import assert from 'node:assert/strict';
import { droppedFiles, hasFilePayload, isAudioFile } from '../www/files.mjs';

const audio = { name: 'take.WAV', type: '' };
const chart = { name: 'notes.json', type: 'application/json' };
const text = { name: 'readme.txt', type: 'text/plain' };

assert.equal(isAudioFile(audio), true);
assert.equal(isAudioFile({ name: 'sound.bin', type: 'audio/ogg' }), true);
assert.equal(isAudioFile(text), false);
assert.deepEqual(droppedFiles([text, chart, audio]), { audio, chart });
assert.deepEqual(droppedFiles([]), { audio: null, chart: null });
assert.equal(hasFilePayload({ dataTransfer: { types: ['text/plain', 'Files'] } }), true);
assert.equal(hasFilePayload({ dataTransfer: { types: ['text/plain'] } }), false);

console.log('viewer file input tests passed');
