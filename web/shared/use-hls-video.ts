import { useEffect, useRef } from "react";
import Hls from "hls.js";

interface UseHlsVideoOptions {
  videoSrc: string | undefined;
  videoType: string | undefined;
  load?: boolean;
  autoplay?: boolean;
  muted?: boolean;
  loop?: boolean;
  onHlsInstance?: (hls: Hls | null) => void;
}

interface HlsVideoLogger {
  warn: (...args: unknown[]) => void;
  error: (...args: unknown[]) => void;
}

const defaultLogger: HlsVideoLogger = {
  warn: console.warn,
  error: console.error,
};

// hls.js defaults buffer up to 60 MB ahead per video and keep everything
// already played. A game page mounts one player per trailer, so cap each one.
// The forward buffer is the larger of maxBufferLength and maxBufferSize at the
// current bitrate, clamped by maxMaxBufferLength.
const HLS_BUFFER_CONFIG = {
  maxBufferLength: 15,
  maxMaxBufferLength: 30,
  maxBufferSize: 15 * 1000 * 1000,
  backBufferLength: 10,
};

export function useHlsVideo(
  videoRef: React.RefObject<HTMLVideoElement | null>,
  {
    videoSrc,
    videoType,
    load = true,
    autoplay,
    muted,
    loop,
    onHlsInstance,
  }: UseHlsVideoOptions,
  log: HlsVideoLogger = defaultLogger
) {
  const hlsRef = useRef<Hls | null>(null);
  const onHlsInstanceRef = useRef(onHlsInstance);
  onHlsInstanceRef.current = onHlsInstance;

  useEffect(() => {
    const video = videoRef.current;
    if (!video || !videoSrc || !load) return;

    const isHls = videoType === "application/x-mpegURL";

    if (!isHls) {
      return undefined;
    }

    if (Hls.isSupported()) {
      const hls = new Hls({
        enableWorker: true,
        lowLatencyMode: false,
        ...HLS_BUFFER_CONFIG,
      });

      hlsRef.current = hls;

      // A paused video keeps what it has buffered but loads no more segments.
      // A seek while paused loads only what the new position needs.
      const pauseBuffering = () => {
        if (video.paused) hls.pauseBuffering();
      };
      const resumeBuffering = () => hls.resumeBuffering();

      video.addEventListener("pause", pauseBuffering);
      video.addEventListener("seeked", pauseBuffering);
      video.addEventListener("play", resumeBuffering);
      video.addEventListener("seeking", resumeBuffering);

      hls.loadSource(videoSrc);
      hls.attachMedia(video);

      hls.on(Hls.Events.MANIFEST_PARSED, () => {
        onHlsInstanceRef.current?.(hls);

        if (autoplay) {
          video.play().catch((err) => {
            log.warn("Failed to autoplay HLS video:", err);
          });
        }
      });

      hls.on(Hls.Events.ERROR, (_event, data) => {
        if (data.fatal) {
          switch (data.type) {
            case Hls.ErrorTypes.NETWORK_ERROR:
              log.error("HLS network error, trying to recover");
              hls.startLoad();
              break;
            case Hls.ErrorTypes.MEDIA_ERROR:
              log.error("HLS media error, trying to recover");
              hls.recoverMediaError();
              break;
            default:
              log.error("HLS fatal error, destroying instance");
              hls.destroy();
              break;
          }
        }
      });

      return () => {
        video.removeEventListener("pause", pauseBuffering);
        video.removeEventListener("seeked", pauseBuffering);
        video.removeEventListener("play", resumeBuffering);
        video.removeEventListener("seeking", resumeBuffering);
        hls.destroy();
        hlsRef.current = null;
        onHlsInstanceRef.current?.(null);
      };
    } else if (video.canPlayType("application/vnd.apple.mpegurl")) {
      video.src = videoSrc;
      video.load();
      if (autoplay) {
        video.play().catch((err) => {
          log.warn("Failed to autoplay HLS video:", err);
        });
      }

      return () => {
        video.src = "";
      };
    }

    log.warn("HLS playback is not supported in this browser");
    return undefined;
  }, [videoRef, videoSrc, videoType, load, autoplay, muted, loop, log]);

  useEffect(() => {
    const video = videoRef.current;
    if (!video) return;

    if (muted !== undefined) {
      video.muted = muted;
    }
    if (loop !== undefined) {
      video.loop = loop;
    }
  }, [videoRef, muted, loop]);

  return hlsRef.current;
}
