export interface DragBarMouseEventLike {
  button: number;
  detail: number;
  clientX: number;
  clientY: number;
  target: EventTarget | null;
  preventDefault: () => void;
}

export interface WindowDragControllerOptions {
  isMacOS: () => boolean;
  onStartDragging: () => Promise<void> | void;
  onToggleMaximize: () => Promise<void> | void;
  now?: () => number;
  doubleClickWindowMs?: number;
  maxPointerJitterPx?: number;
  dedupeWindowMs?: number;
}

export interface WindowDragController {
  handleMouseDown: (event: DragBarMouseEventLike) => Promise<void>;
  handleMouseUp: (event: DragBarMouseEventLike) => Promise<void>;
  handleDoubleClick: (event: DragBarMouseEventLike) => Promise<void>;
  reset: () => void;
}

const INTERACTIVE_SELECTOR = 'button, a, input, select, textarea, [role="button"], [data-no-drag]';

export function isInteractiveDragTarget(target: EventTarget | null): boolean {
  if (!target || typeof target !== 'object') return false;
  const maybeElement = target as { closest?: (selector: string) => unknown };
  if (typeof maybeElement.closest !== 'function') return false;
  return Boolean(maybeElement.closest(INTERACTIVE_SELECTOR));
}

export function createWindowDragController(
  options: WindowDragControllerOptions,
): WindowDragController {
  const now = options.now ?? (() => Date.now());
  const doubleClickWindowMs = options.doubleClickWindowMs ?? 500;
  const maxPointerJitterPx = options.maxPointerJitterPx ?? 6;
  const dedupeWindowMs = options.dedupeWindowMs ?? 400;

  let lastClickAt = 0;
  let lastClickX = 0;
  let lastClickY = 0;
  let pendingMacMaximize: { x: number; y: number } | null = null;
  let lastMaximizeAt = -Infinity;

  function isWithinJitter(x1: number, y1: number, x2: number, y2: number): boolean {
    return Math.hypot(x2 - x1, y2 - y1) <= maxPointerJitterPx;
  }

  function reset(): void {
    lastClickAt = 0;
    pendingMacMaximize = null;
  }

  async function triggerToggleMaximize(timestamp: number): Promise<void> {
    if (timestamp - lastMaximizeAt < dedupeWindowMs) {
      return;
    }
    lastMaximizeAt = timestamp;
    reset();
    await options.onToggleMaximize();
  }

  async function handleMouseDown(event: DragBarMouseEventLike): Promise<void> {
    if (event.button !== 0 || isInteractiveDragTarget(event.target)) {
      return;
    }

    const timestamp = now();
    const isFallbackDoubleClick =
      lastClickAt > 0
      && timestamp - lastClickAt <= doubleClickWindowMs
      && isWithinJitter(lastClickX, lastClickY, event.clientX, event.clientY);
    const isDoubleClick = event.detail >= 2 || isFallbackDoubleClick;

    if (isDoubleClick) {
      lastClickAt = 0;
      if (options.isMacOS()) {
        // macOS 原生双击标题栏在 mouseup 时执行缩放，若期间移开鼠标则取消（对应 Tauri #8306）。
        pendingMacMaximize = { x: event.clientX, y: event.clientY };
        event.preventDefault();
        return;
      }
      event.preventDefault();
      await triggerToggleMaximize(timestamp);
      return;
    }

    pendingMacMaximize = null;
    lastClickAt = timestamp;
    lastClickX = event.clientX;
    lastClickY = event.clientY;
    event.preventDefault();
    await options.onStartDragging();
  }

  async function handleMouseUp(event: DragBarMouseEventLike): Promise<void> {
    if (event.button !== 0 || !pendingMacMaximize) {
      return;
    }

    const origin = pendingMacMaximize;
    pendingMacMaximize = null;

    if (
      isInteractiveDragTarget(event.target)
      || !isWithinJitter(origin.x, origin.y, event.clientX, event.clientY)
    ) {
      return;
    }

    await triggerToggleMaximize(now());
  }

  async function handleDoubleClick(event: DragBarMouseEventLike): Promise<void> {
    if (event.button !== 0 || isInteractiveDragTarget(event.target)) {
      return;
    }
    event.preventDefault();
    await triggerToggleMaximize(now());
  }

  return {
    handleMouseDown,
    handleMouseUp,
    handleDoubleClick,
    reset,
  };
}
