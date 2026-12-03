import test from 'node:test';
import assert from 'node:assert/strict';
import { hydratePersistedMessage } from './assistant.ts';

test('从缓存恢复中断消息时应收尾 streaming 与未完成的步骤确认', () => {
  const hydrated = hydratePersistedMessage({
    id: 'msg-1',
    role: 'assistant',
    content: '部分内容',
    streaming: true,
    steps: [
      { tool: 'search_memory', status: 'done', ok: true, hits: 3 },
      { tool: 'query_activities', status: 'running' },
      {
        tool: 'create_todo',
        status: 'running',
        confirmId: 'c-1',
        confirmStatus: 'pending',
      },
    ],
  });

  assert.equal(hydrated.streaming, false);
  assert.equal(hydrated.steps[0]?.status, 'done');
  assert.equal(hydrated.steps[0]?.ok, true);
  assert.equal(hydrated.steps[1]?.status, 'done');
  assert.equal(hydrated.steps[1]?.ok, false);
  assert.equal(hydrated.steps[2]?.status, 'done');
  assert.equal(hydrated.steps[2]?.ok, false);
  assert.equal(hydrated.steps[2]?.confirmStatus, 'denied');
});
