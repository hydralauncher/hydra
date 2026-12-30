import airUrl from "@renderer/assets/audio/widget-edit-air.wav";
import grainOneUrl from "@renderer/assets/audio/widget-edit-grain-1.wav";
import grainTwoUrl from "@renderer/assets/audio/widget-edit-grain-2.wav";
import grainThreeUrl from "@renderer/assets/audio/widget-edit-grain-3.wav";
import grainFourUrl from "@renderer/assets/audio/widget-edit-grain-4.wav";
import hitOneUrl from "@renderer/assets/audio/widget-edit-hit-1.wav";
import hitTwoUrl from "@renderer/assets/audio/widget-edit-hit-2.wav";
import hitThreeUrl from "@renderer/assets/audio/widget-edit-hit-3.wav";
import hitFourUrl from "@renderer/assets/audio/widget-edit-hit-4.wav";

export interface Grain {
  at: number;
  gain: number;
  pan: number;
  rate: number;
}

export interface Hit extends Grain {
  lowpass?: number;
}

export interface Air {
  at: number;
  ms: number;
  gain: number;
  shape: readonly number[];
  pan: readonly number[];
}

export interface Score {
  grains?: readonly Grain[];
  hits?: readonly Hit[];
  air?: readonly Air[];
}

export type StopSound = () => void;

interface Bank {
  air: AudioBuffer;
  grains: AudioBuffer[];
  hits: AudioBuffer[];
}

type SinkContext = AudioContext & { setSinkId?: (id: string) => Promise<void> };

interface Output {
  audio: SinkContext;
  input: AudioNode;
  bank: Promise<Bank | null>;
  ready: Promise<void>;
}

const SILENT = { sinkId: { type: "none" } } as AudioContextOptions;
const GRAIN_URLS = [grainOneUrl, grainTwoUrl, grainThreeUrl, grainFourUrl];
const HIT_URLS = [hitOneUrl, hitTwoUrl, hitThreeUrl, hitFourUrl];

const AIR_GAIN = 0.14;
const AIR_LOWPASS = 1200;
const AIR_PITCH_SPREAD = 0.05;
const GRAIN_GAIN = 0.07;
const GRAIN_RATE = 0.9;
const GRAIN_PITCH_SPREAD = 0.08;
const HIT_GAIN = 0.27;
const HIT_GAIN_SPREAD = 0.05;
const HIT_PITCH_SPREAD = 0.03;

const ROOM_SECONDS = 0.22;
const ROOM_DECAY_SECONDS = 0.045;
const ROOM_SOFTNESS = 0.22;
const ROOM_GAIN = 0.16;

const LEAD_SECONDS = 0.002;
const MIN_LATENCY_SECONDS = 0.01;
const LATENCY_PAD_SECONDS = 0.006;
const MAX_LATENCY_SECONDS = 0.06;
const GRAIN_LATE_SECONDS = 0.03;
const HIT_LATE_SECONDS = 0.12;
const MIN_AIR_SECONDS = 0.03;
const STOP_FADE_SECONDS = 0.015;
const TAIL_MS = 400;

const files = new Map<string, Promise<ArrayBuffer>>();
let output: Output | null = null;
let lastHit = -1;

const around = (spread: number) => 1 + (Math.random() * 2 - 1) * spread;

const fetchSound = async (url: string) => {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Sound failed: ${response.status}`);
  return response.arrayBuffer();
};

const loadFile = (url: string) => {
  const known = files.get(url);
  if (known) return known;
  const file = fetchSound(url);
  files.set(url, file);
  file.catch(() => files.delete(url));
  return file;
};

const loadBank = async (audio: AudioContext): Promise<Bank> => {
  const decode = async (url: string) =>
    audio.decodeAudioData((await loadFile(url)).slice(0));
  const [air, grains, hits] = await Promise.all([
    decode(airUrl),
    Promise.all(GRAIN_URLS.map(decode)),
    Promise.all(HIT_URLS.map(decode)),
  ]);
  return { air, grains, hits };
};

function createRoom(audio: AudioContext) {
  const length = Math.round(audio.sampleRate * ROOM_SECONDS);
  const echo = audio.createBuffer(2, length, audio.sampleRate);
  for (let channel = 0; channel < echo.numberOfChannels; channel++) {
    const data = echo.getChannelData(channel);
    let level = 0;
    for (let i = 0; i < length; i++) {
      const decay = Math.exp(-i / (audio.sampleRate * ROOM_DECAY_SECONDS));
      const noise = (Math.random() * 2 - 1) * decay;
      level += ROOM_SOFTNESS * (noise - level);
      data[i] = level;
    }
  }
  return new ConvolverNode(audio, { buffer: echo });
}

function openOutput(): Output {
  const audio: SinkContext = new window.AudioContext(SILENT);
  const input = audio.createGain();
  const limiter = new DynamicsCompressorNode(audio, {
    threshold: -16,
    ratio: 3,
    knee: 14,
    attack: 0.004,
    release: 0.16,
  });
  const wet = new GainNode(audio, { gain: ROOM_GAIN });
  input.connect(limiter);
  input.connect(createRoom(audio)).connect(wet).connect(limiter);
  limiter.connect(audio.destination);
  return {
    audio,
    input,
    bank: loadBank(audio).catch(() => null),
    ready: audio.setSinkId?.("").catch(() => undefined) ?? Promise.resolve(),
  };
}

export function preloadEditSounds() {
  for (const url of [airUrl, ...GRAIN_URLS, ...HIT_URLS]) {
    loadFile(url).catch(() => undefined);
  }
}

export function wakeEditSounds(): Output | null {
  if (typeof window.AudioContext !== "function") return null;
  try {
    if (!output) {
      const opened = openOutput();
      output = opened;
      void opened.bank.then((bank) => {
        if (bank || output !== opened) return;
        output = null;
        void opened.audio.close();
      });
    }
    if (output.audio.state === "suspended") void output.audio.resume();
    return output;
  } catch {
    output = null;
    return null;
  }
}

const nextHit = (count: number) => {
  let index = Math.floor(Math.random() * count);
  if (count > 1 && index === lastHit) index = (index + 1) % count;
  lastHit = index;
  return index;
};

function playVoice(
  bus: AudioNode,
  buffer: AudioBuffer,
  start: number,
  { gain, pan, rate, lowpass }: Omit<Hit, "at">
) {
  const { context } = bus;
  const source = new AudioBufferSourceNode(context, {
    buffer,
    playbackRate: rate,
  });
  let sound: AudioNode = source;
  if (lowpass) {
    sound = sound.connect(
      new BiquadFilterNode(context, {
        type: "lowpass",
        frequency: lowpass,
        Q: 0.5,
      })
    );
  }
  sound
    .connect(new GainNode(context, { gain }))
    .connect(new StereoPannerNode(context, { pan }))
    .connect(bus);
  source.start(start);
  return start + buffer.duration / rate;
}

function playAir(
  bus: AudioNode,
  buffer: AudioBuffer,
  zero: number,
  { at, ms, gain, shape, pan }: Air
) {
  const { context } = bus;
  const planned = zero + at / 1000;
  const start = Math.max(context.currentTime, planned);
  const total = ms / 1000;
  const seconds = total - (start - planned);
  if (seconds < MIN_AIR_SECONDS) return 0;
  const share = (start - planned) / total;
  const curve = shape.slice(Math.floor(share * shape.length));
  if (curve.length < 2) return 0;
  curve[0] = 0;
  curve[curve.length - 1] = 0;
  const path = pan.slice(Math.floor(share * pan.length));

  const source = new AudioBufferSourceNode(context, {
    buffer,
    loop: true,
    playbackRate: around(AIR_PITCH_SPREAD),
  });
  const filter = new BiquadFilterNode(context, { type: "lowpass", Q: 0.4 });
  const level = new GainNode(context, { gain: 0 });
  const panner = new StereoPannerNode(context, { pan: path[0] ?? 0 });
  filter.frequency.setValueCurveAtTime(
    curve.map((value) => AIR_LOWPASS * (0.35 + 0.65 * value)),
    start,
    seconds
  );
  level.gain.setValueCurveAtTime(
    curve.map((value) => value * gain * AIR_GAIN),
    start,
    seconds
  );
  if (path.length > 1) {
    panner.pan.setValueCurveAtTime([...path], start, seconds);
  }
  source.connect(filter).connect(level).connect(panner).connect(bus);
  source.start(start, Math.random() * buffer.duration);
  source.stop(start + seconds);
  return start + seconds;
}

export function playScore(score: Score): StopSound {
  const opened = wakeEditSounds();
  if (!opened) return () => undefined;
  const { audio, input, bank: loading, ready } = opened;
  const asked = performance.now();
  const bus = audio.createGain();
  let isStopped = false;

  void Promise.all([loading, ready]).then(([bank]) => {
    if (!bank || isStopped) return;
    const latency = Math.min(
      MAX_LATENCY_SECONDS,
      (audio.outputLatency || audio.baseLatency || MIN_LATENCY_SECONDS) +
        LATENCY_PAD_SECONDS
    );
    const now = audio.currentTime;
    const zero =
      now + LEAD_SECONDS - (performance.now() - asked) / 1000 - latency;
    const ends = [now];
    bus.connect(input);

    for (const grain of score.grains ?? []) {
      const start = zero + grain.at / 1000;
      if (start < now - GRAIN_LATE_SECONDS) continue;
      const buffer =
        bank.grains[Math.floor(Math.random() * bank.grains.length)];
      ends.push(
        playVoice(bus, buffer, Math.max(now, start), {
          gain: grain.gain * GRAIN_GAIN,
          pan: grain.pan,
          rate: grain.rate * GRAIN_RATE * around(GRAIN_PITCH_SPREAD),
        })
      );
    }
    for (const hit of score.hits ?? []) {
      const start = zero + hit.at / 1000;
      if (start < now - HIT_LATE_SECONDS) continue;
      ends.push(
        playVoice(
          bus,
          bank.hits[nextHit(bank.hits.length)],
          Math.max(now, start),
          {
            gain: hit.gain * HIT_GAIN * around(HIT_GAIN_SPREAD),
            pan: hit.pan,
            rate: hit.rate * around(HIT_PITCH_SPREAD),
            lowpass: hit.lowpass,
          }
        )
      );
    }
    for (const air of score.air ?? []) {
      ends.push(playAir(bus, bank.air, zero, air));
    }
    window.setTimeout(
      () => bus.disconnect(),
      (Math.max(...ends) - now) * 1000 + TAIL_MS
    );
  });

  return () => {
    isStopped = true;
    bus.gain.setTargetAtTime(0, audio.currentTime, STOP_FADE_SECONDS);
  };
}
