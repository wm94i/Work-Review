import { test, expect } from 'playwright/test';
import type { Page } from 'playwright/test';
import { installTauriMock } from '../../../scripts/capture-readme-pages.ts';

type NativeCall = { command: string; args: Record<string, unknown> };
declare global {
  interface Window {
    __UI_NATIVE_CALLS__: NativeCall[];
  }
}

let pageErrors: string[] = [];

test.beforeEach(async ({ context, page, baseURL }, info) => {
  pageErrors = [];
  page.on('pageerror', error => pageErrors.push(error.message));
  await installTauriMock(context, 'zh-CN', info.project.name === 'dark' ? 'dark' : 'light');
  await context.route('**/*', route => {
    const url = new URL(route.request().url());
    return url.origin === baseURL || ['data:', 'blob:'].includes(url.protocol)
      ? route.continue()
      : route.abort();
  });
  await page.clock.install({ time: new Date('2026-07-28T10:30:00+08:00') });
  await page.goto('/');
  await expect(page.locator('.overview-editorial-shell')).toBeVisible();
  await page.evaluate(async () => {
    const fallback = window.__TAURI_INTERNALS__.invoke;
    const collection = await fallback('get_overview_domains') as { domains: Record<string, unknown>[] };
    collection.domains[0].semantic_category = '未知活动';
    collection.domains[0].page_count = 20;
    collection.domains[0].urls = Array.from({ length: 20 }, (_, index) => ({
      url: `https://github.com/example/work-review/issues/${index + 1}`,
      duration: 60,
    }));
    window.__UI_NATIVE_CALLS__ = [];
    const canvas = document.createElement('canvas');
    canvas.width = 1200;
    canvas.height = 750;
    const context = canvas.getContext('2d');
    if (!context) throw new Error('Screenshot fixture canvas unavailable');
    context.fillStyle = '#334155';
    context.fillRect(0, 0, canvas.width, canvas.height);
    window.__README_CAPTURE_SCREENSHOT_BASE64__ = canvas.toDataURL('image/jpeg').split(',')[1];
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      window.__UI_NATIVE_CALLS__.push({ command, args });
      if (command === 'get_overview_domain_detail') {
        const domain = collection.domains.find(item => item.domain === args.domain);
        if (!domain) throw new Error('Unknown domain fixture');
        return { ...domain, browser_sources: [{ browser_name: 'Google Chrome', duration: domain.duration, page_count: domain.page_count }] };
      }
      if (command === 'set_domain_semantic_rule') {
        const domain = collection.domains.find(item => item.domain === args.domain);
        if (!domain) throw new Error('Unknown domain update');
        domain.semantic_category = args.semanticCategory;
        return 2;
      }
      if (command === 'get_overview_domains') return { domains: collection.domains, total_count: collection.domains.length };
      if (['get_projects', 'list_projects', 'list_agent_runs', 'list_personal_skills', 'list_agent_routines', 'list_mcp_client_servers'].includes(command)) return [];
      if (command === 'resolve_activity_project') return null;
      return fallback(command, args);
    };
  });
});

test.afterEach(() => {
  expect(pageErrors).toEqual([]);
});

test('MCP 配置复制使用桌面数据库文件名，开关后仍保持一致', async ({ page }) => {
  await page.goto('/#/settings');
  await page.locator('[data-settings-nav="node"]').click();
  const panel = page.locator('[data-settings-section="node"]');
  await expect(panel.locator('pre')).toContainText('/workreview.db');
  await page.evaluate(() => {
    Object.defineProperty(navigator, 'clipboard', {
      configurable: true,
      value: { writeText: async (text: string) => { document.body.dataset.copiedMcpConfig = text; } },
    });
  });
  await panel.getByRole('button', { name: '复制配置', exact: true }).click();
  const copied = await page.evaluate(() => JSON.parse(document.body.dataset.copiedMcpConfig || '{}'));
  expect(copied.mcpServers['work-review'].env.WORK_REVIEW_DB_PATH).toBe(
    '/Users/demo/Library/Application Support/Work Review/workreview.db',
  );
  const toggle = panel.getByRole('switch', { name: 'MCP Server', exact: true });
  await toggle.click();
  await expect(panel.locator('pre')).toHaveCount(0);
  await expect(toggle).toBeEnabled();
  await toggle.click();
  await expect(panel.locator('pre')).toContainText('/workreview.db');
});

test('关于页离线时保留缓存手动发布页，网络恢复后重新检查安装状态', async ({ page }) => {
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    let checks = 0;
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === 'check_github_update') {
        window.__UI_NATIVE_CALLS__.push({ command, args });
        checks += 1;
        if (checks === 2) throw new Error('network down');
        return {
          currentVersion: '1.2.3', latestVersion: '1.2.4', available: checks < 4,
          autoUpdateReady: true, prerelease: false,
          releaseUrl: 'https://github.com/wm94i/Work-Review/releases/tag/v1.2.4',
          body: '- 合成更新说明', source: 'github.com',
        };
      }
      if (command === 'get_runtime_platform') return 'windows';
      if (command === 'plugin:shell|open') {
        window.__UI_NATIVE_CALLS__.push({ command, args });
        return null;
      }
      return invoke(command, args);
    };
  });
  await page.goto('/#/about');
  await page.getByRole('button', { name: '检查更新', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: '更新并重启', exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: '稍后再说', exact: true }).first().click();
  await page.goto('/#/settings');
  await page.goto('/#/about');
  await page.getByRole('button', { name: /更新 v1\.2\.4/ }).click();
  await dialog.getByRole('button', { name: '我知道了', exact: true }).click();
  await expect(dialog.getByRole('button', { name: '打开发布页', exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: '更新并重启', exact: true })).toHaveCount(0);
  await dialog.getByRole('button', { name: '打开发布页', exact: true }).click();
  await expect(dialog).toHaveCount(0);
  await page.getByRole('button', { name: /更新 v1\.2\.4/ }).click();
  await expect(dialog.getByRole('button', { name: '更新并重启', exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: '稍后再说', exact: true }).first().click();
  await page.getByRole('button', { name: /更新 v1\.2\.4/ }).click();
  await expect(page.getByRole('button', { name: '检查更新', exact: true })).toBeVisible();
  await expect(dialog).toHaveCount(0);
  const calls = await page.evaluate(() => window.__UI_NATIVE_CALLS__);
  expect(calls.filter(call => call.command === 'check_github_update')).toHaveLength(4);
  expect(calls.filter(call => call.command === 'plugin:shell|open')).toEqual([
    { command: 'plugin:shell|open', args: { path: 'https://github.com/wm94i/Work-Review/releases/tag/v1.2.4', with: undefined } },
  ]);
  expect(calls.some(call => ['download_and_install_github_update', 'quit_app_for_update'].includes(call.command))).toBe(false);
});

test('助手删除等待跨页面生效，迟到结果不清除新会话且回答仍持久化', async ({ page }) => {
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    let deleted = false;
    const deletion = new Promise<void>(resolve => window.addEventListener('finish-test-deletion', () => resolve(), { once: true }));
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (['list_assistant_conversations', 'get_assistant_messages', 'delete_assistant_conversation', 'create_assistant_conversation', 'chat_work_assistant', 'append_assistant_round'].includes(command)) {
        window.__UI_NATIVE_CALLS__.push({ command, args });
        if (command === 'list_assistant_conversations') return deleted ? [] : [{ id: 7, title: '待删除合成会话', messageCount: 1 }];
        if (command === 'get_assistant_messages') return [{ role: 'user', content: '原会话问题' }];
        if (command === 'delete_assistant_conversation') { await deletion; deleted = true; return null; }
        if (command === 'create_assistant_conversation') return 20;
        if (command === 'chat_work_assistant') return { answer: '新会话完整回答', usedAi: false };
        return null;
      }
      return invoke(command, args);
    };
  });
  await page.goto('/#/ask');
  await page.getByRole('button', { name: '历史会话', exact: true }).click();
  const history = page.getByRole('dialog', { name: '历史会话', exact: true });
  await history.getByRole('button', { name: /待删除合成会话/ }).click();
  await expect(page.locator('.ask-chat-scroll')).toContainText('原会话问题');
  await page.getByRole('button', { name: '历史会话', exact: true }).click();
  await history.getByRole('button', { name: '删除会话', exact: true }).click();
  await expect(history.getByRole('button', { name: '删除会话', exact: true })).toBeDisabled();
  await page.keyboard.press('Escape');
  await page.locator('textarea').fill('不得写入待删除会话');
  await expect(page.getByRole('button', { name: '发送消息', exact: true })).toBeDisabled();
  await page.locator('textarea').press('Enter');
  await page.goto('/#/settings');
  await page.goto('/#/ask');
  await page.locator('textarea').fill('重进仍不得写入待删除会话');
  await expect(page.getByRole('button', { name: '发送消息', exact: true })).toBeDisabled();
  expect(await page.evaluate(() => window.__UI_NATIVE_CALLS__.some(call => call.command === 'chat_work_assistant'))).toBe(false);
  await page.getByRole('button', { name: '新对话', exact: true }).click();
  await page.locator('textarea').fill('新会话问题');
  await page.getByRole('button', { name: '发送消息', exact: true }).click();
  await expect(page.locator('.ask-chat-scroll')).toContainText('新会话完整回答');
  await page.evaluate(() => window.dispatchEvent(new Event('finish-test-deletion')));
  await expect.poll(() => page.evaluate(() => JSON.parse(localStorage.getItem('work-review-assistant-state') || '{}').conversationId)).toBe(20);
  await expect(page.locator('.ask-chat-scroll')).toContainText('新会话问题');
  await expect(page.locator('.ask-chat-scroll')).toContainText('新会话完整回答');
  const rounds = await page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'append_assistant_round'));
  expect(rounds).toHaveLength(1);
  expect(rounds[0].args).toMatchObject({ conversationId: 20, question: '新会话问题', answer: '新会话完整回答' });
});

test('助手旧消息迁移迟到时只导入原快照，不改变新会话后续追问归属', async ({ page }) => {
  await page.evaluate(() => localStorage.setItem('work-review-assistant-state', JSON.stringify({
    messages: [{ role: 'user', content: '旧问题' }, { role: 'assistant', content: '旧回答' }],
    conversationId: null, selectedModelId: '__basic__', hasUserSelectedModel: true,
  })));
  await page.reload();
  await expect(page.locator('.overview-editorial-shell')).toBeVisible();
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__UI_NATIVE_CALLS__ = [];
    let creates = 0;
    const migration = new Promise<void>(resolve => window.addEventListener('finish-test-migration', () => resolve(), { once: true }));
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (['create_assistant_conversation', 'append_assistant_message', 'append_assistant_round', 'chat_work_assistant'].includes(command)) {
        window.__UI_NATIVE_CALLS__.push({ command, args });
        if (command === 'create_assistant_conversation') {
          if (++creates === 1) { await migration; return 10; }
          return 20;
        }
        if (command === 'chat_work_assistant') return { answer: '新会话回答', usedAi: false };
        return null;
      }
      return invoke(command, args);
    };
  });
  await page.goto('/#/ask');
  await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'create_assistant_conversation').length)).toBe(1);
  await page.getByRole('button', { name: '新对话', exact: true }).click();
  await page.locator('textarea').fill('新问题');
  await page.getByRole('button', { name: '发送消息', exact: true }).click();
  await expect(page.locator('.ask-chat-scroll')).toContainText('新会话回答');
  await page.evaluate(() => window.dispatchEvent(new Event('finish-test-migration')));
  await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'append_assistant_message').length)).toBe(2);
  await page.locator('textarea').fill('追问');
  await page.getByRole('button', { name: '发送消息', exact: true }).click();
  await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'append_assistant_round').length)).toBe(2);
  const calls = await page.evaluate(() => window.__UI_NATIVE_CALLS__);
  expect(calls.filter(call => call.command === 'append_assistant_message').map(call => [call.args.conversationId, call.args.content])).toEqual([[10, '旧问题'], [10, '旧回答']]);
  expect(calls.filter(call => call.command === 'append_assistant_round').map(call => call.args.conversationId)).toEqual([20, 20]);
  await expect(page.locator('.ask-chat-scroll')).not.toContainText('旧问题');
});

async function prepareLegacyMigration(
  page: Page,
  options: { pauseAt: 'create' | 'append-1' | 'append-2'; failAt?: 'create' | 'append-2'; delaySwitch?: boolean },
) {
  await page.evaluate(() => localStorage.setItem('work-review-assistant-state', JSON.stringify({
    messages: [{ role: 'user', content: '待迁移问题' }, { role: 'assistant', content: '待迁移回答' }],
    conversationId: null, selectedModelId: '__basic__', hasUserSelectedModel: true,
  })));
  await page.reload();
  await expect(page.locator('.overview-editorial-shell')).toBeVisible();
  await page.evaluate(({ pauseAt, failAt, delaySwitch }) => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__UI_NATIVE_CALLS__ = [];
    let creates = 0;
    let appends = 0;
    let failedAppend = false;
    let imported = false;
    let deleted = false;
    const migration = new Promise<void>(resolve => window.addEventListener('finish-test-migration', () => resolve(), { once: true }));
    const switching = new Promise<void>(resolve => window.addEventListener('finish-test-switch', () => resolve(), { once: true }));
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (['list_assistant_conversations', 'get_assistant_messages', 'delete_assistant_conversation', 'create_assistant_conversation', 'append_assistant_message', 'append_assistant_round', 'chat_work_assistant'].includes(command)) {
        window.__UI_NATIVE_CALLS__.push({ command, args });
        if (command === 'list_assistant_conversations') {
          if (!imported) return [];
          return [
            ...(!deleted ? [{ id: 10, title: '导入的历史对话', messageCount: appends }] : []),
            { id: 30, title: '目标会话', messageCount: 1 },
          ];
        }
        if (command === 'create_assistant_conversation') {
          if (args.title !== '导入的历史对话') return 20;
          if (++creates === 1 && failAt === 'create') {
            document.body.dataset.legacyImportFailed = 'true';
            throw new Error('synthetic create failure');
          }
          if (pauseAt === 'create') await migration;
          imported = true;
          return 10;
        }
        if (command === 'append_assistant_message') {
          if (failAt === 'append-2' && appends === 1 && !failedAppend) {
            failedAppend = true;
            document.body.dataset.legacyImportFailed = 'true';
            throw new Error('synthetic append failure');
          }
          if (pauseAt === `append-${appends + 1}`) await migration;
          appends += 1;
          if (appends === 2) document.body.dataset.legacyImportComplete = 'true';
          return null;
        }
        if (command === 'get_assistant_messages') {
          if (delaySwitch) await switching;
          return [{ role: 'user', content: '目标会话原消息' }];
        }
        if (command === 'delete_assistant_conversation') { deleted = true; return null; }
        if (command === 'chat_work_assistant') return { answer: '追问完整回答', usedAi: false };
        return null;
      }
      return invoke(command, args);
    };
  }, options);
}

async function waitForLegacyImportPause(page: Page, pauseAt: 'create' | 'append-1' | 'append-2') {
  const command = pauseAt === 'create' ? 'create_assistant_conversation' : 'append_assistant_message';
  const count = pauseAt === 'append-2' ? 2 : 1;
  await expect.poll(() => page.evaluate(command => window.__UI_NATIVE_CALLS__.filter(call => call.command === command).length, command)).toBe(count);
}

async function leaveAndReturnToAsk(page: Page) {
  const lists = await page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'list_assistant_conversations').length);
  await page.goto('/#/settings');
  await expect(page.locator('.ask-workbench-shell')).toHaveCount(0);
  await page.goto('/#/ask');
  await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'list_assistant_conversations').length)).toBeGreaterThan(lists);
}

async function finishLegacyImport(page: Page) {
  await page.evaluate(() => window.dispatchEvent(new Event('finish-test-migration')));
  await expect.poll(() => page.evaluate(() => document.body.dataset.legacyImportComplete)).toBe('true');
}

for (const pauseAt of ['create', 'append-1', 'append-2'] as const) {
  for (const completion of ['before-remount', 'after-remount'] as const) {
    test(`助手迁移 ${pauseAt} 卸载后 ${completion} 完成，重挂载复用同一导入且追问写回同 ID`, async ({ page }) => {
      await prepareLegacyMigration(page, { pauseAt });
      await page.goto('/#/ask');
      await waitForLegacyImportPause(page, pauseAt);
      await page.goto('/#/settings');
      await expect(page.locator('.ask-workbench-shell')).toHaveCount(0);
      if (completion === 'before-remount') await finishLegacyImport(page);
      await page.goto('/#/ask');
      await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'list_assistant_conversations').length)).toBeGreaterThanOrEqual(2);
      if (completion === 'after-remount') await finishLegacyImport(page);
      await expect(page.locator('.ask-workbench-shell .page-title-copy')).toContainText('导入的历史对话');
      await page.locator('textarea').fill('重挂载后的追问');
      await page.getByRole('button', { name: '发送消息', exact: true }).click();
      await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'append_assistant_round').length)).toBe(1);
      const calls = await page.evaluate(() => window.__UI_NATIVE_CALLS__);
      expect(calls.filter(call => call.command === 'create_assistant_conversation')).toHaveLength(1);
      expect(calls.filter(call => call.command === 'append_assistant_message').map(call => [call.args.conversationId, call.args.content])).toEqual([[10, '待迁移问题'], [10, '待迁移回答']]);
      expect(calls.find(call => call.command === 'append_assistant_round')?.args).toMatchObject({
        conversationId: 10, question: '重挂载后的追问', answer: '追问完整回答',
      });
      await expect(page.locator('.ask-chat-scroll')).toContainText('待迁移问题');
      await expect(page.locator('.ask-chat-scroll')).toContainText('追问完整回答');
    });
  }
}

for (const action of ['new', 'send', 'switch', 'delete'] as const) {
  test(`助手重挂载等待原迁移时 ${action}，迟到导入不得绑定用户已改变的上下文`, async ({ page }) => {
    await prepareLegacyMigration(page, { pauseAt: 'append-2', delaySwitch: action === 'switch' });
    await page.goto('/#/ask');
    await waitForLegacyImportPause(page, 'append-2');
    await leaveAndReturnToAsk(page);
    if (action === 'new') {
      await page.getByRole('button', { name: '新对话', exact: true }).click();
      await expect(page.locator('.ask-chat-scroll')).not.toContainText('待迁移问题');
    } else if (action === 'send') {
      await page.locator('textarea').fill('导入仍在途时发送');
      await page.getByRole('button', { name: '发送消息', exact: true }).click();
      await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'append_assistant_round').length)).toBe(1);
    } else {
      await page.getByRole('button', { name: '历史会话', exact: true }).click();
      const history = page.getByRole('dialog', { name: '历史会话', exact: true });
      if (action === 'switch') {
        await history.getByRole('button', { name: /目标会话/ }).click();
        await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'get_assistant_messages').length)).toBe(1);
      } else {
        await history.locator('.ask-history-item').filter({ hasText: '导入的历史对话' }).getByRole('button', { name: '删除会话', exact: true }).click();
        await expect(history.locator('.ask-history-item').filter({ hasText: '导入的历史对话' })).toHaveCount(0);
        await page.keyboard.press('Escape');
      }
    }
    await finishLegacyImport(page);
    await expect(page.locator('.ask-workbench-shell .page-title-copy')).not.toContainText('导入的历史对话');
    if (action === 'switch') {
      await page.evaluate(() => window.dispatchEvent(new Event('finish-test-switch')));
      await expect(page.locator('.ask-chat-scroll')).toContainText('目标会话原消息');
    }
    if (action === 'delete') await leaveAndReturnToAsk(page);
    await page.locator('textarea').fill('上下文改变后的追问');
    await page.getByRole('button', { name: '发送消息', exact: true }).click();
    await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'append_assistant_round').length)).toBe(action === 'send' ? 2 : 1);
    const rounds = await page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'append_assistant_round'));
    expect(rounds.map(call => call.args.conversationId)).toEqual(action === 'send' ? [20, 20] : [action === 'switch' ? 30 : 20]);
    const imports = await page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'create_assistant_conversation' && call.args.title === '导入的历史对话'));
    expect(imports).toHaveLength(1);
  });
}

for (const failAt of ['create', 'append-2'] as const) {
  test(`助手迁移 ${failAt} 失败后重挂载可重试，不重复已成功的创建或写入`, async ({ page }) => {
    await prepareLegacyMigration(page, { pauseAt: 'append-2', failAt });
    await page.goto('/#/ask');
    await expect.poll(() => page.evaluate(() => document.body.dataset.legacyImportFailed)).toBe('true');
    await leaveAndReturnToAsk(page);
    await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'append_assistant_message').length)).toBe(failAt === 'create' ? 2 : 3);
    await finishLegacyImport(page);
    await expect(page.locator('.ask-workbench-shell .page-title-copy')).toContainText('导入的历史对话');
    const calls = await page.evaluate(() => window.__UI_NATIVE_CALLS__);
    expect(calls.filter(call => call.command === 'create_assistant_conversation')).toHaveLength(failAt === 'create' ? 2 : 1);
    expect(calls.filter(call => call.command === 'append_assistant_message').map(call => [call.args.conversationId, call.args.content])).toEqual(
      failAt === 'create'
        ? [[10, '待迁移问题'], [10, '待迁移回答']]
        : [[10, '待迁移问题'], [10, '待迁移回答'], [10, '待迁移回答']],
    );
  });
}

async function domainSaveCount(page: Page): Promise<number> {
  return page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'set_domain_semantic_rule').length);
}

test('网站分类的二次确认可点击，取消保留编辑，确认只保存一次', async ({ page }) => {
  await page.locator('.overview-domain-row').filter({ hasText: 'github.com' }).click();
  const trigger = page.getByRole('button', { name: '修改分类', exact: true });
  await trigger.click();
  const picker = page.getByRole('dialog', { name: '修改分类', exact: true });
  await picker.locator('.overview-semantic-option').filter({ hasText: '休息娱乐' }).click();
  await picker.getByRole('button', { name: '保存', exact: true }).click();
  const confirm = page.getByRole('dialog', { name: '修改网站语义分类', exact: true });
  await expect(confirm).toBeInViewport({ ratio: 1 });
  await confirm.getByRole('button', { name: '取消', exact: true }).click();
  await expect(picker).toBeVisible();
  expect(await domainSaveCount(page)).toBe(0);
  await picker.getByRole('button', { name: '保存', exact: true }).click();
  await confirm.getByRole('button', { name: '确认修改', exact: true }).click();
  await expect(picker).toBeHidden();
  expect(await domainSaveCount(page)).toBe(1);
  expect(await page.evaluate(() => window.__UI_NATIVE_CALLS__.find(call => call.command === 'set_domain_semantic_rule')?.args)).toEqual({
    domain: 'github.com', semanticCategory: '休息娱乐', syncHistory: true,
  });
  await expect(trigger).toBeFocused();
});

for (const [styleIndex, style] of ['a', 'b', 'c'].entries()) {
  test(`时间线 ${style.toUpperCase()} 风格页头在正常与窄窗口滚动后保持可操作`, async ({ page }, info) => {
    await page.evaluate(() => {
      const invoke = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
        if (command === 'get_timeline') {
          const activities = await invoke(command, args) as Record<string, unknown>[];
          return Array.from({ length: 4 }, (_, batch) => activities.map(activity => ({
            ...activity, id: Number(activity.id) + batch * 1000,
          }))).flat();
        }
        if (['plugin:dialog|save', 'plugin:dialog|message', 'export_timeline_json'].includes(command)) {
          window.__UI_NATIVE_CALLS__.push({ command, args });
          if (command === 'plugin:dialog|save') return '/synthetic/timeline-2026-07-28.json';
          if (command === 'plugin:dialog|message') return 'No';
          return args.targetPath;
        }
        return invoke(command, args);
      };
    });
    await page.getByRole('link', { name: '设置', exact: true }).click();
    await page.locator('.settings-style-option').nth(styleIndex).click();
    await expect(page.locator(`.app-shell.ui-style-${style}`)).toBeVisible();
    await page.getByRole('link', { name: '时间线', exact: true }).click();
    await expect(page.locator('.timeline-entry')).toHaveCount(24);

    const scroll = page.locator('.app-shell-main-scroll');
    const header = page.locator('.timeline-page-header');
    const date = header.locator('.localized-date-picker > button');
    const refresh = header.getByRole('button', { name: '刷新', exact: true });
    const exportButton = header.getByRole('button', { name: '导出时间线 JSON', exact: true });
    const scrollTo = async (top: number) => {
      await scroll.evaluate((element, top) => element.scrollTo({ top, behavior: 'instant' }), top);
      await expect.poll(() => scroll.evaluate(element => element.scrollTop)).toBe(top);
    };

    let wideHeaderHeight = 0;
    for (const viewport of [{ width: 1280, height: 900 }, { width: 480, height: 700 }]) {
      await page.setViewportSize(viewport);
      await scrollTo(0);
      const initialHeader = (await header.boundingBox())!;
      if (viewport.width === 1280) wideHeaderHeight = initialHeader.height;
      else expect(initialHeader.height).toBeGreaterThan(wideHeaderHeight);
      const initialEntry = (await page.locator('.timeline-entry').first().boundingBox())!;
      let headerImage: Buffer | undefined;
      for (const top of [240, 640]) {
        await scrollTo(top);
        await expect(header).toBeInViewport({ ratio: 1 });
        const bounds = (await header.boundingBox())!;
        expect(Math.abs(bounds.y - initialHeader.y)).toBeLessThan(1);
        expect(Math.abs(bounds.height - initialHeader.height)).toBeLessThan(1);
        const entry = (await page.locator('.timeline-entry').first().boundingBox())!;
        expect(Math.abs(initialEntry.y - entry.y - top)).toBeLessThan(1);
        expect(await header.evaluate(element => {
          const bounds = element.getBoundingClientRect();
          const scrollBounds = element.closest('.app-shell-main-scroll')!.getBoundingClientRect();
          const board = document.querySelector('.timeline-editorial-board')!.getBoundingClientRect();
          const windowbarBottom = document.querySelector('.app-shell-windowbar')!.getBoundingClientRect().bottom;
          const points = [
            [bounds.left + bounds.width / 2, Math.max(scrollBounds.top, windowbarBottom) + 1],
            [board.left, bounds.top + bounds.height / 2],
            [board.right - 1, bounds.top + bounds.height / 2],
          ];
          return points.every(([x, y]) => element.contains(document.elementFromPoint(x, y)))
            && Array.from(element.querySelectorAll('button')).every(button => {
              const rect = button.getBoundingClientRect();
              return button.contains(document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2));
            });
        })).toBe(true);
        const scrollBounds = (await scroll.boundingBox())!;
        const image = await page.screenshot({
          animations: 'disabled',
          clip: { x: bounds.x, y: scrollBounds.y, width: bounds.width, height: bounds.y + bounds.height - scrollBounds.y },
        });
        if (headerImage) expect(image.equals(headerImage), '滚动列表不得透过页头及上方留白').toBe(true);
        headerImage = image;
      }
      await page.screenshot({ path: info.outputPath(`timeline-${style}-${viewport.width}.png`) });
    }

    await date.click();
    const calendar = page.locator('body > .localized-date-picker__popover');
    await expect(calendar).toBeInViewport({ ratio: 1 });
    await calendar.getByRole('button', { name: '27', exact: true }).click();
    await expect(calendar).toBeHidden();
    await expect(date).toContainText('2026/07/27');
    await expect(page.getByText('该日期暂无活动记录', { exact: true })).toBeVisible();
    await expect(exportButton).toBeDisabled();
    await date.click();
    await calendar.getByRole('button', { name: '今天', exact: true }).click();
    await expect(date).toContainText('2026/07/28');
    await expect(page.locator('.timeline-entry')).toHaveCount(24);
    await scrollTo(640);

    await header.getByRole('button', { name: '清理记录', exact: true }).click();
    const cleanup = page.getByRole('dialog', { name: '清理活动记录', exact: true });
    await expect(cleanup).toBeInViewport({ ratio: 1 });
    await cleanup.getByRole('button', { name: '按时间段删除', exact: true }).click();
    await expect(cleanup.locator('input[type="time"]')).toHaveCount(2);
    await cleanup.getByRole('button', { name: '删除当天记录', exact: true }).click();
    await cleanup.getByRole('button', { name: '删除当天记录', exact: true }).last().click();
    const confirm = page.getByRole('dialog', { name: '删除当天全部记录', exact: true });
    await expect(confirm).toBeInViewport({ ratio: 1 });
    await confirm.getByRole('button', { name: '取消', exact: true }).click();
    await expect(confirm).toBeHidden();
    await expect(cleanup).toBeVisible();
    await cleanup.getByRole('button', { name: '关闭', exact: true }).click();
    await expect(cleanup).toBeHidden();
    expect(await page.evaluate(() => window.__UI_NATIVE_CALLS__.some(call => call.command.startsWith('delete_activit')))).toBe(false);
    await expect.poll(() => scroll.evaluate(element => element.scrollTop)).toBe(640);

    const loads = await page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'get_timeline').length);
    await refresh.click();
    await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'get_timeline').length)).toBeGreaterThan(loads);
    await expect(page.locator('.timeline-entry')).toHaveCount(24);
    await scrollTo(640);
    await exportButton.click();
    await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.filter(call => call.command === 'export_timeline_json'))).toEqual([
      { command: 'export_timeline_json', args: { date: '2026-07-28', targetPath: '/synthetic/timeline-2026-07-28.json', includeOcr: false } },
    ]);
    await expect(exportButton).toBeEnabled();
    await expect.poll(() => scroll.evaluate(element => element.scrollTop)).toBe(640);
  });
}

test('时间线放大层和删除确认只关闭最上层，取消不删除记录', async ({ page }) => {
  await page.goto('/#/timeline?date=2026-07-28');
  await page.locator('.timeline-entry').last().scrollIntoViewIfNeeded();
  await page.locator('.timeline-entry').last().click();
  const detail = page.locator('.timeline-detail-drawer');
  await expect(detail).toBeVisible();
  const imageButton = detail.locator('button:has(.timeline-detail-preview-image)');
  await imageButton.click();
  const zoom = page.locator('.timeline-detail-lightbox');
  await expect(zoom).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(zoom.getByRole('button')).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(zoom).toBeHidden();
  await expect(imageButton).toBeFocused();
  await detail.locator('.timeline-detail-delete').click();
  const confirm = page.getByRole('dialog').filter({ has: page.locator('#confirm-dialog-title') });
  await expect(confirm).toBeInViewport({ ratio: 1 });
  await page.keyboard.press('Escape');
  await expect(confirm).toBeHidden();
  await expect(detail).toBeVisible();
  await detail.locator('.timeline-detail-delete').click();
  await confirm.getByRole('button', { name: '取消', exact: true }).click();
  await expect(detail).toBeVisible();
  expect(await page.evaluate(() => window.__UI_NATIVE_CALLS__.some(call => call.command === 'delete_activity'))).toBe(false);
});

test('时间线旧路径图标损坏时可换用同应用的新路径图标', async ({ page }) => {
  const newSrc = await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    const canvas = document.createElement('canvas');
    canvas.width = 32;
    canvas.height = 32;
    const src = canvas.toDataURL('image/png');
    const broken = 'a'.repeat(104);
    const oldPath = '/old/codeblocks';
    const newPath = '/new/codeblocks';
    const ready = new Promise<void>(resolve => {
      window.addEventListener('release-timeline-icon', () => resolve(), { once: true });
    });
    document.addEventListener('error', event => {
      if (event.target instanceof HTMLImageElement && event.target.src.endsWith(broken)) {
        document.body.dataset.testBrokenIcon = 'true';
      }
    }, true);
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === 'get_timeline') {
        const [activity] = await invoke(command, args) as Record<string, unknown>[];
        return [
          { ...activity, app_name: 'Code::Blocks', executable_path: oldPath, window_title: '旧安装路径' },
          { ...activity, id: 9000, app_name: 'Code::Blocks', executable_path: newPath, window_title: '新安装路径' },
        ];
      }
      if (command === 'get_app_icon' && args.executablePath === oldPath) return broken;
      if (command === 'get_app_icon' && args.executablePath === newPath) {
        await ready;
        return src.split(',')[1];
      }
      return invoke(command, args);
    };
    return src;
  });

  await page.goto('/#/timeline?date=2026-07-28');
  const oldIcon = page.locator('.timeline-entry').filter({ hasText: '旧安装路径' }).locator('img.timeline-app-icon-image');
  await expect(page.locator('body')).toHaveAttribute('data-test-broken-icon', 'true');
  await expect(oldIcon).toHaveAttribute('src', /^data:image\/svg\+xml/);
  await page.evaluate(() => window.dispatchEvent(new Event('release-timeline-icon')));
  await expect(oldIcon).toHaveAttribute('src', newSrc);
  await expect.poll(() => oldIcon.evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(32);
});

test('助手抽屉覆盖整个窗口并约束焦点，关闭后返回入口', async ({ page }) => {
  await page.goto('/#/ask');
  for (const name of ['助手扩展', '历史会话']) {
    const trigger = page.getByRole('button', { name, exact: true });
    await trigger.click();
    const drawer = page.getByRole('dialog', { name, exact: true });
    await expect(drawer).toBeVisible();
    const overlay = await drawer.locator('..').boundingBox();
    const viewport = page.viewportSize();
    expect(overlay).not.toBeNull();
    expect(overlay?.x).toBe(0);
    expect(overlay?.y).toBe(0);
    expect(overlay?.width).toBe(viewport?.width);
    expect(overlay?.height).toBe(viewport?.height);
    expect(await drawer.evaluate(element => getComputedStyle(element).backgroundColor)).not.toBe('rgba(0, 0, 0, 0)');
    const buttons = drawer.getByRole('button');
    await buttons.first().focus();
    await page.keyboard.press('Shift+Tab');
    await expect(buttons.last()).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(buttons.first()).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(drawer).toBeHidden();
    await expect(trigger).toBeFocused();
  }
});

test('外观设置切换 A/B/C 三套界面风格应立刻产生明显视觉层次与密度变化', async ({ page }) => {
  await page.goto('/#/settings');
  const styleButtons = page.locator('.settings-style-option');
  await expect(styleButtons).toHaveCount(3);

  const readMetrics = () => page.evaluate(() => {
    const shell = document.querySelector('.app-shell')!;
    const ambient = document.querySelector('.app-shell-ambient')!;
    const sidebar = document.querySelector('.app-shell-sidebar-frame')!;
    const mainFrame = document.querySelector('.app-shell-main-frame')!;
    const card = document.querySelector('.settings-card')!;
    return {
      shellClass: shell.className,
      ambientDisplay: getComputedStyle(ambient).display,
      sidebarWidth: Math.round(sidebar.getBoundingClientRect().width),
      frameRadius: parseFloat(getComputedStyle(mainFrame).borderTopLeftRadius),
      cardRadius: parseFloat(getComputedStyle(card).borderTopLeftRadius),
      cardShadow: getComputedStyle(card).boxShadow,
      cardPaddingTop: parseFloat(getComputedStyle(card).paddingTop),
    };
  });

  // 切换到 A：专业清爽（平直小圆角、零阴影、隐藏氛围光晕）
  await styleButtons.nth(0).click();
  await expect(page.locator('.app-shell.ui-style-a')).toBeVisible();
  const styleA = await readMetrics();

  // 切换到 B：柔和层次（大圆角、氛围光晕开启、柔和阴影、舒展留白）
  await styleButtons.nth(1).click();
  await expect(page.locator('.app-shell.ui-style-b')).toBeVisible();
  const styleB = await readMetrics();

  // 切换到 C：紧凑数据（窄侧栏、更紧凑的卡片内边距）
  await styleButtons.nth(2).click();
  await expect(page.locator('.app-shell.ui-style-c')).toBeVisible();
  const styleC = await readMetrics();

  expect(styleA.ambientDisplay).toBe('none');
  expect(styleA.cardShadow).toBe('none');
  expect(styleB.ambientDisplay).not.toBe('none');
  expect(styleB.cardShadow).not.toBe('none');
  expect(styleB.frameRadius).toBeGreaterThan(styleA.frameRadius + 6);
  expect(styleB.cardRadius).toBeGreaterThan(styleA.cardRadius + 4);
  expect(styleB.sidebarWidth).toBeGreaterThan(styleC.sidebarWidth + 20);
  expect(styleB.cardPaddingTop).toBeGreaterThan(styleC.cardPaddingTop + 4);
});

test('时间线搜索覆盖首屏外的记录，详情区分本次与累计，清除筛选恢复原页', async ({ page }) => {
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === 'get_timeline' || command === 'get_activity') {
        const [base] = await invoke('get_timeline', { date: '2026-07-28' }) as Record<string, unknown>[];
        const rows = Array.from({ length: 13 }, (_, i) => ({
          ...base, id: i + 1, timestamp: Number(base.timestamp) - 100 * i,
          app_name: 'Code', browser_url: null, screenshot_path: '', duration: 900,
          window_title: i === 12 ? 'QZ-7315' : `工作记录 ${i}`,
        }));
        if (command === 'get_activity') return { ...rows[12], duration: 300 };
        const filtered = args.query ? rows.filter(row => row.window_title.toLowerCase().includes(String(args.query).toLowerCase())) : rows;
        return filtered.slice(Number(args.offset), Number(args.offset) + Number(args.limit));
      }
      return invoke(command, args);
    };
  });
  await page.goto('/#/timeline');
  const entries = page.locator('.timeline-entry');
  await expect(entries).toHaveCount(12);
  const search = page.getByRole('searchbox');
  await search.fill('qz-7315');
  await expect(entries).toHaveCount(1);
  await expect(entries.first()).toContainText('QZ-7315');
  await entries.first().click();
  await expect(page.locator('.timeline-detail-meta-item').filter({ hasText: '本次' })).toContainText(/本次.*5.*累计.*15/);
  await page.keyboard.press('Escape');
  await search.fill('');
  await expect(entries).toHaveCount(12);
});

test('跨日实时活动及刷新后的详情只显示所选日的时长', async ({ page }) => {
  await page.goto('/#/timeline');
  await expect(page.locator('.timeline-entry').first()).toBeVisible();
  await page.evaluate(async () => {
    const api = window.__TAURI_INTERNALS__;
    const invoke = api.invoke;
    const [base] = await invoke('get_timeline', { date: '2026-07-28' }) as Record<string, unknown>[];
    const activity = { ...base, id: 9010, app_name: 'NightEditor', browser_url: null, screenshot_path: '',
      window_title: '跨日笔记', duration: 300, timestamp: Date.parse('2026-07-28T00:02:00+08:00') / 1000 };
    api.invoke = async (command, args = {}) => command === 'get_activity' ? activity : invoke(command, args);
    for (const { command, args } of window.__UI_NATIVE_CALLS__) {
      if (command === 'plugin:event|listen' && args.event === 'screenshot-taken') {
        api.runCallback(Number(args.handler), { event: args.event, payload: activity });
      }
    }
  });
  const entry = page.locator('.timeline-entry').filter({ hasText: '跨日笔记' });
  await expect(entry).toContainText('2分钟');
  await entry.click();
  await expect(page.locator('.timeline-detail-header-meta')).toContainText('2分钟');
});

test('清理当天记录后立即打开日报不应显示已失效的正文', async ({ page }) => {
  await page.goto('/#/report');
  await expect(page.locator('.report-sheet-content')).toContainText('重点进展');
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    let deleted = false;
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === 'delete_activities_by_date') {
        deleted = true;
        return { deleted: 1, removed_screenshots: 0, failed_screenshot_paths: ['screenshots/day/a.jpg'] };
      }
      if (deleted && command === 'get_saved_report') return null;
      return invoke(command, args);
    };
  });
  await page.goto('/#/timeline');
  await page.getByRole('button', { name: '清理记录', exact: true }).click();
  const cleanup = page.getByRole('dialog', { name: '清理活动记录' });
  await cleanup.getByRole('button', { name: '删除当天记录' }).last().click();
  await expect(page.getByRole('dialog', { name: '删除当天全部记录' })).toContainText(/保留.*时长.*OCR/);
  await page.getByRole('button', { name: '确认删除', exact: true }).click();
  await expect(page.getByText(/已清理 2026-07-28 的 1 条记录.*1 个路径删除失败/)).toBeVisible();
  await page.goto('/#/report');
  await expect(page.getByText('今日暂无日报', { exact: true })).toBeVisible();
  await expect(page.locator('.report-sheet-content')).toHaveCount(0);
});

test('延迟保存编辑只更新原日期，不能覆盖已经切换的日报', async ({ page }) => {
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === 'update_report_content') {
        window.__UI_NATIVE_CALLS__.push({ command, args });
        await new Promise<void>(resolve => window.addEventListener('finish-save', () => resolve(), { once: true }));
        return null;
      }
      if (command === 'get_saved_report' && args.date === '2026-07-27') {
        const base = await invoke(command, { ...args, date: '2026-07-28' }) as object;
        return { ...base, date: args.date, content: '## 昨日记录\n只属于 27 日' };
      }
      return invoke(command, args);
    };
  });
  await page.goto('/#/report');
  await page.locator('.report-sheet-content button[title="编辑"]').first().click();
  const editor = page.getByRole('dialog', { name: '编辑', exact: true });
  await editor.getByRole('textbox').fill('## 手工批注\n只属于 28 日');
  await editor.getByRole('button', { name: '保存' }).click();
  await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.find(c => c.command === 'update_report_content')?.args.date)).toBe('2026-07-28');
  await editor.locator('.modal-footer button').first().click();
  await page.getByRole('button', { name: '上一天' }).click();
  const body = page.locator('.report-sheet-content');
  await expect(body).toContainText('只属于 27 日');
  await page.evaluate(() => window.dispatchEvent(new Event('finish-save')));
  await expect(body).not.toContainText('只属于 28 日');
  await expect(body).toContainText('只属于 27 日');
});

test('迁移失败或选择当前目录的别名时不提示成功或引导清理', async ({ page }) => {
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    let attempts = 0;
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === 'plugin:dialog|open') return '/synthetic/alias';
      if (command === 'plugin:dialog|message') return 'Yes';
      if (command === 'get_data_dir') return '/synthetic/current';
      if (command === 'change_data_dir') {
        if (++attempts === 1) throw new Error('保存数据目录偏好失败');
        return { dataDir: '/synthetic/current', copiedFiles: 0, message: '数据目录未变化' };
      }
      return invoke(command, args);
    };
  });
  await page.goto('/#/settings');
  await page.locator('[data-settings-nav="storage"]').click();
  const change = page.getByRole('button', { name: '更改位置' });
  await change.click();
  await expect(page.getByText(/迁移失败:/)).toBeVisible();
  await expect(page.getByText('旧目录待清理')).toHaveCount(0);
  await change.click();
  await expect(page.getByText('已是当前数据目录')).toBeVisible();
  await expect(page.getByText('数据目录已更新')).toHaveCount(0);
  await expect(page.getByText('旧目录待清理')).toHaveCount(0);
});

test('迁移成功后只允许清理后端返回的原目录', async ({ page }) => {
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    let dir = '/synthetic/old';
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === 'plugin:dialog|open') return '/synthetic/new';
      if (command === 'plugin:dialog|message') return 'Yes';
      if (command === 'get_data_dir') return dir;
      if (command === 'change_data_dir') {
        const oldDataDir = dir;
        dir = '/synthetic/new';
        return { dataDir: dir, oldDataDir, copiedFiles: 1 };
      }
      if (command === 'cleanup_old_data_dir') {
        window.__UI_NATIVE_CALLS__.push({ command, args });
        return { removedEntries: 1, preservedEntries: [] };
      }
      return invoke(command, args);
    };
  });
  await page.goto('/#/settings');
  await page.locator('[data-settings-nav="storage"]').click();
  await page.getByRole('button', { name: '更改位置' }).click();
  await expect(page.getByText('/synthetic/new', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: '清理旧目录' }).click({ timeout: 5000 });
  await expect(page.getByText('旧目录已清理')).toBeVisible();
  expect(await page.evaluate(() => window.__UI_NATIVE_CALLS__.find(c => c.command === 'cleanup_old_data_dir')?.args.targetDir)).toBe('/synthetic/old');
});

test('清理历史说明保留日期，截图删除失败不能报全部成功', async ({ page }) => {
  await page.evaluate(() => {
    const invoke = window.__TAURI_INTERNALS__.invoke;
    window.__TAURI_INTERNALS__.invoke = async (command, args = {}) => {
      if (command === 'plugin:dialog|message') {
        window.__UI_NATIVE_CALLS__.push({ command, args });
        return 'Yes';
      }
      if (command === 'clear_old_activities') {
        return { deleted_activities: 3, deleted_screenshots: 0, failed_screenshot_paths: ['screenshots/day/a.jpg'] };
      }
      return invoke(command, args);
    };
  });
  await page.goto('/#/settings');
  await page.locator('[data-settings-nav="storage"]').click();
  await page.getByRole('button', { name: '清理历史', exact: true }).click();
  await expect.poll(() => page.evaluate(() => window.__UI_NATIVE_CALLS__.find(c => c.command === 'plugin:dialog|message')?.args.message)).toContain('保留今天和昨天');
  await expect(page.getByText(/1 个路径删除失败/)).toBeVisible();
  await expect(page.getByText('清理完成', { exact: true })).toHaveCount(0);
});

test('已编辑的日报重新生成前要求确认，取消后保留正文', async ({ page }) => {
  await page.goto('/#/report');
  await page.locator('.report-sheet-content button[title="编辑"]').first().click();
  const editor = page.getByRole('dialog', { name: '编辑', exact: true });
  await editor.getByRole('textbox').fill('## 工作记录\n线下拜访客户');
  await editor.getByRole('button', { name: '保存' }).click();
  await expect(page.locator('.report-sheet-content')).toContainText('线下拜访客户');
  await page.getByRole('button', { name: /重新生成/ }).first().click();
  const confirm = page.getByRole('dialog').filter({ hasText: '覆盖' });
  await confirm.getByRole('button', { name: '取消' }).click();
  await expect(page.locator('.report-sheet-content')).toContainText('线下拜访客户');
  expect(await page.evaluate(() => window.__UI_NATIVE_CALLS__.some(c => c.command === 'generate_report'))).toBe(false);
});
