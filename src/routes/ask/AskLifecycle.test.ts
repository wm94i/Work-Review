import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { runInNewContext } from 'node:vm';
import ts from 'typescript';
import { get } from 'svelte/store';
import { assistantStore } from '../../lib/stores/assistant.ts';
import { buildHistoryPayload } from './historyPayload.ts';
import { createRequestEventGate } from './requestEventGate.ts';
import { settlePendingSteps } from './streamEvent.ts';

const source = await readFile(new URL('./Ask.svelte', import.meta.url), 'utf8');

// 执行组件中的实际代码，而不是在测试中重写修复后的取值逻辑。
function evaluate(code: string, context: Record<string, unknown>) {
  return runInNewContext(ts.transpileModule(code, {
    compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.None },
  }).outputText, context);
}

const persistRound = source.match(/  async function persistRound\([\s\S]*?\n  \}/)?.[0];
const completion = source.match(/      \/\/ 事件优先：[\s\S]*?(?=    \} catch \(e\) \{)/)?.[0];
const stopCurrentRequest = source.match(/  async function stopCurrentRequest\(\) \{[\s\S]*?\n  \}/)?.[0];
assert.ok(persistRound && completion && stopCurrentRequest, '应找到实际持久化、请求完成与停止代码');
assert.equal(typeof window, 'undefined', '仅在 Node 内存环境测试，不访问用户 localStorage');

const mounted: Array<{ destroy: () => void }> = [];
let legacyMessageImports = new WeakMap<object, Promise<number>>();
let legacyMessageImportRetries = new WeakMap<object, () => Promise<number>>();
test.afterEach(() => {
  mounted.splice(0).forEach((component) => component.destroy());
  assistantStore.reset();
  legacyMessageImports = new WeakMap();
  legacyMessageImportRetries = new WeakMap();
});

for (const initialContent of ['', '部分回答']) {
  for (const streamSettled of [false, true]) {
    test(`切页解除订阅后持久化完整终态：旧内容=${JSON.stringify(initialContent)}，done=${streamSettled}`, async () => {
      assistantStore.reset();
      const assistantMessageId = 'background-answer';
      assistantStore.appendMessage({
        id: assistantMessageId,
        role: 'assistant',
        content: initialContent,
        streaming: true,
      });
      assistantStore.beginSending(assistantMessageId);
      let assistantState = get(assistantStore);
      const unsubscribe = assistantStore.subscribe((state) => { assistantState = state; });
      unsubscribe(); // onDestroy：只解除订阅，后台请求继续。

      const fullContent = '部分回答，以及后台生成的完整结论。';
      const step = { tool: 'search_memory', label: '检索', status: 'done' as const, ok: true, hits: 2, digest: '完整摘要' };
      assistantStore.updateMessageById(assistantMessageId, (message) => ({
        ...message,
        ...(streamSettled ? { content: fullContent, streaming: false } : {}),
        steps: [step],
      }));
      // 另一条消息不能被误当成本轮终态；读取必须按稳定 ID 定位。
      assistantStore.appendMessage({ id: 'other-answer', role: 'assistant', content: '其他回答' });
      assert.equal(assistantState.messages[0].content, initialContent, '卸载后的局部快照确实已过期');

      const writes: Array<{ command: string; args: Record<string, unknown> }> = [];
      await evaluate(`${persistRound}\n(async () => {\n${completion}\n})()`, {
        get, assistantStore, assistantState, assistantMessageId, streamSettled,
        convId: 7,
        trimmed: '问题',
        answer: { answer: fullContent, usedAi: true, modelName: 'test-model' },
        t: (key: string) => key,
        invoke: async (command: string, args: Record<string, unknown>) => { writes.push({ command, args }); },
      });

      assert.deepEqual(writes.map(({ command }) => command), ['append_assistant_round']);
      assert.equal(writes[0].args.conversationId, 7);
      assert.equal(writes[0].args.question, '问题');
      assert.equal(writes[0].args.answer, fullContent);
      assert.equal(writes[0].args.modelName, 'test-model');
      assert.deepEqual(JSON.parse(String(writes[0].args.toolDigest)), [
        { tool: 'search_memory', label: '检索', ok: true, hits: 2, digest: '完整摘要' },
      ]);
    });
  }
}

test('两轮问答先保存再解锁，重载后仍可继续追问', async () => {
  const restoreMessage = source.match(/  function storedMessageToUiMessage\([\s\S]*?\n  \}/)?.[0];
  assert.ok(restoreMessage);
  const stored: Array<Record<string, unknown>> = [];
  const saveRound = evaluate(`${persistRound}\n(async (assistantMessageId, trimmed, answer) => {\n${completion}\n})`, {
    get, assistantStore, streamSettled: false, convId: 7,
    t: (key: string) => key,
    invoke: async (command: string, round: Record<string, unknown>) => {
      assert.equal(command, 'append_assistant_round');
      await new Promise<void>((resolve) => setImmediate(resolve));
      stored.push(
        { role: 'user', content: round.question },
        { role: 'assistant', content: round.answer, toolDigest: round.toolDigest, modelName: round.modelName },
      );
    },
  }) as (id: string, question: string, answer: Record<string, unknown>) => Promise<void>;
  const history = [
    { role: 'user', content: '本月有哪些工作模式值得保持？' },
    { role: 'assistant', content: '本月记录了 10 分钟开发。' },
    { role: 'user', content: '依据呢？' },
    { role: 'assistant', content: '依据是本月的开发活动统计。' },
  ];
  for (const [round, offset] of [0, 2].entries()) {
    const id = `saved-answer-${round}`;
    assistantStore.appendMessage({ id, role: 'assistant', content: '', streaming: true });
    await saveRound(id, history[offset].content, {
      answer: history[offset + 1].content,
      reasoning_content: '模型推理不得进入会话',
      usedAi: true,
      modelName: 'test-model',
    });
    assert.equal(stored.length, offset + 2, '保存完成后才能提交下一轮');
  }
  const restored = evaluate(`${restoreMessage}\nstored.map(storedMessageToUiMessage);`, { stored });
  assert.deepEqual(buildHistoryPayload(restored), history);
});

test('返回新组件后停止使用 store 最新请求 ID，无请求时不调用取消', async () => {
  assistantStore.reset();
  const cancelled: string[] = [];
  const stop = evaluate(`${stopCurrentRequest}\nstopCurrentRequest;`, {
    get, assistantStore,
    activeSendingRequestId: null, // 新组件的局部变量尚未发起过请求。
    invoke: async (command: string, args: { requestId: string }) => {
      assert.equal(command, 'cancel_assistant_request');
      cancelled.push(args.requestId);
    },
  }) as () => Promise<void>;

  assistantStore.beginSending('background-request');
  await stop();
  assistantStore.finishSending('background-request');
  await stop();
  assistantStore.beginSending('next-request');
  await stop();
  assert.deepEqual(cancelled, ['background-request', 'next-request']);
});

test('旧组件超时仍只取消自身请求，不误取消 store 中的后续请求', async () => {
  assistantStore.reset();
  assistantStore.beginSending('new-request');
  const cancelled: string[] = [];
  await evaluate(`${stopCurrentRequest}\nstopCurrentRequest();`, {
    get, assistantStore,
    activeSendingRequestId: 'old-request',
    invoke: async (_command: string, args: { requestId: string }) => { cancelled.push(args.requestId); },
  });
  assert.deepEqual(cancelled, ['old-request']);
});

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

const flush = () => new Promise<void>((resolve) => setImmediate(resolve));
type IpcArgs = Record<string, unknown>;

// 运行实际组件函数、store 订阅和 onDestroy；只替换 IPC 与 DOM 调度。
function mountAsk(handler?: (command: string, args: IpcArgs) => unknown, scroll = async () => {}) {
  const names = [
    'clearDeletedConversation', 'isConversationUnavailable', 'clearConversation',
    'loadConversations', 'storedMessageToUiMessage', 'switchConversation',
    'deleteConversation', 'ensureConversation', 'persistRound',
    'migrateLegacyMessagesIfNeeded', 'submitQuestion', 'stopCurrentRequest',
  ];
  const functions = names.map((name) => {
    const code = source.match(new RegExp(`  (?:async )?function ${name}\\([\\s\\S]*?\\n  \\}`))?.[0];
    assert.ok(code, `应执行实际函数 ${name}`);
    return code;
  }).join('\n');
  const subscription = source.match(/    unsubscribeAssistant = assistantStore.subscribe\([\s\S]*?\n    \}\);/)?.[0];
  const destruction = source.match(/  onDestroy\(\(\) => \{[\s\S]*?\n  \}\);/)?.[0];
  assert.ok(subscription && destruction);
  const calls: Array<{ command: string; args: IpcArgs }> = [];
  let destroy = () => {};
  const context: Record<string, unknown> = {
    get, assistantStore, legacyMessageImports, legacyMessageImportRetries, buildHistoryPayload, createRequestEventGate, settlePendingSteps,
    assistantState: get(assistantStore), destroyed: false, switchConvSeq: 0,
    activeSendingRequestId: null, pendingAutoScrollRaf: null, unsubscribeAssistant: () => {},
    conversations: [], showConversationList: false, selectedModelId: '__basic__',
    BASIC_ASSISTANT_MODEL_ID: '__basic__', input: '', error: null, stickToBottom: true,
    streamRenderState: new Map(), currentLocale: 'zh-CN', composer: null,
    t: (key: string) => key, console: { warn() {} },
    resizeComposer() {}, refreshStarterPrompts() {}, refreshDynamicPrompts() {},
    tick: async () => {}, scrollToBottom: scroll,
    Channel: class { onmessage: unknown; },
    handleStreamEvent: () => false, getSelectedModelConfig: () => null,
    assistantTimeoutMs: () => 122000, withTimeout: (promise: Promise<unknown>) => promise,
    formatUserError: (error: unknown) => String(error),
    onDestroy: (callback: () => void) => { destroy = callback; },
    invoke: async (command: string, args: IpcArgs = {}) => {
      calls.push({ command, args });
      const result = handler?.(command, args);
      if (result !== undefined) return result;
      switch (command) {
        case 'create_assistant_conversation': return 20;
        case 'list_assistant_conversations': return [];
        case 'get_assistant_messages': return [{ role: 'user', content: `stored-${args.conversationId}` }];
        case 'chat_work_assistant': return { answer: '新回答', usedAi: false };
        case 'delete_assistant_conversation':
        case 'append_assistant_message':
        case 'append_assistant_round':
        case 'cancel_assistant_request': return;
        default: throw new Error(`Unexpected IPC: ${command}`);
      }
    },
  };
  for (const key of ['messages', 'sending', 'conversationId']) {
    Object.defineProperty(context, key, { get: () => (context.assistantState as Record<string, unknown>)[key] });
  }
  const api = evaluate(`${functions}\n${subscription}\n${destruction}\n({ ${names.join(', ')} });`, context) as {
    clearConversation(): Promise<void>;
    switchConversation(id: number): Promise<void>;
    deleteConversation(id: number): Promise<void>;
    migrateLegacyMessagesIfNeeded(): Promise<void>;
    submitQuestion(question: string): Promise<void>;
    stopCurrentRequest(): Promise<void>;
    persistRound(id: number, question: string, message: unknown): Promise<void>;
  };
  const component = { ...api, calls, context, destroy: () => destroy() };
  mounted.push(component);
  return component;
}

function legacyContext() {
  assistantStore.setConversation(null, [
    { id: 'legacy-user', role: 'user', content: '旧问题' },
    { id: 'legacy-assistant', role: 'assistant', content: '旧回答', modelName: 'old-model' },
  ]);
}

function commands(component: ReturnType<typeof mountAsk>, command: string) {
  return component.calls.filter((call) => call.command === command);
}

test('删除等待期间关闭抽屉后不能发送、切回待删除会话或重复删除；成功后可发送新会话', async () => {
  assistantStore.setConversation(7, [{ role: 'user', content: '原会话' }]);
  const deletion = deferred<void>();
  const component = mountAsk((command) => command === 'delete_assistant_conversation' ? deletion.promise : undefined);
  const pending = component.deleteConversation(7);
  component.context.showConversationList = false; // Escape 只关闭抽屉，不释放全局操作。
  const original = get(assistantStore).messages;
  await component.submitQuestion('不能写入已删除会话');
  await component.switchConversation(7);
  await component.deleteConversation(7);
  assert.equal(get(assistantStore).messages, original);
  assert.equal(commands(component, 'chat_work_assistant').length, 0);
  assert.equal(commands(component, 'get_assistant_messages').length, 0);
  assert.equal(commands(component, 'delete_assistant_conversation').length, 1);
  deletion.resolve();
  await pending;
  assert.equal(get(assistantStore).conversationId, null);
  assert.equal(get(assistantStore).messages.length, 0);
  await component.switchConversation(7); // 旧抽屉行也不能重新绑定已删除 ID。
  await component.submitQuestion('新问题');
  assert.equal(commands(component, 'append_assistant_round')[0].args.conversationId, 20);
  assert.equal(get(assistantStore).messages.length, 2);
});

for (const remount of [false, true]) {
  test(`删除等待期间新建并发送，迟到删除不能清除新轮消息（重进=${remount}）`, async () => {
    assistantStore.setConversation(7, [{ role: 'user', content: '旧会话' }]);
    const deletion = deferred<void>();
    const answer = deferred<{ answer: string }>();
    const handler = (command: string) => {
      if (command === 'delete_assistant_conversation') return deletion.promise;
      if (command === 'chat_work_assistant') return answer.promise;
    };
    const old = mountAsk(handler);
    const pending = old.deleteConversation(7);
    if (remount) old.destroy();
    const current = remount ? mountAsk(handler) : old;
    if (remount) {
      await current.submitQuestion('重进仍须等待删除');
      await current.deleteConversation(7);
      assert.equal(current.calls.length, 0, '全局锁跨卸载存活');
    }
    await current.clearConversation();
    const sending = current.submitQuestion('新会话问题');
    await flush();
    const snapshot = get(assistantStore);
    assert.equal(snapshot.sending, true);
    deletion.resolve();
    await pending;
    assert.equal(get(assistantStore).conversationId, 20);
    assert.equal(get(assistantStore).messages, snapshot.messages);
    assert.equal(snapshot.messages.length, 2);
    answer.resolve({ answer: '新会话完整回答' });
    await sending;
    assert.equal(commands(current, 'append_assistant_round')[0].args.question, '新会话问题');
    assert.equal(commands(current, 'append_assistant_round')[0].args.answer, '新会话完整回答');
  });
}

test('删除期间切到不同 ID 保持原有行为，不清除或串写目标会话', async () => {
  assistantStore.setConversation(7, [{ role: 'user', content: '旧会话' }]);
  const deletion = deferred<void>();
  const component = mountAsk((command) => command === 'delete_assistant_conversation' ? deletion.promise : undefined);
  const pending = component.deleteConversation(7);
  await component.switchConversation(8);
  await component.submitQuestion('会话8的问题');
  const snapshot = get(assistantStore).messages;
  deletion.resolve();
  await pending;
  assert.equal(get(assistantStore).conversationId, 8);
  assert.equal(get(assistantStore).messages, snapshot);
  assert.equal(commands(component, 'append_assistant_round')[0].args.conversationId, 8);
});

for (const remountBeforeCompletion of [false, true]) {
  test(`卸载时删除成功，由活组件清理已删除原上下文（提前重进=${remountBeforeCompletion}）`, async () => {
    assistantStore.setConversation(7, [{ role: 'user', content: '旧会话' }]);
    const deletion = deferred<void>();
    const old = mountAsk((command) => command === 'delete_assistant_conversation' ? deletion.promise : undefined);
    const pending = old.deleteConversation(7);
    old.destroy();
    let current = remountBeforeCompletion ? mountAsk() : null;
    deletion.resolve();
    await pending;
    if (!current) {
      assert.equal(get(assistantStore).conversationId, 7, '旧组件不直接清全局视图');
      current = mountAsk();
    }
    assert.equal(get(assistantStore).conversationId, null);
    await current.submitQuestion('重进后的新问题');
    assert.equal(commands(current, 'append_assistant_round')[0].args.conversationId, 20);
  });
}

for (const remount of [false, true]) {
  test(`删除失败释放全局状态，保留原消息，既可发送也可重试删除（重进=${remount}）`, async () => {
    assistantStore.setConversation(7, [{ role: 'user', content: '原会话' }]);
    const deletion = deferred<void>();
    let attempt = 0;
    const handler = (command: string) => {
      if (command === 'delete_assistant_conversation' && ++attempt === 1) return deletion.promise;
    };
    const old = mountAsk(handler);
    const original = get(assistantStore).messages;
    const pending = old.deleteConversation(7);
    if (remount) old.destroy();
    const component = remount ? mountAsk(handler) : old;
    deletion.reject(new Error('delete failed'));
    await pending;
    assert.equal(get(assistantStore).deletingConversation, null);
    assert.equal(get(assistantStore).messages, original);
    await component.submitQuestion('失败后仍可继续');
    assert.equal(commands(component, 'append_assistant_round')[0].args.conversationId, 7);
    await component.deleteConversation(7);
    assert.equal(attempt, 2);
    assert.equal(get(assistantStore).conversationId, null);
  });
}

for (const pauseAt of ['create', 'append-1', 'append-2']) {
  for (const action of ['new', 'send', 'switch', 'unmount', 'normal']) {
    test(`旧缓存迁移在 ${pauseAt} 等待时 ${action}：只导入快照，不覆盖后来上下文`, async () => {
      legacyContext();
      const original = get(assistantStore).messages;
      const pause = deferred<number | void>();
      let appends = 0;
      const component = mountAsk((command, args) => {
        if (command === 'create_assistant_conversation' && args.title === 'ask.importedConversation') {
          return pauseAt === 'create' ? pause.promise : 10;
        }
        if (command === 'append_assistant_message' && pauseAt === `append-${++appends}`) return pause.promise;
      });
      const pending = component.migrateLegacyMessagesIfNeeded();
      let reattachment: Promise<void> | undefined;
      await flush();
      if (action === 'new') {
        await component.clearConversation();
        await component.submitQuestion('会话B的问题');
      } else if (action === 'send') {
        await component.submitQuestion('在原旧缓存上继续追问');
      } else if (action === 'switch') {
        await component.switchConversation(30);
      } else if (action === 'unmount') {
        component.destroy();
        const next = mountAsk();
        reattachment = next.migrateLegacyMessagesIfNeeded();
        assert.equal(commands(next, 'create_assistant_conversation').length, 0, '重进不重复导入');
      }
      const snapshot = get(assistantStore);
      pause.resolve(pauseAt === 'create' ? 10 : undefined);
      await pending;
      await reattachment;
      assert.equal(get(assistantStore).conversationId, action === 'normal' || action === 'unmount' ? 10 : snapshot.conversationId);
      assert.equal(get(assistantStore).messages, snapshot.messages);
      const imported = commands(component, 'append_assistant_message');
      assert.deepEqual(imported.map(({ args }) => [args.conversationId, args.content]), [[10, '旧问题'], [10, '旧回答']]);
      if (action === 'normal') {
        assert.equal(get(assistantStore).messages, original);
        await component.submitQuestion('迁移后问题');
        assert.equal(commands(component, 'append_assistant_round')[0].args.conversationId, 10);
      } else if (action === 'new' || action === 'send') {
        await component.submitQuestion('后续问题仍写B');
        assert.deepEqual(commands(component, 'append_assistant_round').map(({ args }) => args.conversationId), [20, 20]);
      } else if (action === 'unmount') {
        await mountAsk().migrateLegacyMessagesIfNeeded();
        assert.equal(get(assistantStore).conversationId, 10, '存活的新组件应复用原快照的导入结果');
      }
    });
  }
}

for (const action of ['send', 'switch']) {
  test(`迁移完成时 ${action} 仍在首个 IPC 等待，不能趁消息快照未变绑定旧 ID`, async () => {
    legacyContext();
    const migration = deferred<number>();
    const interaction = deferred<unknown>();
    const component = mountAsk((command, args) => {
      if (command === 'create_assistant_conversation') {
        return args.title === 'ask.importedConversation' ? migration.promise : interaction.promise;
      }
      if (command === 'get_assistant_messages') return interaction.promise;
    });
    const pending = component.migrateLegacyMessagesIfNeeded();
    const snapshot = get(assistantStore).messages;
    const changing = action === 'send' ? component.submitQuestion('发送中') : component.switchConversation(30);
    migration.resolve(10);
    await pending;
    assert.equal(get(assistantStore).conversationId, null);
    assert.equal(get(assistantStore).messages, snapshot);
    interaction.resolve(action === 'send' ? 20 : [{ role: 'user', content: '目标消息' }]);
    await changing;
    assert.equal(get(assistantStore).conversationId, action === 'send' ? 20 : 30);
  });
}

test('迁移期间消息快照被替换，即使会话 ID 仍为 null 也不能绑定旧导入', async () => {
  legacyContext();
  const creation = deferred<number>();
  const component = mountAsk((command) => command === 'create_assistant_conversation' ? creation.promise : undefined);
  const pending = component.migrateLegacyMessagesIfNeeded();
  assistantStore.setMessages([{ role: 'user', content: '另一份未绑定消息' }]);
  const snapshot = get(assistantStore).messages;
  creation.resolve(10);
  await pending;
  assert.equal(get(assistantStore).conversationId, null);
  assert.equal(get(assistantStore).messages, snapshot);
});

for (const stage of ['create', 'scroll']) {
  test(`发送在 ${stage} 等待阶段提前停止仍使用同一请求身份，且不能被删除打断`, async () => {
    const pause = deferred<number>();
    const component = mountAsk(
      (command) => command === 'create_assistant_conversation' && stage === 'create' ? pause.promise : undefined,
      stage === 'scroll' ? async () => { await pause.promise; } : undefined,
    );
    const pending = component.submitQuestion('提前停止');
    await flush();
    const requestId = get(assistantStore).sendingRequestId;
    assert.ok(requestId);
    await component.stopCurrentRequest();
    await component.deleteConversation(20);
    assert.equal(commands(component, 'delete_assistant_conversation').length, 0);
    assert.equal(commands(component, 'chat_work_assistant').length, 0);
    assert.equal(commands(component, 'cancel_assistant_request')[0].args.requestId, requestId);
    assert.equal(get(assistantStore).sending, true);
    pause.resolve(20);
    await pending;
    assert.equal(commands(component, 'chat_work_assistant')[0].args.requestId, requestId);
    assert.equal(get(assistantStore).sending, false);
  });
}

test('chat_work_assistant 调用应透传 conversationId 以关联服务端 Agent Run 账本', () => {
  const invokeBlock = source.match(/invoke<AssistantAnswer>\('chat_work_assistant',\s*\{[\s\S]*?\}\)/)?.[0] ?? '';
  assert.ok(invokeBlock, '应找到 chat_work_assistant 调用');
  assert.match(invokeBlock, /\bconversationId:\s*convId\b/, '应透传当前会话 ID 给后端 Harness 账本');
});
