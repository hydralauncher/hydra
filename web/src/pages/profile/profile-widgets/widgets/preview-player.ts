import { useSyncExternalStore } from "react";
import { logger } from "@renderer/logger";
import type { MusicTrack } from "./itunes-api";
import { getOutput, loadPreview, type LoadedPreview } from "./preview-audio";
import { currentVolume } from "./preview-volume";
import { startCrackle } from "./vinyl-crackle";

const PREVIEW_SECONDS = 30;
const NEEDLE_DROP_SECONDS = 1.6;
const NEEDLE_LIFT_SECONDS = 1.2;
const FADE_IN_SECONDS = 2.5;
const RESUME_FADE_SECONDS = 0.6;
const FADE_OUT_SECONDS = 4;
const STOP_FADE_SECONDS = 0.12;
const TICK_MS = 200;
const SEEK_END_GAP_SECONDS = 0.5;

interface PlayerState {
  trackId: string | null;
  isPlaying: boolean;
  elapsed: number;
  duration: number;
  hasFailed: boolean;
}

interface Voice {
  preview: LoadedPreview;
  isRecord: boolean;
  position: () => number;
  stop: () => void;
}

/** A play whose song is still loading. */
interface PendingPlay {
  from: number;
  isRecord: boolean;
}

const IDLE: PlayerState = {
  trackId: null,
  isPlaying: false,
  elapsed: 0,
  duration: PREVIEW_SECONDS,
  hasFailed: false,
};

let state = IDLE;
let session = 0;
let voice: Voice | null = null;
let pending: PendingPlay | null = null;
let fadeCrackle: ((seconds: number) => void) | null = null;
const timers = new Set<number>();
const listeners = new Set<() => void>();

const update = (patch: Partial<PlayerState>) => {
  state = { ...state, ...patch };
  for (const listener of listeners) listener();
};

const later = (seconds: number, run: () => void) => {
  const timer = window.setTimeout(() => {
    timers.delete(timer);
    run();
  }, seconds * 1000);
  timers.add(timer);
};

const pause = (seconds: number) =>
  new Promise<void>((resolve) => later(seconds, resolve));

const crackle = (fadeInSeconds: number) => {
  const { context, volume } = getOutput(currentVolume());
  fadeCrackle?.(STOP_FADE_SECONDS);
  fadeCrackle = startCrackle(context, volume, fadeInSeconds);
};

const endCrackle = (seconds: number) => {
  fadeCrackle?.(seconds);
  fadeCrackle = null;
};

function halt() {
  session += 1;
  for (const timer of timers) window.clearTimeout(timer);
  timers.clear();
  voice?.stop();
  voice = null;
  pending = null;
  endCrackle(STOP_FADE_SECONDS);
}

function playOnce(
  preview: LoadedPreview,
  from: number,
  isRecord: boolean,
  fadeInSeconds: number,
  onEnd: () => void
) {
  const { buffer, level } = preview;
  const { context, volume, meter } = getOutput(currentVolume());
  const startedAt = context.currentTime;
  const endsAt = startedAt + buffer.duration - from;
  const fadeInEnd = Math.min(startedAt + fadeInSeconds, endsAt);
  const fadeOutStart = Math.max(fadeInEnd, endsAt - FADE_OUT_SECONDS);

  const gain = context.createGain();
  gain.gain.setValueAtTime(0, startedAt);
  gain.gain.linearRampToValueAtTime(level, fadeInEnd);
  gain.gain.setValueAtTime(level, fadeOutStart);
  gain.gain.linearRampToValueAtTime(0, endsAt);
  const cut = context.createGain();
  gain.connect(cut).connect(volume);
  cut.connect(meter);

  const source = context.createBufferSource();
  source.buffer = buffer;
  source.connect(gain);
  source.onended = () => {
    cut.disconnect();
    onEnd();
  };
  source.start(startedAt, from);

  const position = () =>
    Math.min(buffer.duration, from + context.currentTime - startedAt);
  const ticker = window.setInterval(
    () => update({ elapsed: position() }),
    TICK_MS
  );
  voice = {
    preview,
    isRecord,
    position,
    stop: () => {
      window.clearInterval(ticker);
      source.onended = () => cut.disconnect();
      const now = context.currentTime;
      cut.gain.setValueAtTime(1, now);
      cut.gain.linearRampToValueAtTime(0, now + STOP_FADE_SECONDS);
      source.stop(now + STOP_FADE_SECONDS);
    },
  };
  return {
    fadesOutIn: fadeOutStart - startedAt,
    stopTicking: () => window.clearInterval(ticker),
  };
}

function spin(preview: LoadedPreview, from: number, isRecord: boolean) {
  const fadeIn = isRecord && from === 0 ? FADE_IN_SECONDS : RESUME_FADE_SECONDS;
  endCrackle(fadeIn);
  const pass = playOnce(preview, from, isRecord, fadeIn, () => {
    pass.stopTicking();
    voice = null;
    endCrackle(NEEDLE_LIFT_SECONDS);
    update({ isPlaying: false, elapsed: 0 });
  });
  if (isRecord) later(pass.fadesOutIn, () => crackle(FADE_OUT_SECONDS));
}

async function start(track: MusicTrack, from: number, isRecord: boolean) {
  halt();
  const current = session;
  const request: PendingPlay = { from, isRecord };
  pending = request;
  update({ ...IDLE, trackId: track.id, isPlaying: true, elapsed: from });
  try {
    const { context } = getOutput(currentVolume());
    context.resume().catch((error) => logger.error(error));
    const loading = loadPreview(context, track.previewUrl);
    if (isRecord && from === 0) {
      crackle(STOP_FADE_SECONDS);
      await Promise.all([loading, pause(NEEDLE_DROP_SECONDS)]);
    }
    const preview = await loading;
    if (current !== session) return;
    pending = null;
    update({ duration: preview.buffer.duration });
    spin(preview, request.from, request.isRecord);
  } catch (error) {
    if (current !== session) return;
    logger.error(error);
    halt();
    update({ isPlaying: false, elapsed: 0, hasFailed: true });
  }
}

/** Goes on from another point with the song already loaded. */
function respin(from: number, isRecord: boolean) {
  if (!voice) return;
  const { preview } = voice;
  halt();
  update({ elapsed: from });
  spin(preview, from, isRecord);
}

interface PlayOptions {
  isRecord?: boolean;
}

export const isPreviewPlaying = () => state.isPlaying;

export const previewPosition = (trackId: string) =>
  state.trackId === trackId ? (voice?.position() ?? state.elapsed) : 0;

export function playPreview(
  track: MusicTrack,
  { isRecord = false }: PlayOptions = {}
) {
  const from = state.trackId === track.id ? state.elapsed : 0;
  void start(track, from, isRecord);
}

/** Moves within the song. A stopped song stays stopped and plays from there. */
export function seekPreview(track: MusicTrack, seconds: number) {
  const isSame = state.trackId === track.id;
  const duration = isSame ? state.duration : PREVIEW_SECONDS;
  const to = Math.max(0, Math.min(seconds, duration - SEEK_END_GAP_SECONDS));
  if (!isSame || !state.isPlaying) {
    halt();
    update({ ...IDLE, trackId: track.id, duration, elapsed: to });
    return;
  }
  if (pending) {
    pending.from = to;
    update({ elapsed: to });
    return;
  }
  if (voice) respin(to, voice.isRecord);
}

/** Changes how a playing song sounds when the widget's look changes. */
export function setPreviewRecord(trackId: string, isRecord: boolean) {
  if (state.trackId !== trackId) return;
  if (pending) {
    pending.isRecord = isRecord;
    if (!isRecord) endCrackle(STOP_FADE_SECONDS);
  } else if (voice && voice.isRecord !== isRecord) {
    respin(voice.position(), isRecord);
  }
}

export function togglePreview(track: MusicTrack, options: PlayOptions = {}) {
  const isSame = state.trackId === track.id;
  if (isSame && state.isPlaying) {
    const elapsed = voice?.position() ?? 0;
    halt();
    update({ isPlaying: false, elapsed });
    return;
  }
  playPreview(track, options);
}

export function stopPreview(shouldStop: (trackId: string) => boolean) {
  if (!state.trackId || !shouldStop(state.trackId)) return;
  halt();
  update(IDLE);
}

const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
};

export const usePlayingTrackId = () =>
  useSyncExternalStore(subscribe, () =>
    state.isPlaying ? state.trackId : null
  );

export function usePreview(trackId: string | null): PlayerState {
  return useSyncExternalStore(subscribe, () =>
    trackId && state.trackId === trackId ? state : IDLE
  );
}
