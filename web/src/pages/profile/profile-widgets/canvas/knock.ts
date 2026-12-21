const START_HZ = 150;
const END_HZ = 52;
const PITCH_DROP_S = 0.12;
const SILENT_GAIN = 0.0001;
const PEAK_GAIN = 0.12;
const ATTACK_S = 0.006;
const DECAY_S = 0.17;
const STOP_S = 0.2;

let context: AudioContext | null = null;

export function knock() {
  if (typeof window.AudioContext !== "function") return;
  try {
    context ??= new window.AudioContext();
    if (context.state === "suspended") void context.resume();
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
