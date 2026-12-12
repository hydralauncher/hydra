const EDGE_ZONE = 96;
const MAX_STEP = 22;

const getStep = (distanceFromEdge: number) =>
  Math.ceil(MAX_STEP * (1 - Math.max(distanceFromEdge, 0) / EDGE_ZONE));

/**
 * Scrolls the page while a dragged card nears the top or bottom of the
 * window. `getTopEdge` is where the visible list starts (under the sticky
 * header and toolbar), in viewport pixels.
 */
export const createLibraryDragAutoscroll = (getTopEdge: () => number) => {
  let pointerY: number | null = null;
  let frame = 0;

  const scroll = () => {
    frame = 0;
    if (pointerY === null) return;

    const fromTop = pointerY - getTopEdge();
    const fromBottom = window.innerHeight - pointerY;

    let delta = 0;
    if (fromTop < EDGE_ZONE) delta = -getStep(fromTop);
    else if (fromBottom < EDGE_ZONE) delta = getStep(fromBottom);
    if (delta === 0) return;

    const before = window.scrollY;
    window.scrollBy({ top: delta, behavior: "instant" });
    // Stop at either end of the page instead of spinning every frame.
    if (window.scrollY === before) return;
    frame = requestAnimationFrame(scroll);
  };

  return {
    update: (clientY: number) => {
      pointerY = clientY;
      if (!frame) frame = requestAnimationFrame(scroll);
    },
    stop: () => {
      pointerY = null;
      cancelAnimationFrame(frame);
      frame = 0;
    },
  };
};
