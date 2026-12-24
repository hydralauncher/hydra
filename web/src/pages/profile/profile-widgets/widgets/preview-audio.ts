const TARGET_LOUDNESS = 0.1;
const MAX_BOOST = 1.5;
const MAX_PEAK = 0.8;
const BLOCK_SECONDS = 0.4;
const SILENCE = 0.003;
const VOLUME_SMOOTHING_SECONDS = 0.02;

export interface LoadedPreview {
  buffer: AudioBuffer;
  level: number;
}

interface Output {
  context: AudioContext;
  volume: GainNode;
  /** Hears the song before the volume, so a muted song still has a loudness. */
  meter: AnalyserNode;
}

let output: Output | null = null;

export function getOutput(volume: number): Output {
  if (!output) {
    const context = new AudioContext();
    const gain = context.createGain();
    gain.gain.value = volume;
    gain.connect(context.destination);
    output = { context, volume: gain, meter: context.createAnalyser() };
  }
  return output;
}

export function applyVolume(volume: number) {
  if (!output) return;
  output.volume.gain.setTargetAtTime(
    volume,
    output.context.currentTime,
    VOLUME_SMOOTHING_SECONDS
  );
}

/** Settles once the browser allows sound, which can take a click or a key. */
export const wakeAudio = (volume: number) => getOutput(volume).context.resume();

/** Passages this much louder than the shared loudness fill the meter. */
const LOUD_FACTOR = 1.6;
const LOUD = TARGET_LOUDNESS * LOUD_FACTOR;
let heard: Float32Array<ArrayBuffer> | null = null;

/** How loud the song is right now, from 0 to 1. */
export function readLoudness() {
  if (!output) return 0;
  heard ??= new Float32Array(output.meter.fftSize);
  output.meter.getFloatTimeDomainData(heard);
  let energy = 0;
  for (const sample of heard) energy += sample * sample;
  return Math.min(1, Math.sqrt(energy / heard.length) / LOUD);
}

/** The gain that brings a song to the shared loudness, whatever its master. */
function levelFor(buffer: AudioBuffer) {
  const channels = Array.from({ length: buffer.numberOfChannels }, (_, index) =>
    buffer.getChannelData(index)
  );
  const block = Math.floor(buffer.sampleRate * BLOCK_SECONDS);
  let peak = 0;
  let energy = 0;
  let blocks = 0;
  for (let start = 0; start + block <= buffer.length; start += block) {
    let sum = 0;
    for (const samples of channels) {
      for (let i = start; i < start + block; i++) {
        const sample = samples[i];
        sum += sample * sample;
        peak = Math.max(peak, Math.abs(sample));
      }
    }
    const mean = sum / (block * channels.length);
    if (Math.sqrt(mean) < SILENCE) continue;
    energy += mean;
    blocks += 1;
  }
  if (blocks === 0 || peak === 0) return 1;
  const loudness = Math.sqrt(energy / blocks);
  return Math.min(TARGET_LOUDNESS / loudness, MAX_BOOST, MAX_PEAK / peak);
}

/** Never kept after the play: Apple's terms rule out caching previews. */
export async function loadPreview(
  context: AudioContext,
  url: string
): Promise<LoadedPreview> {
  const response = await fetch(url, {
    credentials: "omit",
    referrerPolicy: "no-referrer",
  });
  if (!response.ok) throw new Error(`preview answered ${response.status}`);
  const buffer = await context.decodeAudioData(await response.arrayBuffer());
  return { buffer, level: levelFor(buffer) };
}
