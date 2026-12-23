const STEP_MS = 1000 / 60;
const MAX_STEPS = 5;
const DEGREES_PER_PX = 0.55;
const MAX_LEAN = 5;
const PULL = 0.1;
const DAMPING = 0.78;

export function createLean(startX: number) {
  let lastX = startX;
  let sampled = 0;
  let pending = 0;
  let velocity = 0;
  let before = 0;
  let angle = 0;

  return (x: number, elapsed: number) => {
    sampled += elapsed;
    pending += elapsed;
    const steps = Math.min(MAX_STEPS, Math.floor(pending / STEP_MS));
    if (steps > 0) {
      const speed = ((x - lastX) / sampled) * STEP_MS;
      const goal = Math.max(
        -MAX_LEAN,
        Math.min(MAX_LEAN, speed * DEGREES_PER_PX)
      );
      for (let i = 0; i < steps; i++) {
        before = angle;
        velocity = (velocity + (goal - angle) * PULL) * DAMPING;
        angle += velocity;
      }
      lastX = x;
      sampled = 0;
      pending = (pending - steps * STEP_MS) % STEP_MS;
    }
    return before + (angle - before) * (pending / STEP_MS);
  };
}
