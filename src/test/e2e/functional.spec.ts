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

test('时间线放大层和删除确认只关闭最上层，取消不删除记录', async ({ page }) => {
  await page.goto('/#/timeline?date=2026-07-28');
  await page.locator('.timeline-entry').first().click();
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
