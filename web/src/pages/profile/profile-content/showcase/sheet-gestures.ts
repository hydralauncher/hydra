const CLOSE_DISTANCE_PX = 96;
const FLICK_DISTANCE_PX = 32;
const FLICK_SPEED = 0.5;

const blurInside = (sheet: HTMLElement) => {
  const focused = document.activeElement;
  if (focused instanceof HTMLInputElement && sheet.contains(focused)) {
    focused.blur();
  }
};

export function followKeyboard(sheet: HTMLElement, signal: AbortSignal) {
  const viewport = window.visualViewport;
  if (!viewport) return;

  const lift = () => {
    const covered =
      window.innerHeight -
      viewport.height * viewport.scale -
      viewport.offsetTop;
    sheet.style.setProperty(
      "--sheet-keyboard",
      `${Math.max(0, Math.round(covered))}px`
    );
    const focused = document.activeElement;
    if (focused instanceof HTMLInputElement && sheet.contains(focused)) {
      focused.scrollIntoView({ block: "nearest" });
    }
  };

  lift();
  viewport.addEventListener("resize", lift, { signal });
  viewport.addEventListener("scroll", lift, { signal });
}

export function followSwipe(
  sheet: HTMLElement,
  header: HTMLElement,
  onClose: () => void,
  signal: AbortSignal
) {
  let start: { x: number; y: number; time: number } | null = null;
  let distance = 0;
  let isDragging = false;

  const release = () => {
    start = null;
    distance = 0;
    isDragging = false;
    delete sheet.dataset.dragging;
    sheet.style.removeProperty("transform");
  };

  const handleStart = (event: TouchEvent) => {
    release();
    const isOnHeader = header.contains(event.target as Node);
    if (event.touches.length > 1 || (sheet.scrollTop > 0 && !isOnHeader)) {
      return;
    }
    const [{ clientX, clientY }] = event.touches;
    start = { x: clientX, y: clientY, time: event.timeStamp };
  };

  const handleMove = (event: TouchEvent) => {
    if (!start) return;
    const [{ clientX, clientY }] = event.touches;
    const down = clientY - start.y;
    const isDown = down > Math.abs(clientX - start.x);
    if (!isDragging && (!isDown || !event.cancelable)) {
      start = null;
      return;
    }
    event.preventDefault();
    isDragging = true;
    distance = Math.max(0, down);
    sheet.dataset.dragging = "";
    sheet.style.transform = `translateY(${distance}px)`;
  };

  const handleEnd = (event: TouchEvent) => {
    if (!start || !isDragging) return;
    const speed = distance / Math.max(1, event.timeStamp - start.time);
    const isFlick = distance >= FLICK_DISTANCE_PX && speed >= FLICK_SPEED;
    if (distance < CLOSE_DISTANCE_PX && !isFlick) {
      release();
      return;
    }
    start = null;
    blurInside(sheet);
    onClose();
  };

  sheet.addEventListener("touchstart", handleStart, { passive: true, signal });
  sheet.addEventListener("touchmove", handleMove, { passive: false, signal });
  sheet.addEventListener("touchend", handleEnd, { signal });
  sheet.addEventListener("touchcancel", release, { signal });
  signal.addEventListener("abort", release);
}
