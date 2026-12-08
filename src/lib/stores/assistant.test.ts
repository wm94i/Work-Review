import test from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';
import { assistantStore, hydratePersistedMessage } from './assistant.ts';

test.afterEach(() => assistantStore.reset());

test('删除操作跨调用互斥，失败释放且旧完成回调不能释放或完成新操作', () => {
  const first = assistantStore.beginDeletingConversation(7);
  assert.ok(first);
  assert.equal(assistantStore.beginDeletingConversation(7), null);
  assert.equal(assistantStore.beginDeletingConversation(8), null);
  assistantStore.finishDeletingConversation(first, false);
  const retry = assistantStore.beginDeletingConversation(7);
  assert.ok(retry);
  assert.notEqual(retry, first);
  assistantStore.finishDeletingConversation(first, true);
  assert.equal(get(assistantStore).deletingConversation, retry);
  assert.deepEqual(get(assistantStore).deletedConversationIds, []);
  assistantStore.finishDeletingConversation(retry, true);
  assert.equal(get(assistantStore).deletingConversation, null);
  assert.deepEqual(get(assistantStore).deletedConversationIds, [7]);
  assert.equal(assistantStore.beginDeletingConversation(7), null);
});

test('发送期间不开始删除，删除结果不改变后来会话的请求和消息', () => {
  assistantStore.beginSending('request');
  assert.equal(assistantStore.beginDeletingConversation(7), null);
  assistantStore.finishSending('request');
  const operation = assistantStore.beginDeletingConversation(7);
  assert.ok(operation);
  assistantStore.setConversation(8, [{ role: 'user', content: '新会话' }]);
  assistantStore.beginSending('new-request');
  const snapshot = get(assistantStore);
  assistantStore.finishDeletingConversation(operation, true);
  assert.equal(get(assistantStore).conversationId, 8);
  assert.equal(get(assistantStore).messages, snapshot.messages);
  assert.equal(get(assistantStore).sendingRequestId, 'new-request');
});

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
