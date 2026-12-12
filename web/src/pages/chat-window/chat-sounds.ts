import messageSoundUrl from "@renderer/assets/audio/chat-message.wav";

const MESSAGE_SOUND_VOLUME = 0.35;

export async function playMessageSound() {
  const audio = new Audio(messageSoundUrl);
  audio.volume = MESSAGE_SOUND_VOLUME;
  await audio.play().catch(() => {});
}
