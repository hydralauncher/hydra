const START_HZ = 150;
const END_HZ = 52;
const PITCH_DROP_S = 0.12;
const SILENT_GAIN = 0.0001;
const PEAK_GAIN = 0.12;
const ATTACK_S = 0.006;
const DECAY_S = 0.17;
const STOP_S = 0.2;
const MAX_LATE_MS = 120;
const SILENT = { sinkId: { type: "none" } } as AudioContextOptions;

type SinkContext = AudioContext & { setSinkId?: (id: string) => Promise<void> };

let context: SinkContext | null = null;
let ready: Promise<void> | undefined;

export function wakeKnock() {
  if (typeof window.AudioContext !== "function") return;
  try {
    if (!context) {
      context = new window.AudioContext(SILENT);
      ready = context.setSinkId?.("").catch(() => undefined);
    }
    if (context.state === "suspended") void context.resume();
  } catch {
    context = null;
  }
}

export async function knock() {
  wakeKnock();
  const asked = performance.now();
  await ready;
  if (!context || performance.now() - asked > MAX_LATE_MS) return;
  try {
    const at = context.currentTime;
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    oscillator.type = "sine";
    oscillator.frequency.setValueAtTime(START_HZ, at);
    oscillator.frequency.exponentialRampToValueAtTime(
      END_HZ,
      at + PITCH_DROP_S
    );
    gain.gain.setValueAtTime(SILENT_GAIN, at);
    gain.gain.exponentialRampToValueAtTime(PEAK_GAIN, at + ATTACK_S);
    gain.gain.exponentialRampToValueAtTime(SILENT_GAIN, at + DECAY_S);
    oscillator.connect(gain);
    gain.connect(context.destination);
    oscillator.start(at);
    oscillator.stop(at + STOP_S);
  } catch {
    context = null;
  }
}
