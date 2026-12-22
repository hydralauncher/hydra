const LOOP_SECONDS = 3;
const POPS_PER_SECOND = 14;
const HISS_LEVEL = 0.012;
const HISS_SMOOTHING = 0.35;
const POP_MIN_DECAY_SECONDS = 0.0004;
const POP_DECAY_RANGE_SECONDS = 0.0016;
const POP_MIN_LEVEL = 0.05;
const POP_LEVEL_RANGE = 0.45;
// Higher makes loud pops rarer.
const POP_LEVEL_CURVE = 4;
const POP_LENGTH_IN_DECAYS = 6;
const LEVEL = 0.5;

let recording: AudioBuffer | null = null;

function recordCrackle(context: AudioContext) {
  const { sampleRate } = context;
  const length = Math.floor(sampleRate * LOOP_SECONDS);
  const buffer = context.createBuffer(1, length, sampleRate);
  const samples = buffer.getChannelData(0);

  let hiss = 0;
  for (let i = 0; i < length; i++) {
    hiss += (Math.random() * 2 - 1 - hiss) * HISS_SMOOTHING;
    samples[i] = hiss * HISS_LEVEL;
  }

  for (let pop = 0; pop < LOOP_SECONDS * POPS_PER_SECOND; pop++) {
    const start = Math.floor(Math.random() * length);
    const decay =
      sampleRate *
      (POP_MIN_DECAY_SECONDS + Math.random() * POP_DECAY_RANGE_SECONDS);
    const level =
      POP_MIN_LEVEL + POP_LEVEL_RANGE * Math.random() ** POP_LEVEL_CURVE;
    const end = Math.min(
      length,
      start + Math.floor(decay * POP_LENGTH_IN_DECAYS)
    );
    for (let i = start; i < end; i++) {
      const noise = Math.random() * 2 - 1;
      samples[i] += noise * level * Math.exp((start - i) / decay);
    }
  }
  return buffer;
}

export function startCrackle(
  context: AudioContext,
  output: AudioNode,
  fadeInSeconds: number
): (fadeOutSeconds: number) => void {
  recording ??= recordCrackle(context);
  const gain = context.createGain();
  const startedAt = context.currentTime;
  gain.gain.setValueAtTime(0, startedAt);
  gain.gain.linearRampToValueAtTime(LEVEL, startedAt + fadeInSeconds);
  gain.connect(output);

  const source = context.createBufferSource();
  source.buffer = recording;
  source.loop = true;
  source.connect(gain);
  source.onended = () => gain.disconnect();
  source.start();

  return (fadeOutSeconds) => {
    const now = context.currentTime;
    const reached = Math.min(1, (now - startedAt) / fadeInSeconds);
    gain.gain.cancelScheduledValues(now);
    gain.gain.setValueAtTime(LEVEL * reached, now);
    gain.gain.linearRampToValueAtTime(0, now + fadeOutSeconds);
    source.stop(now + fadeOutSeconds);
  };
}
