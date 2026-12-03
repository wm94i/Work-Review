import test from 'node:test';
import assert from 'node:assert/strict';

import {
  createWindowDragController,
  type DragBarMouseEventLike,
} from './windowDrag.ts';

function makeEvent(overrides: Partial<DragBarMouseEventLike> = {}): DragBarMouseEventLike {
  return {
    button: 0,
    detail: 1,
    clientX: 240,
    clientY: 12,
    target: { closest: () => null } as unknown as EventTarget,
    preventDefault: () => {},
    ...overrides,
  };
}

test('macOS double-click on top drag bar zooms on mouseup without re-entering startDragging', async () => {
  let clock = 1000;
  let dragCalls = 0;
  let maximizeCalls = 0;
  const controller = createWindowDragController({
    isMacOS: () => true,
    onStartDragging: () => {
      dragCalls += 1;
    },
    onToggleMaximize: () => {
      maximizeCalls += 1;
    },
    now: () => clock,
  });

  // First click starts dragging
  await controller.handleMouseDown(makeEvent({ detail: 1 }));
  assert.equal(dragCalls, 1);
  assert.equal(maximizeCalls, 0);

  // Second click with native detail === 2 (even > 350ms on macOS) skips startDragging and waits for mouseup
  clock += 420;
  await controller.handleMouseDown(makeEvent({ detail: 2, clientX: 242, clientY: 13 }));
  assert.equal(dragCalls, 1);
  assert.equal(maximizeCalls, 0);

  // Slight trackpad micro-jitter within 6px still triggers zoom on mouseup
  await controller.handleMouseUp(makeEvent({ detail: 2, clientX: 244, clientY: 14 }));
  assert.equal(maximizeCalls, 1);

  // Trailing dblclick event is deduplicated so window does not immediately un-zoom
  await controller.handleDoubleClick(makeEvent({ detail: 2 }));
  assert.equal(maximizeCalls, 1);
});

test('macOS double-click fallback handles reset clickCount (detail === 1) after performWindowDragWithEvent', async () => {
  let clock = 2000;
  let dragCalls = 0;
  let maximizeCalls = 0;
  const controller = createWindowDragController({
    isMacOS: () => true,
    onStartDragging: () => {
      dragCalls += 1;
    },
    onToggleMaximize: () => {
      maximizeCalls += 1;
    },
    now: () => clock,
  });

  await controller.handleMouseDown(makeEvent({ detail: 1, clientX: 300, clientY: 10 }));
  assert.equal(dragCalls, 1);

  clock += 380;
  await controller.handleMouseDown(makeEvent({ detail: 1, clientX: 302, clientY: 11 }));
  assert.equal(dragCalls, 1);
  assert.equal(maximizeCalls, 0);

  await controller.handleMouseUp(makeEvent({ detail: 1, clientX: 302, clientY: 11 }));
  assert.equal(maximizeCalls, 1);
});

test('macOS double-click cancels zoom if pointer moves away before mouseup', async () => {
  let clock = 3000;
  let maximizeCalls = 0;
  const controller = createWindowDragController({
    isMacOS: () => true,
    onStartDragging: () => {},
    onToggleMaximize: () => {
      maximizeCalls += 1;
    },
    now: () => clock,
  });

  await controller.handleMouseDown(makeEvent({ detail: 1, clientX: 200, clientY: 10 }));
  clock += 200;
  await controller.handleMouseDown(makeEvent({ detail: 2, clientX: 200, clientY: 10 }));
  await controller.handleMouseUp(makeEvent({ detail: 2, clientX: 240, clientY: 10 }));
  assert.equal(maximizeCalls, 0);
});

test('Windows and Linux double-click toggles maximize immediately on mousedown without duplicate dblclick', async () => {
  let clock = 4000;
  let dragCalls = 0;
  let maximizeCalls = 0;
  const controller = createWindowDragController({
    isMacOS: () => false,
    onStartDragging: () => {
      dragCalls += 1;
    },
    onToggleMaximize: () => {
      maximizeCalls += 1;
    },
    now: () => clock,
  });

  await controller.handleMouseDown(makeEvent({ detail: 1 }));
  assert.equal(dragCalls, 1);

  clock += 220;
  await controller.handleMouseDown(makeEvent({ detail: 2 }));
  assert.equal(dragCalls, 1);
  assert.equal(maximizeCalls, 1);

  await controller.handleDoubleClick(makeEvent({ detail: 2 }));
  assert.equal(maximizeCalls, 1);
});

test('ignores right clicks and interactive button targets inside windowbar', async () => {
  let dragCalls = 0;
  let maximizeCalls = 0;
  const controller = createWindowDragController({
    isMacOS: () => true,
    onStartDragging: () => {
      dragCalls += 1;
    },
    onToggleMaximize: () => {
      maximizeCalls += 1;
    },
  });

  await controller.handleMouseDown(makeEvent({ button: 2, detail: 2 }));
  await controller.handleMouseDown(
    makeEvent({
      detail: 2,
      target: { closest: (sel: string) => (sel.includes('button') ? {} : null) } as unknown as EventTarget,
    }),
  );
  await controller.handleDoubleClick(
    makeEvent({
      target: { closest: () => ({}) } as unknown as EventTarget,
    }),
  );

  assert.equal(dragCalls, 0);
  assert.equal(maximizeCalls, 0);
});
