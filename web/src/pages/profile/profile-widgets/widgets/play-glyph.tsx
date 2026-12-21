const PLAY =
  "M4.5 2.6v10.8a.6.6 0 0 0 .92.5l8.4-5.4a.6.6 0 0 0 0-1l-8.4-5.4a.6.6 0 0 0-.92.5z";
const PAUSE = "M4 2.5h3v11H4zM9 2.5h3v11H9z";

export function PlayGlyph({ isPlaying }: Readonly<{ isPlaying: boolean }>) {
  return (
    <svg
      viewBox="0 0 16 16"
      width={16}
      height={16}
      fill="currentColor"
      aria-hidden
    >
      <path d={isPlaying ? PAUSE : PLAY} />
    </svg>
  );
}
