use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::nightcore::NightcoreTrack;
use crate::tempo::stretch_interleaved;
use crate::{Pcm, PitchMode, TempoMap};

const MAX_SFX_VOICES: usize = 64;
const MAX_CONVERTED_SFX: usize = 32;
type ConvertedSfx = (Arc<Pcm>, Arc<Vec<f32>>);

#[derive(Default)]
struct ConvertedSfxCache {
    entries: HashMap<usize, ConvertedSfx>,
    order: VecDeque<usize>,
}

impl ConvertedSfxCache {
    fn get(&mut self, key: usize, sfx: &Arc<Pcm>) -> Option<Arc<Vec<f32>>> {
        let (pcm, samples) = self.entries.get(&key)?;
        if !Arc::ptr_eq(pcm, sfx) {
            return None;
        }
        let samples = Arc::clone(samples);
        self.touch(key);
        Some(samples)
    }

    fn insert(&mut self, key: usize, sfx: Arc<Pcm>, samples: Arc<Vec<f32>>) {
        if !self.entries.contains_key(&key) && self.entries.len() >= MAX_CONVERTED_SFX {
            while let Some(oldest) = self.order.pop_front() {
                if self.entries.remove(&oldest).is_some() {
                    break;
                }
            }
        }
        self.entries.insert(key, (sfx, samples));
        self.touch(key);
    }

    fn touch(&mut self, key: usize) {
        if let Some(position) = self.order.iter().position(|&entry| entry == key) {
            self.order.remove(position);
        }
        self.order.push_back(key);
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

const POSITION_BITS: u32 = 32;
const POSITION_MASK: u64 = (1u64 << POSITION_BITS) - 1;
const GENERATION_MASK: u64 = (1u64 << (63 - POSITION_BITS)) - 1;
const PLAYING_BIT: u64 = 1u64 << 63;

fn generation_bits(generation: u64) -> u64 {
    (generation & GENERATION_MASK) << POSITION_BITS
}

fn transport_playing(state: u64) -> bool {
    state & PLAYING_BIT != 0
}

fn transport_generation(state: u64) -> u64 {
    (state >> POSITION_BITS) & GENERATION_MASK
}

fn transport_position(state: u64) -> u64 {
    state & POSITION_MASK
}

/// The transport snapshot one [`Mixer::render`] block was rendered from.
pub struct RenderReport {
    pub generation: u64,
    pub playing: bool,
    pub start_frame: u64,
}

/// Fixed-format mixer shared by the UI thread and the cpal callback.
///
/// The callback snapshots the small transport state, clones the current song handle briefly, and
/// mixes from fixed-format buffers prepared by [`Mixer::set_song`] and [`Mixer::trigger`]. It
/// performs no heap allocation.
pub struct Mixer {
    pub(crate) rate: u32,
    pub(crate) channels: u16,
    /// Independent song gain applied only to the song sample in the callback.
    song_gain: AtomicU32,
    /// Playing flag, generation and position packed into one atomic so the audio callback
    /// snapshots and commits a block without taking a mutex.
    transport: AtomicU64,
    song: Mutex<Option<Arc<Song>>>,
    nightcore: Mutex<Option<Arc<NightcoreTrack>>>,
    sfx: Mutex<SfxQueue>,
    converted_sfx: Mutex<ConvertedSfxCache>,
}

struct Song {
    samples: SongSamples,
    frames: usize,
    channels: u16,
    lead_frames: u64,
    playback: SongPlayback,
}

#[derive(Clone, Copy)]
enum SongPlayback {
    Direct,
    FollowRate { tempo: TempoMap, lead_s: f64 },
}

enum SongSamples {
    Shared(Arc<Pcm>),
    Converted(Vec<f32>),
}

impl Song {
    fn new_with_tempo(
        pcm: Arc<Pcm>,
        rate: u32,
        channels: u16,
        lead_s: f64,
        tempo: TempoMap,
        pitch: PitchMode,
    ) -> Option<Self> {
        if pcm.rate == 0 || pcm.channels == 0 {
            return None;
        }

        let out_channels = usize::from(channels);
        let (samples, frames) = if pcm.rate == rate && pcm.channels == channels {
            let frames = pcm.samples.len() / out_channels;
            (SongSamples::Shared(pcm), frames)
        } else {
            let converted = convert_pcm(&pcm, rate, channels);
            let frames = converted.len() / out_channels;
            (SongSamples::Converted(converted), frames)
        };

        if tempo.is_identity() {
            return Some(Self {
                samples,
                frames,
                channels,
                lead_frames: seconds_to_frames(lead_s, rate),
                playback: SongPlayback::Direct,
            });
        }

        let lead_s = if lead_s.is_finite() && lead_s > 0.0 {
            lead_s
        } else {
            0.0
        };
        let lead_real_s = tempo.real_time_from(-lead_s, 0.0);

        match pitch {
            PitchMode::Preserve => {
                let source = match &samples {
                    SongSamples::Shared(pcm) => &pcm.samples[..frames * out_channels],
                    SongSamples::Converted(samples) => &samples[..],
                };
                let stretched = stretch_interleaved(source, out_channels, rate, tempo);
                let stretched_frames = stretched.len() / out_channels;
                Some(Self {
                    samples: SongSamples::Converted(stretched),
                    frames: stretched_frames,
                    channels,
                    lead_frames: seconds_to_frames(lead_real_s, rate),
                    playback: SongPlayback::Direct,
                })
            }
            PitchMode::FollowRate => Some(Self {
                samples,
                frames,
                channels,
                lead_frames: seconds_to_frames(lead_real_s, rate),
                playback: SongPlayback::FollowRate { tempo, lead_s },
            }),
        }
    }

    fn start_frame(&self, rate: u32) -> u64 {
        // FollowRate renders by inverting the tempo map rather than by testing lead_frames.
        // At a fractional lead, rounding down can still put that frame before chart zero.
        if let SongPlayback::FollowRate { tempo, lead_s } = self.playback {
            let real_s = self.lead_frames as f64 / f64::from(rate);
            if tempo.chart_at_real_from(-lead_s, real_s) < 0.0 {
                return self.lead_frames.saturating_add(1);
            }
        }
        self.lead_frames
    }

    fn sample(&self, frame: usize, channel: usize) -> f32 {
        let channels = usize::from(self.channels);
        let index = frame * channels + channel;
        match &self.samples {
            SongSamples::Shared(pcm) => pcm.samples[index],
            SongSamples::Converted(samples) => samples[index],
        }
    }
}

fn hermite_sample(song: &Song, src_pos: f64, channel: usize) -> f32 {
    if song.frames == 0 || !src_pos.is_finite() || src_pos < 0.0 {
        return 0.0;
    }
    if src_pos >= song.frames as f64 {
        return 0.0;
    }
    if song.frames == 1 {
        return song.sample(0, channel);
    }
    if src_pos >= (song.frames - 1) as f64 {
        return song.sample(song.frames - 1, channel);
    }

    let index = src_pos.floor() as usize;
    let t = src_pos - index as f64;
    let before = index.saturating_sub(1);
    let next = (index + 1).min(song.frames - 1);
    let after = (index + 2).min(song.frames - 1);
    let p0 = f64::from(song.sample(before, channel));
    let p1 = f64::from(song.sample(index, channel));
    let p2 = f64::from(song.sample(next, channel));
    let p3 = f64::from(song.sample(after, channel));
    let a = -0.5 * p0 + 1.5 * p1 - 1.5 * p2 + 0.5 * p3;
    let b = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
    let c = -0.5 * p0 + 0.5 * p2;
    let value = ((a * t + b) * t + c) * t + p1;
    if value.is_finite() {
        value as f32
    } else {
        0.0
    }
}

struct SfxVoice {
    samples: Arc<Vec<f32>>,
    frames: usize,
    start_frame: u64,
    gain: f32,
    /// Keyed looping voices play until released (long-note keep sounds); one-shot voices
    /// have `loop_key` empty and end at their last frame.
    loop_key: String,
    release_after_loop: bool,
    release_frame: Option<u64>,
    release_end_frame: Option<u64>,
}

struct ScheduledVoice {
    voice: SfxVoice,
    sequence: u64,
}

impl PartialEq for ScheduledVoice {
    fn eq(&self, other: &Self) -> bool {
        self.sequence == other.sequence && self.voice.start_frame == other.voice.start_frame
    }
}

impl Eq for ScheduledVoice {}

impl PartialOrd for ScheduledVoice {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ScheduledVoice {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other
            .voice
            .start_frame
            .cmp(&self.voice.start_frame)
            .then_with(|| other.sequence.cmp(&self.sequence))
    }
}

struct SfxQueue {
    active: Vec<SfxVoice>,
    pending: BinaryHeap<ScheduledVoice>,
    next_sequence: u64,
}

impl SfxQueue {
    fn new() -> Self {
        Self {
            active: Vec::with_capacity(MAX_SFX_VOICES),
            pending: BinaryHeap::new(),
            next_sequence: 0,
        }
    }

    fn enqueue(&mut self, voice: SfxVoice) {
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.pending.push(ScheduledVoice { voice, sequence });
    }

    fn activate(&mut self, voice: SfxVoice) {
        if self.active.len() >= MAX_SFX_VOICES {
            let Some(oldest) = self
                .active
                .iter()
                .position(|active| active.loop_key.is_empty())
            else {
                return;
            };
            self.active.remove(oldest);
        }
        self.active.push(voice);
    }
}

impl Mixer {
    /// Create a mixer with a fixed output format.
    ///
    /// # Panics
    ///
    /// Panics if `rate` or `channels` is zero. These are invalid cpal configurations; callers
    /// should reject them before constructing a mixer.
    pub fn new(rate: u32, channels: u16) -> Self {
        assert!(rate > 0, "mixer output rate must be non-zero");
        assert!(channels > 0, "mixer output channels must be non-zero");
        Self {
            rate,
            channels,
            song_gain: AtomicU32::new(1.0_f32.to_bits()),
            transport: AtomicU64::new(0),
            song: Mutex::new(None),
            nightcore: Mutex::new(None),
            sfx: Mutex::new(SfxQueue::new()),
            converted_sfx: Mutex::new(ConvertedSfxCache::default()),
        }
    }

    fn reset_transport(&self) -> u64 {
        let mut current = self.transport.load(Ordering::Acquire);
        loop {
            let generation = transport_generation(current).wrapping_add(1) & GENERATION_MASK;
            let next = generation_bits(generation);
            match self.transport.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return generation,
                Err(actual) => current = actual,
            }
        }
    }

    /// Install a song that starts after `lead_s` seconds of silence at 1.0x tempo.
    ///
    /// The song is converted to the mixer's rate and channel count now, not in the audio callback.
    /// Installing a song stops playback, resets the position to zero and drops pending effects.
    /// Negative, NaN or infinite lead values are treated as zero.
    pub fn set_song(&self, pcm: Arc<Pcm>, lead_s: f64) {
        self.set_song_with_tempo(pcm, lead_s, TempoMap::identity(), PitchMode::Preserve);
    }

    /// Install a song with a tempo map and a pitch policy.
    ///
    /// Prepares format conversion and pitch-preserving stretching on the calling thread.
    /// `PitchMode::Preserve` stretches the song to the real-time length implied by `tempo` and
    /// plays it 1:1; `PitchMode::FollowRate` resamples the original samples in the callback,
    /// shifting pitch with the playback rate. Negative, NaN or infinite lead values are
    /// treated as zero.
    pub fn set_song_with_tempo(
        &self,
        pcm: Arc<Pcm>,
        lead_s: f64,
        tempo: TempoMap,
        pitch: PitchMode,
    ) {
        let song =
            Song::new_with_tempo(pcm, self.rate, self.channels, lead_s, tempo, pitch).map(Arc::new);
        self.reset_transport();
        if let Ok(mut slot) = self.song.lock() {
            *slot = song;
        }
        self.clear_sfx();
    }

    /// Install or clear the synthesized Nightcore drum accompaniment track.
    ///
    /// Beats are `(chart_s, voice_code)` pairs aligned with the song's `lead_s` and `tempo`.
    /// Mixed through `song_gain` so Muted silences both song and drum accompaniment together.
    pub fn set_nightcore_beats(&self, beats: &[(f64, u8)], lead_s: f64, tempo: TempoMap) {
        let track = NightcoreTrack::new(beats, self.rate, lead_s, tempo).map(Arc::new);
        if let Ok(mut slot) = self.nightcore.lock() {
            *slot = track;
        }
    }

    /// Drop the current song, reset the position and clear pending effects.
    pub fn clear_song(&self) {
        self.reset_transport();
        if let Ok(mut slot) = self.song.lock() {
            *slot = None;
        }
        if let Ok(mut slot) = self.nightcore.lock() {
            *slot = None;
        }
        self.clear_sfx();
    }

    pub fn play(&self) -> u64 {
        let mut current = self.transport.load(Ordering::Acquire);
        loop {
            let generation = transport_generation(current).wrapping_add(1) & GENERATION_MASK;
            let next = PLAYING_BIT | generation_bits(generation) | transport_position(current);
            match self.transport.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return generation,
                Err(actual) => current = actual,
            }
        }
    }

    pub fn pause(&self) {
        self.transport.fetch_and(!PLAYING_BIT, Ordering::AcqRel);
    }

    /// Stop playback and return to the start of the lead-in.
    pub fn stop(&self) {
        self.reset_transport();
        self.clear_sfx();
    }

    /// Queue a one-shot effect. It is mixed with the song until its samples run out.
    pub fn trigger(&self, sfx: Arc<Pcm>) {
        self.trigger_gain(sfx, 1.0);
    }

    /// Drop converted SFX buffers, for example after replacing the hit-sound bank.
    pub fn clear_sfx_cache(&self) {
        if let Ok(mut cache) = self.converted_sfx.lock() {
            cache.clear();
        }
    }

    /// Convert an effect to the mixer format before it is first triggered.
    ///
    /// Call during song loading or sound-bank installation so the first hit does not pay for
    /// resampling on the render thread. Returns false for an empty or invalid PCM buffer.
    pub fn preload_sfx(&self, sfx: Arc<Pcm>) -> bool {
        self.prepare_sfx(sfx).is_some()
    }

    /// Queue a one-shot effect with a linear gain applied at mix time.
    ///
    /// Negative, NaN or infinite gains are treated as silence. The gain is applied per-sample
    /// in the callback; a gain of zero still consumes a voice slot for simplicity — the effect
    /// is inaudible either way.
    ///
    /// A full table steals the oldest one-shot for the new effect: the voice triggered now is
    /// the one the player is listening for, while the arcade hit samples ring for more than a
    /// second and pile up in dense patterns. Keyed loops are never stolen; when they fill the
    /// whole table the new effect is dropped.
    pub fn trigger_gain(&self, sfx: Arc<Pcm>, gain: f32) {
        let start_frame = self.position_frames();
        self.schedule_gain_at(sfx, gain, start_frame);
    }

    /// Queue a one-shot at an output-stream frame. If that frame has passed, start at the next
    /// unrendered frame rather than dropping or partially playing the sample.
    pub fn schedule_gain_at(&self, sfx: Arc<Pcm>, gain: f32, start_frame: u64) {
        let Some(samples) = self.prepare_sfx(sfx) else {
            return;
        };
        self.enqueue_one_shot(samples, gain, start_frame);
    }

    /// Queue a cue after installing the song and before starting the transport. Both the
    /// tempo-adjusted lead and the converted voice length are in actual output frames.
    /// A cue longer than the available lead loses its head, never its aligned tail.
    pub fn schedule_start_cue(
        &self,
        sfx: Arc<Pcm>,
        gain: f32,
        end_at_song_start: bool,
        offset_ms: i32,
    ) {
        let Some(mut samples) = self.prepare_sfx(sfx) else {
            return;
        };
        let offset = (f64::from(offset_ms) * f64::from(self.rate) / 1000.0).round() as i64;
        let start = if end_at_song_start {
            let Some(lead) = self
                .song
                .lock()
                .ok()
                .and_then(|s| s.as_ref().map(|song| song.start_frame(self.rate)))
            else {
                return;
            };
            let end = lead.saturating_add_signed(offset);
            if end == 0 {
                return;
            }
            let channels = usize::from(self.channels);
            let frames = (samples.len() / channels) as u64;
            if frames > end {
                samples = Arc::new(samples[(frames - end) as usize * channels..].to_vec());
            }
            end.saturating_sub(frames)
        } else {
            offset.max(0) as u64
        };
        self.enqueue_one_shot(samples, gain, start);
    }

    fn enqueue_one_shot(&self, samples: Arc<Vec<f32>>, gain: f32, start_frame: u64) {
        let frames = samples.len() / usize::from(self.channels);
        if frames == 0 {
            return;
        }
        if let Ok(mut queue) = self.sfx.lock() {
            let start_frame = start_frame.max(self.position_frames());
            queue.enqueue(SfxVoice {
                samples,
                frames,
                start_frame,
                gain: if gain.is_finite() { gain.max(0.0) } else { 0.0 },
                loop_key: String::new(),
                release_after_loop: false,
                release_frame: None,
                release_end_frame: None,
            });
        }
    }

    fn prepare_sfx(&self, sfx: Arc<Pcm>) -> Option<Arc<Vec<f32>>> {
        if sfx.rate == 0 || sfx.channels == 0 {
            return None;
        }
        let key = Arc::as_ptr(&sfx) as usize;
        if let Ok(mut cache) = self.converted_sfx.lock() {
            if let Some(samples) = cache.get(key, &sfx) {
                return Some(samples);
            }
            let samples = Arc::new(convert_pcm(&sfx, self.rate, self.channels));
            if samples.is_empty() {
                return None;
            }
            cache.insert(key, sfx, Arc::clone(&samples));
            Some(samples)
        } else {
            let samples = convert_pcm(&sfx, self.rate, self.channels);
            (!samples.is_empty()).then(|| Arc::new(samples))
        }
    }

    /// Start a keyed looping effect. Re-keying an active loop is a no-op, so callers may
    /// re-assert the loop every frame without stacking voices. No-op when the slot cap is hit.
    pub fn trigger_loop(&self, key: &str, sfx: Arc<Pcm>, gain: f32) {
        let start_frame = self.position_frames();
        self.schedule_loop_at(key, sfx, gain, start_frame);
    }

    /// Queue a keyed loop at an output-stream frame.
    pub fn schedule_loop_at(&self, key: &str, sfx: Arc<Pcm>, gain: f32, start_frame: u64) {
        let Some(samples) = self.prepare_sfx(sfx) else {
            return;
        };
        let frames = samples.len() / usize::from(self.channels);
        if frames == 0 {
            return;
        }
        if let Ok(mut queue) = self.sfx.lock() {
            let start_frame = start_frame.max(self.position_frames());
            if queue
                .active
                .iter()
                .any(|voice| voice.loop_key == key && !voice.release_after_loop)
                || queue
                    .pending
                    .iter()
                    .any(|scheduled| scheduled.voice.loop_key == key)
            {
                return;
            }
            queue.enqueue(SfxVoice {
                samples,
                frames,
                start_frame,
                gain: if gain.is_finite() { gain.max(0.0) } else { 0.0 },
                loop_key: key.to_string(),
                release_after_loop: false,
                release_frame: None,
                release_end_frame: None,
            });
        }
    }

    /// Mark a loop for release: it keeps playing to the end of the current iteration and then
    /// retires, which avoids a hard mid-sample click. Unknown keys are ignored.
    pub fn release_loop(&self, key: &str) {
        self.release_loop_at(key, self.position_frames());
    }

    /// Release a keyed loop at an output-stream frame, preserving its current iteration.
    pub fn release_loop_at(&self, key: &str, frame: u64) {
        if let Ok(mut queue) = self.sfx.lock() {
            let position = self.position_frames();
            for voice in queue.active.iter_mut() {
                if voice.loop_key == key {
                    voice.release_frame = Some(frame);
                    if frame <= position {
                        voice.release_after_loop = true;
                    }
                }
            }
            let pending = std::mem::take(&mut queue.pending);
            let mut entries = pending.into_vec();
            for scheduled in &mut entries {
                let voice = &mut scheduled.voice;
                if voice.loop_key == key {
                    voice.release_frame = Some(frame);
                    if frame <= position {
                        voice.release_after_loop = true;
                    }
                }
            }
            queue.pending = BinaryHeap::from(entries);
        }
    }

    /// Drop every keyed loop at once (session end/restart). One-shots keep ringing.
    pub fn release_all_loops(&self) {
        if let Ok(mut queue) = self.sfx.lock() {
            queue.active.retain(|voice| voice.loop_key.is_empty());
            queue
                .pending
                .retain(|scheduled| scheduled.voice.loop_key.is_empty());
        }
    }

    /// Number of output frames consumed since the last reset.
    ///
    /// This includes the lead-in silence. Pausing stops advancement; stopping resets to zero.
    pub fn position_frames(&self) -> u64 {
        transport_position(self.transport.load(Ordering::Acquire))
    }
    /// Output sample rate this mixer renders at.
    pub fn rate(&self) -> u32 {
        self.rate
    }
    /// Output channel count this mixer renders at.
    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Set the independent song gain. Negative, NaN or infinite gains become zero.
    pub fn set_song_gain(&self, gain: f32) {
        let gain = if gain.is_finite() { gain.max(0.0) } else { 0.0 };
        self.song_gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// Silence or restore the song without affecting sound effects.
    pub fn set_song_muted(&self, muted: bool) {
        self.set_song_gain(if muted { 0.0 } else { 1.0 });
    }

    pub fn song_gain(&self) -> f32 {
        f32::from_bits(self.song_gain.load(Ordering::Relaxed))
    }

    pub fn is_playing(&self) -> bool {
        transport_playing(self.transport.load(Ordering::Acquire))
    }

    /// Fill `out` with interleaved output samples.
    ///
    /// Called by the cpal callback, and by host-side tests that drive the mixer without an audio
    /// device. Paused or stopped mixers write silence. The final trailing samples (when
    /// `out.len` is not a multiple of the channel count) are zeroed.
    pub fn render(&self, out: &mut [f32]) -> RenderReport {
        let channels = usize::from(self.channels);
        let frames = out.len() / channels;
        let transport = self.transport.load(Ordering::Acquire);
        let playing = transport_playing(transport);
        let generation = transport_generation(transport);
        let start_frame = transport_position(transport);
        if frames == 0 {
            out.fill(0.0);
            return RenderReport {
                generation,
                playing,
                start_frame,
            };
        }
        if !playing {
            out.fill(0.0);
            return RenderReport {
                generation,
                playing,
                start_frame,
            };
        }

        let song = self
            .song
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().cloned());
        let nightcore = self
            .nightcore
            .lock()
            .ok()
            .and_then(|slot| slot.as_ref().cloned());
        let song_gain = f32::from_bits(self.song_gain.load(Ordering::Relaxed));
        let end_frame = start_frame.saturating_add(frames as u64);
        for frame in 0..frames {
            let position = start_frame.saturating_add(frame as u64);
            let output_start = frame * channels;
            match song.as_deref() {
                None => out[output_start..output_start + channels].fill(0.0),
                Some(song) => match song.playback {
                    SongPlayback::Direct => {
                        let song_frame = if position < song.lead_frames {
                            None
                        } else {
                            let song_frame = position - song.lead_frames;
                            (song_frame < song.frames as u64).then_some(song_frame as usize)
                        };
                        for channel in 0..channels {
                            let sample =
                                song_frame.map_or(0.0, |frame| song.sample(frame, channel));
                            out[output_start + channel] = sample * song_gain;
                        }
                    }
                    SongPlayback::FollowRate { tempo, lead_s } => {
                        let real_s = position as f64 / f64::from(self.rate);
                        let chart_s = tempo.chart_at_real_from(-lead_s, real_s);
                        let src_pos = chart_s * f64::from(self.rate);
                        if chart_s < 0.0 || src_pos >= song.frames as f64 {
                            out[output_start..output_start + channels].fill(0.0);
                        } else {
                            for channel in 0..channels {
                                out[output_start + channel] =
                                    hermite_sample(song, src_pos, channel) * song_gain;
                            }
                        }
                    }
                },
            }
        }
        if let Some(track) = nightcore.as_deref() {
            track.mix_block(start_frame, frames, channels, song_gain, out);
        }

        // Keep the queue critical section limited to effect mixing. Song rendering and the
        // per-sample soft clip do not touch it, so a producer waiting on the lock cannot delay
        // the callback's song output.
        {
            let mut queue = match self.sfx.lock() {
                Ok(queue) => queue,
                Err(poisoned) => poisoned.into_inner(),
            };

            let mut segment_start = start_frame;
            while segment_start < end_frame {
                while queue
                    .pending
                    .peek()
                    .is_some_and(|scheduled| scheduled.voice.start_frame <= segment_start)
                {
                    let Some(scheduled) = queue.pending.pop() else {
                        break;
                    };
                    let voice = scheduled.voice;
                    if voice.loop_key.is_empty()
                        && segment_start.saturating_sub(voice.start_frame) >= voice.frames as u64
                    {
                        continue;
                    }
                    queue.activate(voice);
                }

                let segment_end = queue.pending.peek().map_or(end_frame, |scheduled| {
                    scheduled.voice.start_frame.min(end_frame)
                });
                for voice in &mut queue.active {
                    if voice.frames == 0 {
                        continue;
                    }
                    let voice_start = segment_start.max(voice.start_frame);
                    if let Some(release) = voice.release_frame {
                        let release_position = segment_start.max(voice.start_frame).max(release);
                        if release_position < segment_end {
                            voice.release_after_loop = true;
                            if voice.release_end_frame.is_none() {
                                let relative = release_position.saturating_sub(voice.start_frame);
                                voice.release_end_frame = Some(
                                    voice.start_frame
                                        + (relative / voice.frames as u64 + 1)
                                            * voice.frames as u64,
                                );
                            }
                        }
                    }
                    let mut voice_end = segment_end;
                    if voice.loop_key.is_empty() {
                        voice_end = voice_end.min(voice.start_frame + voice.frames as u64);
                    } else if voice.release_after_loop {
                        if let Some(release_end) = voice.release_end_frame {
                            voice_end = voice_end.min(release_end);
                        }
                    }
                    for position in voice_start..voice_end {
                        let relative = (position - voice.start_frame) as usize;
                        let sample_frame = if voice.loop_key.is_empty() {
                            relative
                        } else {
                            relative % voice.frames
                        };
                        let output_start = ((position - start_frame) as usize) * channels;
                        let sample_start = sample_frame * channels;
                        for channel in 0..channels {
                            out[output_start + channel] +=
                                voice.samples[sample_start + channel] * voice.gain;
                        }
                    }
                }
                segment_start = segment_end;
            }

            let end_position = end_frame;
            queue.active.retain(|voice| {
                if voice.loop_key.is_empty() {
                    end_position < voice.start_frame.saturating_add(voice.frames as u64)
                } else {
                    !voice.release_after_loop
                        || voice.release_end_frame.is_none_or(|end| end_position < end)
                }
            });
        }
        for sample in out[..frames * channels].iter_mut() {
            *sample = soft_clip(*sample);
        }
        out[frames * channels..].fill(0.0);
        self.commit_render(transport, start_frame.saturating_add(frames as u64));
        RenderReport {
            generation,
            playing,
            start_frame,
        }
    }

    fn commit_render(&self, expected: u64, end_position: u64) {
        let generation = transport_generation(expected);
        let mut current = self.transport.load(Ordering::Acquire);
        loop {
            if transport_generation(current) != generation {
                return;
            }
            // A concurrent pause preserves the position rendered by this block (the device
            // has already queued it) while keeping the transport paused.
            let next = (current & !POSITION_MASK) | end_position.min(POSITION_MASK);
            match self.transport.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return,
                Err(actual) => current = actual,
            }
        }
    }

    fn clear_sfx(&self) {
        if let Ok(mut queue) = self.sfx.lock() {
            queue.active.clear();
            queue.pending.clear();
        }
    }
}

fn seconds_to_frames(seconds: f64, rate: u32) -> u64 {
    if !seconds.is_finite() || seconds <= 0.0 {
        0
    } else {
        (seconds * f64::from(rate)).round() as u64
    }
}

fn soft_clip(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.tanh()
    } else {
        0.0
    }
}

/// Convert `pcm` to the mixer format with linear interpolation and deterministic channel folding.
///
/// Channel rules (local, not arcade-verified):
/// - mono output averages all input channels;
/// - mono input is duplicated to every output channel;
/// - wider/the same output copies source channels modulo the source count;
/// - narrower multi-channel output averages source channels that share an output index.
fn convert_pcm(pcm: &Pcm, out_rate: u32, out_channels: u16) -> Vec<f32> {
    let in_channels = usize::from(pcm.channels);
    let in_frames = pcm.samples.len() / in_channels;
    if in_frames == 0 {
        return Vec::new();
    }

    let out_channels = usize::from(out_channels);
    let out_frames = if pcm.rate == out_rate {
        in_frames
    } else {
        ((in_frames as f64) * f64::from(out_rate) / f64::from(pcm.rate)).round() as usize
    };
    if pcm.rate == out_rate && in_channels == out_channels {
        return pcm.samples[..in_frames * in_channels].to_vec();
    }
    let mut out = Vec::with_capacity(out_frames.saturating_mul(out_channels));

    for frame in 0..out_frames {
        let source_position = if pcm.rate == out_rate {
            frame as f64
        } else {
            frame as f64 * f64::from(pcm.rate) / f64::from(out_rate)
        };
        let source0 = (source_position.floor() as usize).min(in_frames - 1);
        let source1 = (source0 + 1).min(in_frames - 1);
        let fraction = (source_position - source0 as f64) as f32;

        for channel in 0..out_channels {
            let first = channel_sample(pcm, in_channels, source0, channel, out_channels);
            let second = channel_sample(pcm, in_channels, source1, channel, out_channels);
            out.push(first + (second - first) * fraction);
        }
    }

    out
}

fn channel_sample(
    pcm: &Pcm,
    in_channels: usize,
    frame: usize,
    out_channel: usize,
    out_channels: usize,
) -> f32 {
    if out_channels == 1 && in_channels > 1 {
        let base = frame * in_channels;
        let sum: f32 = pcm.samples[base..base + in_channels].iter().sum();
        return sum / in_channels as f32;
    }
    if in_channels == 1 {
        return pcm.samples[frame];
    }
    if out_channels >= in_channels {
        return pcm.samples[frame * in_channels + out_channel % in_channels];
    }

    let base = frame * in_channels;
    let mut sum = 0.0;
    let mut count = 0;
    let mut source = out_channel;
    while source < in_channels {
        sum += pcm.samples[base + source];
        count += 1;
        source += out_channels;
    }
    sum / count as f32
}

#[cfg(test)]
mod tests;
