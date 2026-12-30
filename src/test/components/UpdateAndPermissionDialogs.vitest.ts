import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
import * as transitions from 'svelte/transition';
import About from '../../routes/about/About.svelte';
import Ask from '../../routes/ask/Ask.svelte';
import { assistantStore } from '$lib/stores/assistant.ts';
import ConfirmDialog from '$lib/components/ConfirmDialog.svelte';
import { resolveConfirm } from '$lib/stores/confirm.ts';
import { runUpdateFlow, type GithubUpdateInfo } from '$lib/utils/updater.ts';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { setLocale } from '$lib/i18n/index.ts';
import Toast from '$lib/components/Toast.svelte';
import UpdateDialog from '$lib/components/UpdateDialog.svelte';
import MacPermissionGuideDialog from '$lib/components/MacPermissionGuideDialog.svelte';
import SettingsSystem from '../../routes/settings/components/SettingsSystem.svelte';
import { clearToast, showToast } from '$lib/stores/toast.ts';
import {
  applyUpdateProgress,
  beginUpdateInstall,
  openUpdateModal,
  resetUpdaterStore,
  setUpdateError,
  setUpdateRestartRequired,
  setAvailableUpdate,
  updaterStore,
} from '$lib/stores/updater.ts';

const invokeMock = vi.fn<(command: string, args?: unknown) => Promise<unknown>>();
const listenMock = vi.fn<(...args: unknown[]) => Promise<() => void>>(async () => () => {});
const relaunchMock = vi.fn<() => Promise<void>>(async () => {});
const openMock = vi.fn<(...args: unknown[]) => Promise<void>>(async () => {});

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string, args?: unknown) => invokeMock(command, args),
  Channel: class { onmessage?: (event: unknown) => void; },
}));

vi.mock('@tauri-apps/api/app', () => ({
  getVersion: async () => '1.2.3',
}));

vi.mock('@tauri-apps/api/event', () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

vi.mock('@tauri-apps/plugin-process', () => ({
  relaunch: () => relaunchMock(),
}));

vi.mock('@tauri-apps/plugin-shell', () => ({
  open: (...args: unknown[]) => openMock(...args),
}));

afterEach(() => {
  cleanup();
  clearToast();
  resetUpdaterStore();
  invokeMock.mockReset();
  listenMock.mockReset();
  listenMock.mockResolvedValue(() => {});
  relaunchMock.mockReset();
  openMock.mockReset();
  try {
    window.localStorage.clear();
  } catch {}
  try {
    window.sessionStorage.clear();
  } catch {}
});

describe('About explicit update checks with the real update flow and dialogs', () => {
  const checkUpdate = vi.fn<() => Promise<GithubUpdateInfo>>();
  const release = (autoUpdateReady = false, version = '1.2.4'): GithubUpdateInfo => ({
    currentVersion: '1.2.3',
    latestVersion: version,
    available: true,
    autoUpdateReady,
    prerelease: false,
    releaseUrl: `https://github.com/wm94i/Work-Review/releases/tag/v${version}`,
    body: '- Synthetic update notes',
    source: 'github.com',
  });

  beforeEach(() => {
    setLocale('en');
    checkUpdate.mockReset();
    invokeMock.mockImplementation(async (command) => {
      if (command === 'get_update_settings') {
        return { autoCheck: true, includePrerelease: false, lastCheckTime: 0, checkIntervalHours: 24 };
      }
      if (command === 'check_github_update') return checkUpdate();
      if (command === 'update_last_check_time') return null;
      if (command === 'get_runtime_platform') return 'windows';
      throw new Error(`Unexpected IPC: ${command}`);
    });
  });

  afterEach(() => {
    resolveConfirm(false);
    // 检查与通知交互不得悄悄下载安装、退出或重启。
    expect(relaunchMock).not.toHaveBeenCalled();
    expect(invokeMock.mock.calls.some(([command]) =>
      command === 'download_and_install_github_update' || command === 'quit_app_for_update',
    )).toBe(false);
  });

  it('rechecks a manual cached release after closing/remounting, then sees recovery and a newer release', async () => {
    const manual = release(false);
    const ready = release(true);
    const newer = release(true, '1.2.5');
    checkUpdate.mockResolvedValueOnce(manual).mockResolvedValueOnce(ready).mockResolvedValueOnce(newer);
    const about = render(About);
    render(UpdateDialog);

    await fireEvent.click(screen.getByRole('button', { name: 'Check for Updates' }));
    const openRelease = await screen.findByRole('button', { name: 'Open release page' });
    expect(screen.queryByRole('button', { name: 'Update & restart' })).toBeNull();
    // 保留手动发布页交互，关闭弹窗并不会清除有用的缓存。
    await fireEvent.click(openRelease);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(openMock).toHaveBeenCalledWith(manual.releaseUrl);
    expect(get(updaterStore).availableUpdate).toEqual(manual);

    about.unmount();
    render(About);
    await fireEvent.click(screen.getByRole('button', { name: 'Update v1.2.4' }));
    await screen.findByRole('button', { name: 'Update & restart' });
    expect(checkUpdate).toHaveBeenCalledTimes(2);
    expect(get(updaterStore).availableUpdate).toEqual(ready);

    await fireEvent.click(screen.getAllByRole('button', { name: 'Later' })[0]);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await fireEvent.click(screen.getByRole('button', { name: 'Update v1.2.4' }));
    await waitFor(() => expect(screen.getByRole('dialog').textContent).toContain('v1.2.5'));
    expect(checkUpdate).toHaveBeenCalledTimes(3);
    expect(get(updaterStore).availableUpdate).toEqual(newer);
  });

  it('clears a cached reminder only after a successful no-update response', async () => {
    setAvailableUpdate(release(true));
    checkUpdate.mockResolvedValue({ ...release(false, '1.2.3'), available: false });
    render(About);
    render(UpdateDialog);

    await fireEvent.click(screen.getByRole('button', { name: 'Update v1.2.4' }));
    await waitFor(() => expect(screen.getByRole('status').textContent).toBe('You are already on the latest version'));
    expect(checkUpdate).toHaveBeenCalledTimes(1);
    expect(get(updaterStore).availableUpdate).toBeNull();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByRole('button', { name: 'Check for Updates' })).toBeTruthy();
  });

  it.each([null, false, true])('reports failure without discarding the cache (%s) or claiming no update, and allows retry', async (cachedReadiness) => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const cached = cachedReadiness === null ? null : release(cachedReadiness);
    setAvailableUpdate(cached);
    checkUpdate.mockRejectedValueOnce(new Error('network down')).mockResolvedValueOnce(release(true));
    const { container } = render(About);
    render(UpdateDialog);
    render(ConfirmDialog);
    render(Toast);

    await fireEvent.click(screen.getByRole('button', { name: cached ? 'Update v1.2.4' : 'Check for Updates' }));
    const acknowledge = await screen.findByRole('button', { name: 'OK' });
    expect(container.querySelector('[role="status"]')?.textContent).toBe('Online update failed');
    expect(screen.queryByText('You are already on the latest version')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Update & restart' })).toBeNull();
    expect(get(updaterStore).availableUpdate).toEqual(cached);
    expect(get(updaterStore).modalOpen).toBe(false);
    await fireEvent.click(acknowledge);
    if (cached) {
      const manual = await screen.findByRole('button', { name: 'Open release page' });
      expect(screen.queryByRole('button', { name: 'Update & restart' })).toBeNull();
      expect(get(updaterStore).availableUpdate).toEqual({ ...cached, autoUpdateReady: false });
      await fireEvent.click(manual);
      await waitFor(() => expect(openMock).toHaveBeenCalledWith(cached.releaseUrl));
    }
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

    const retry = await screen.findByRole('button', { name: cached ? 'Update v1.2.4' : 'Check for Updates' });
    await waitFor(() => expect((retry as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(retry);
    await screen.findByRole('button', { name: 'Update & restart' });
    expect(checkUpdate).toHaveBeenCalledTimes(2);
    expect(get(updaterStore).availableUpdate?.autoUpdateReady).toBe(true);
  });

  it.each(['cleared', 'unavailable', 'excluded-prerelease'])(
    'does not reopen an inapplicable cache after failure (%s)', async (state) => {
      vi.spyOn(console, 'error').mockImplementation(() => {});
      setAvailableUpdate(release(true));
      checkUpdate.mockRejectedValue(new Error('network down'));
      render(About);
      render(UpdateDialog);
      render(ConfirmDialog);
      await fireEvent.click(screen.getByRole('button', { name: 'Update v1.2.4' }));
      const acknowledge = await screen.findByRole('button', { name: 'OK' });
      const current = state === 'cleared' ? null : {
        ...release(true),
        available: state !== 'unavailable',
        prerelease: state === 'excluded-prerelease',
      };
      setAvailableUpdate(current);
      await fireEvent.click(acknowledge);
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
      expect(get(updaterStore).availableUpdate).toEqual(current);
      expect(get(updaterStore).modalOpen).toBe(false);
      expect(openMock).not.toHaveBeenCalled();
    },
  );

  it('uses the still-current cache instead of reviving a superseded release on failure', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    setAvailableUpdate(release(true));
    checkUpdate.mockRejectedValue(new Error('network down'));
    render(About);
    render(UpdateDialog);
    render(ConfirmDialog);
    await fireEvent.click(screen.getByRole('button', { name: 'Update v1.2.4' }));
    const acknowledge = await screen.findByRole('button', { name: 'OK' });
    const current = release(true, '1.2.5');
    setAvailableUpdate(current);
    await fireEvent.click(acknowledge);
    await screen.findByRole('button', { name: 'Open release page' });
    expect(get(updaterStore).availableUpdate).toEqual({ ...current, autoUpdateReady: false });
    expect(screen.getByRole('dialog').textContent).toContain('v1.2.5');
  });

  it('keeps the cached reminder while pending and suppresses rapid duplicate clicks', async () => {
    const cached = release(false);
    setAvailableUpdate(cached);
    let finish!: (info: GithubUpdateInfo) => void;
    checkUpdate.mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }));
    render(About);
    render(UpdateDialog);
    const button = screen.getByRole('button', { name: 'Update v1.2.4' }) as HTMLButtonElement;
    // 同一个刷新周期里的二次点击也必须被函数内的并发保护挡住。
    button.click();
    button.click();
    await waitFor(() => expect(button.disabled).toBe(true));
    expect(button.getAttribute('aria-busy')).toBe('true');
    expect(checkUpdate).toHaveBeenCalledTimes(1);
    expect(get(updaterStore).availableUpdate).toEqual(cached);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getAllByRole('checkbox').every((input) => (input as HTMLInputElement).disabled)).toBe(true);

    finish(release(true));
    await screen.findByRole('button', { name: 'Update & restart' });
    await waitFor(() => expect(button.disabled).toBe(false));
  });

  it('does not bypass a concurrent shared update check or clear the cache when skipped', async () => {
    const cached = release(false);
    setAvailableUpdate(cached);
    let finish!: (info: GithubUpdateInfo) => void;
    checkUpdate.mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }));
    const backgroundCheck = runUpdateFlow({ notifyOnly: true });
    render(About);
    render(UpdateDialog);
    await fireEvent.click(screen.getByRole('button', { name: 'Update v1.2.4' }));
    expect(checkUpdate).toHaveBeenCalledTimes(1);
    expect(get(updaterStore).availableUpdate).toEqual(cached);
    expect(screen.queryByRole('dialog')).toBeNull();
    finish(release(true));
    await backgroundCheck;
  });
});

describe('Ask legacy import ownership across route remounts', () => {
  function deferred<T>() {
    let resolve!: (value: T) => void;
    const promise = new Promise<T>((yes) => { resolve = yes; });
    return { promise, resolve };
  }

  const calls = (command: string) => invokeMock.mock.calls
    .filter(([name]) => name === command)
    .map(([, args]) => args as Record<string, unknown>);

  function prepareImport(failAt?: 'create' | 'append-2') {
    const pause = deferred<void>();
    let created = false;
    let creates = 0;
    let written = 0;
    let failedAppend = false;
    let deleted = false;
    invokeMock.mockImplementation(async (command, rawArgs) => {
      const args = rawArgs as Record<string, unknown>;
      if (command === 'get_config') return {};
      if (command === 'list_assistant_conversations') return created ? [
        ...(!deleted ? [{ id: 10, title: 'Imported conversation', messageCount: written }] : []),
        { id: 30, title: 'Other conversation', messageCount: 1 },
      ] : [];
      if (command === 'create_assistant_conversation') {
        if (args.title !== 'Imported conversation') return 20;
        if (++creates === 1 && failAt === 'create') throw new Error('create failed');
        created = true;
        return 10;
      }
      if (command === 'append_assistant_message') {
        if (written === 1) {
          if (failAt === 'append-2' && !failedAppend) {
            failedAppend = true;
            throw new Error('append failed');
          }
          await pause.promise;
        }
        written += 1;
        return null;
      }
      if (command === 'get_assistant_messages') return [{ role: 'user', content: 'Other conversation message' }];
      if (command === 'delete_assistant_conversation') { deleted = true; return null; }
      if (command === 'chat_work_assistant') return { answer: 'Follow-up answer', usedAi: false };
      if (command === 'append_assistant_round') return null;
      throw new Error(`Unexpected IPC: ${command}`);
    });
    return { ...pause, written: () => written };
  }

  async function remount(component: { unmount: () => void }) {
    const lists = calls('list_assistant_conversations').length;
    component.unmount();
    const next = render(Ask);
    await waitFor(() => expect(calls('list_assistant_conversations').length).toBeGreaterThan(lists));
    return next;
  }

  async function sendFollowUp() {
    const rounds = calls('append_assistant_round').length;
    await fireEvent.input(screen.getByRole('textbox'), { target: { value: 'Follow-up question' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Send message' }));
    await waitFor(() => expect(calls('append_assistant_round')).toHaveLength(rounds + 1));
  }

  beforeEach(() => {
    // jsdom 没有 Web Animations，归属测试只关闭视觉过渡，不替换组件行为。
    vi.spyOn(transitions, 'fly').mockReturnValue({ duration: 0 });
    setLocale('en');
    assistantStore.reset();
    assistantStore.setConversation(null, [
      { role: 'user', content: 'Legacy question' },
      { role: 'assistant', content: 'Legacy answer' },
    ]);
  });

  afterEach(() => {
    cleanup();
    assistantStore.reset();
  });

  it.each(['before', 'after'])('reattaches when import completes %s remount and persists follow-up to the same ID', async (completion) => {
    const pause = prepareImport();
    const original = get(assistantStore).messages;
    const first = render(Ask);
    await waitFor(() => expect(calls('append_assistant_message')).toHaveLength(2));
    first.unmount();
    if (completion === 'before') {
      pause.resolve();
      await waitFor(() => expect(pause.written()).toBe(2));
      expect(get(assistantStore).conversationId).toBeNull();
    }
    render(Ask);
    await waitFor(() => expect(calls('list_assistant_conversations').length).toBeGreaterThanOrEqual(2));
    if (completion === 'after') pause.resolve();
    await waitFor(() => expect(get(assistantStore).conversationId).toBe(10));
    expect(get(assistantStore).messages).toBe(original);
    await sendFollowUp();
    expect(calls('create_assistant_conversation')).toHaveLength(1);
    expect(calls('append_assistant_message').map(args => [args.conversationId, args.content])).toEqual([
      [10, 'Legacy question'], [10, 'Legacy answer'],
    ]);
    expect(calls('append_assistant_round')[0]).toMatchObject({ conversationId: 10, answer: 'Follow-up answer' });
  });

  it.each(['new', 'send', 'switch', 'delete'])('does not rebind the old import after %s in the remounted component', async (action) => {
    const pause = prepareImport();
    const first = render(Ask);
    await waitFor(() => expect(calls('append_assistant_message')).toHaveLength(2));
    await remount(first);
    if (action === 'new') {
      await fireEvent.click(screen.getByRole('button', { name: 'New chat' }));
    } else if (action === 'send') {
      await sendFollowUp();
    } else {
      await fireEvent.click(screen.getByRole('button', { name: 'History' }));
      if (action === 'switch') {
        await fireEvent.click(await screen.findByRole('button', { name: /Other conversation/ }));
        await waitFor(() => expect(get(assistantStore).conversationId).toBe(30));
      } else {
        await fireEvent.click(screen.getAllByRole('button', { name: 'Delete conversation' })[0]);
        await waitFor(() => expect(get(assistantStore).deletedConversationIds).toContain(10));
        await fireEvent.keyDown(window, { key: 'Escape' });
      }
    }
    const current = get(assistantStore);
    const lists = calls('list_assistant_conversations').length;
    pause.resolve();
    await waitFor(() => expect(calls('list_assistant_conversations').length).toBeGreaterThan(lists));
    expect(get(assistantStore).messages).toBe(current.messages);
    expect(get(assistantStore).conversationId).toBe(current.conversationId);
    await sendFollowUp();
    expect(calls('append_assistant_round').map(args => args.conversationId)).toEqual(
      action === 'send' ? [20, 20] : [action === 'switch' ? 30 : 20],
    );
  });

  it.each(['create', 'append-2'] as const)('retries a failed %s after remount without duplicating confirmed writes', async (failAt) => {
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const pause = prepareImport(failAt);
    const first = render(Ask);
    await waitFor(() => expect(warning).toHaveBeenCalledWith('迁移历史对话失败:', expect.any(Error)));
    await remount(first);
    await waitFor(() => expect(calls('append_assistant_message')).toHaveLength(failAt === 'create' ? 2 : 3));
    pause.resolve();
    await waitFor(() => expect(get(assistantStore).conversationId).toBe(10));
    expect(calls('create_assistant_conversation')).toHaveLength(failAt === 'create' ? 2 : 1);
    expect(calls('append_assistant_message').filter(args => args.content === 'Legacy question')).toHaveLength(1);
    await sendFollowUp();
    expect(calls('append_assistant_round')[0].conversationId).toBe(10);
  });
});

describe('Toast action, UpdateDialog & MacPermissionGuideDialog', () => {
  it('renders an actionable toast and triggers its callback cleanly', async () => {
    setLocale('zh-CN');
    const onAction = vi.fn();
    render(Toast);

    showToast('发现新版本 v1.2.2', 'info', 60_000, {
      label: '查看更新',
      onClick: onAction,
    });

    const actionButton = await screen.findByRole('button', { name: '查看更新' });
    await fireEvent.click(actionButton);

    expect(onAction).toHaveBeenCalledTimes(1);
    await waitFor(() => {
      expect(screen.queryByRole('status')).toBeNull();
    });
  });

  it('shows UpdateDialog highlights, macOS note, progress bar and error retry', async () => {
    setLocale('zh-CN');
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'get_runtime_platform') return 'macos';
      return null;
    });

    render(UpdateDialog);
    openUpdateModal({
      currentVersion: '1.2.1',
      latestVersion: '1.2.2-rc.1',
      available: true,
      autoUpdateReady: true,
      prerelease: true,
      releaseUrl: 'https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.1',
      body: '### 修复\n- **分类确认**：修复自动覆盖问题\n\n### macOS 安装与升级说明\n- 忽略样板',
      source: 'github.com',
    });

    const dialog = await screen.findByRole('dialog');
    expect(dialog.textContent).toContain('v1.2.1 → v1.2.2-rc.1');
    expect(dialog.textContent).toContain('分类确认：修复自动覆盖问题');
    expect(dialog.textContent).not.toContain('忽略样板');
    expect(dialog.textContent).toContain('测试版可能不稳定');

    await waitFor(() => {
      expect(dialog.textContent).toContain('公开包采用临时签名');
    });

    beginUpdateInstall('正在检查更新源...');
    applyUpdateProgress({
      stage: 'downloading',
      message: '正在下载更新 45%（github.com）',
      percent: 45,
      downloadedBytes: 10 * 1024 * 1024,
      totalBytes: 22 * 1024 * 1024,
      sourceLabel: 'github.com',
    });

    await waitFor(() => {
      expect(dialog.textContent).toContain('45%');
      expect(dialog.textContent).toContain('10.0 MB / 22.0 MB');
      const progressBar = screen.getByRole('progressbar');
      expect(progressBar.getAttribute('aria-valuenow')).toBe('45');
    });

    setUpdateError('在线更新超时');
    await waitFor(() => {
      expect(dialog.textContent).toContain('在线更新超时');
      expect(screen.getByRole('button', { name: '立即重试' })).toBeTruthy();
    });

    // 安装已成功但仅重启失败时，应展示“立即重启”而非重复下载的“立即重试”
    setUpdateRestartRequired('在线更新已完成\n重启应用失败: blocked');
    await waitFor(() => {
      expect(screen.getByRole('button', { name: '立即重启' })).toBeTruthy();
      expect(screen.queryByRole('button', { name: '立即重试' })).toBeNull();
    });
  });

  it('renders UpdateDialog in English and Traditional Chinese and keeps dialog open on non-https URL', async () => {
    setLocale('en');
    invokeMock.mockResolvedValue('macos');

    render(UpdateDialog);
    render(Toast);
    openUpdateModal({
      currentVersion: '1.2.1',
      latestVersion: '1.2.2',
      available: true,
      autoUpdateReady: false,
      prerelease: false,
      releaseUrl: 'http://insecure.example.com/release',
      body: '### Highlights\n- Fixed update flow\n## macOS Installation\n- sudo xattr',
      source: 'github.com',
    });

    const dialog = await screen.findByRole('dialog');
    expect(dialog.textContent).toContain('Fixed update flow');
    expect(dialog.textContent).not.toContain('sudo xattr');
    expect(dialog.textContent).not.toContain('updater.');

    const openBtn = screen.getByRole('button', { name: 'Open release page' });
    await fireEvent.click(openBtn);
    await waitFor(() => {
      // 非 https 链接必须被拒绝，弹窗保持打开并提示错误
      expect(openMock).not.toHaveBeenCalled();
      expect(screen.getByRole('dialog')).toBeTruthy();
      expect(screen.getByRole('status')).toBeTruthy();
    });

    setLocale('zh-TW');
    await waitFor(() => {
      expect(dialog.textContent).not.toContain('updater.');
    });
  });

  it('distinguishes GitHub verification fallback copy from unsupported install mode copy', async () => {
    setLocale('zh-CN');
    invokeMock.mockResolvedValue('macos');

    const first = render(UpdateDialog);
    openUpdateModal({
      currentVersion: '1.2.3-rc.2',
      latestVersion: '1.2.3',
      available: true,
      autoUpdateReady: false,
      prerelease: false,
      releaseUrl: 'https://github.com/wm94i/Work-Review/releases/tag/v1.2.3',
      body: '### 修复\n- 优化更新校验',
      source: 'github-release-mirror',
    });

    const macDialog = await screen.findByRole('dialog');
    await waitFor(() => {
      expect(macDialog.textContent).toContain('无法直连 GitHub 完成官方校验');
      expect(macDialog.textContent).not.toContain('当前安装模式需前往发布页手动下载更新');
    });

    first.unmount();
    resetUpdaterStore();
    invokeMock.mockResolvedValue('linux');

    render(UpdateDialog);
    openUpdateModal({
      currentVersion: '1.2.2',
      latestVersion: '1.2.3',
      available: true,
      autoUpdateReady: false,
      prerelease: false,
      releaseUrl: 'https://github.com/wm94i/Work-Review/releases/tag/v1.2.3',
      body: '### 修复\n- 优化更新校验',
      source: 'github-release-api',
    });

    const linuxDialog = await screen.findByRole('dialog');
    await waitFor(() => {
      expect(linuxDialog.textContent).toContain('当前安装模式需前往发布页手动下载更新');
      expect(linuxDialog.textContent).not.toContain('无法直连 GitHub 完成官方校验');
    });
  });

  it('opens MacPermissionGuideDialog after macOS update, invokes settings and auto-closes when granted on focus', async () => {
    setLocale('zh-CN');
    let granted = false;

    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'get_macos_permission_guide_state') {
        return {
          platform: 'macos',
          currentVersion: '1.2.2-rc.1',
          justUpdatedFrom: '1.2.1',
          shouldPrompt: true,
          avatarEnabled: true,
          isAdhocSigned: true,
          screenCapture: false,
          accessibility: true,
          inputMonitoring: false,
        };
      }
      if (command === 'open_permission_settings') {
        return null;
      }
      if (command === 'check_permissions') {
        return {
          screen_capture: granted,
          accessibility: true,
          input_monitoring: granted,
        };
      }
      return null;
    });

    render(MacPermissionGuideDialog);

    const dialog = await screen.findByRole('dialog', {}, { timeout: 2000 });
    expect(dialog.textContent).toContain('已更新到 v1.2.2-rc.1');
    // 开启桌宠时展示 3 项权限（2 项待授权）
    const openButtons = screen.getAllByRole('button', { name: '前往设置' });
    expect(openButtons.length).toBe(2);

    await fireEvent.click(openButtons[0]);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('open_permission_settings', {
        permission: 'screen_capture',
        resetStale: false,
      });
    });

    // 显式点击清理旧记录按钮才会传 resetStale: true，避免普通重开误清待重启的新授权
    const resetBtn = screen.getByRole('button', { name: '清理「屏幕录制」旧记录并打开' });
    await fireEvent.click(resetBtn);
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('open_permission_settings', {
        permission: 'screen_capture',
        resetStale: true,
      });
    });

    // 模拟用户在系统设置授权完成后返回应用窗口
    granted = true;
    window.dispatchEvent(new Event('focus'));

    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
    });
  });

  it('handles MacPermissionGuideDialog Escape dismiss, manual refresh feedback, relaunch failure and en locale', async () => {
    setLocale('en');
    relaunchMock.mockRejectedValueOnce(new Error('relaunch denied'));

    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'get_macos_permission_guide_state') {
        return {
          platform: 'macos',
          currentVersion: '1.2.2',
          justUpdatedFrom: '1.2.1',
          shouldPrompt: true,
          avatarEnabled: false,
          isAdhocSigned: false,
          screenCapture: false,
          accessibility: true,
          inputMonitoring: false,
        };
      }
      if (command === 'check_permissions') {
        return {
          screen_capture: false,
          accessibility: true,
          input_monitoring: false,
        };
      }
      return null;
    });

    render(MacPermissionGuideDialog);
    render(Toast);

    const dialog = await screen.findByRole('dialog', {}, { timeout: 2000 });
    expect(dialog.textContent).not.toContain('permissionGuide.');
    // 即使桌宠未开启，也应完整展示输入监控（macOS 15+ 键盘联动常用）
    expect(dialog.textContent).toContain('Input Monitoring');

    // 手动刷新仍缺权限时给出提示 Toast
    const refreshBtn = screen.getByRole('button', { name: 'Refresh' });
    await fireEvent.click(refreshBtn);
    await waitFor(() => {
      expect(screen.getByRole('status').textContent).toContain('Relaunch');
    });

    // 重启失败时提示错误 Toast 并恢复按钮可点击
    const relaunchBtn = screen.getByRole('button', { name: 'Relaunch' });
    await fireEvent.click(relaunchBtn);
    await waitFor(() => {
      expect(relaunchMock).toHaveBeenCalledTimes(1);
      expect(screen.getByRole('status').textContent).toContain('relaunch denied');
      expect((relaunchBtn as HTMLButtonElement).disabled).toBe(false);
    });

    // 按 Escape 关闭并持久化记录（优先 localStorage，受限测试环境降级 sessionStorage），同版本再次挂载不再弹出
    await fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => {
      expect(screen.queryByRole('dialog')).toBeNull();
      const key = 'work-review.macos-perm-guide-dismissed:1.2.2';
      const persisted =
        (typeof window.localStorage?.getItem === 'function' ? window.localStorage.getItem(key) : null)
        ?? (typeof window.sessionStorage?.getItem === 'function' ? window.sessionStorage.getItem(key) : null);
      expect(persisted).toBe('1');
    });

    cleanup();
    const callsBeforeRemount = invokeMock.mock.calls.filter(
      ([cmd]) => cmd === 'get_macos_permission_guide_state',
    ).length;
    render(MacPermissionGuideDialog);
    await waitFor(
      () => {
        const callsAfterRemount = invokeMock.mock.calls.filter(
          ([cmd]) => cmd === 'get_macos_permission_guide_state',
        ).length;
        expect(callsAfterRemount).toBeGreaterThan(callsBeforeRemount);
      },
      { timeout: 2000 },
    );
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('suppresses MacPermissionGuideDialog when shouldPrompt is false or non-macos', async () => {
    setLocale('zh-TW');
    invokeMock.mockResolvedValue({
      platform: 'windows',
      currentVersion: '1.2.2',
      justUpdatedFrom: '1.2.1',
      shouldPrompt: false,
      avatarEnabled: false,
      isAdhocSigned: false,
      screenCapture: true,
      accessibility: true,
      inputMonitoring: true,
    });

    render(MacPermissionGuideDialog);
    await new Promise((resolve) => setTimeout(resolve, 750));
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('shows local signing preservation note in UpdateDialog when local certificate is active on macOS', async () => {
    setLocale('zh-CN');
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'get_runtime_platform') return 'macos';
      if (command === 'get_macos_local_signing_status') {
        return {
          supported: true,
          canEnable: false,
          canReplaceBundle: true,
          signatureKind: 'localCertificate',
          isLocalSigned: true,
          isManagedLocalSigner: true,
          hasKeychainIdentity: true,
          leafAuthority: 'Work Review Local Signer',
          bundlePath: '/Applications/Work Review.app',
          unavailableReason: null,
        };
      }
      return null;
    });

    render(UpdateDialog);
    openUpdateModal({
      currentVersion: '1.2.3',
      latestVersion: '1.2.4',
      available: true,
      autoUpdateReady: true,
      prerelease: false,
      releaseUrl: 'https://github.com/wm94i/Work-Review/releases/tag/v1.2.4',
      body: '### 修复\n- 优化体验',
      source: 'github.com',
    });

    const dialog = await screen.findByRole('dialog');
    await waitFor(() => {
      expect(dialog.textContent).toContain('已启用本机固定签名');
      expect(dialog.textContent).not.toContain('公开包采用临时签名');
    });
  });

  it('supports enabling and removing macOS local signing certificate in SettingsSystem with confirmation', async () => {
    setLocale('zh-CN');
    let localSigned = false;
    let hasIdentity = false;

    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'get_runtime_platform') return 'macos';
      if (command === 'check_permissions') {
        return {
          screen_capture: true,
          accessibility: true,
          input_monitoring: true,
          screenshot_supported: true,
          avatar_input_supported: true,
          all_granted: true,
        };
      }
      if (command === 'get_macos_local_signing_status') {
        return {
          supported: true,
          canEnable: !localSigned || !hasIdentity,
          canReplaceBundle: true,
          signatureKind: localSigned ? 'localCertificate' : 'adHoc',
          isLocalSigned: localSigned,
          isManagedLocalSigner: localSigned,
          hasKeychainIdentity: hasIdentity,
          leafAuthority: localSigned ? 'Work Review Local Signer' : null,
          bundlePath: '/Applications/Work Review.app',
          unavailableReason: null,
        };
      }
      if (command === 'enable_macos_local_signing') {
        localSigned = true;
        hasIdentity = true;
        return {
          status: 'enabled',
          requiresRelaunch: true,
          message: '已开启升级免重授权限，正在重启应用',
        };
      }
      if (command === 'remove_macos_local_signing') {
        hasIdentity = false;
        return {
          status: 'removed',
          requiresRelaunch: false,
          message: '已移除本机签名证书',
        };
      }
      return null;
    });

    render(SettingsSystem);
    render(ConfirmDialog);
    render(Toast);

    const enableBtn = await screen.findByRole('button', { name: '开启' });
    await fireEvent.click(enableBtn);

    const confirmBtn = await screen.findByRole('button', { name: '继续开启' });
    await fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('enable_macos_local_signing', undefined);
      expect(relaunchMock).toHaveBeenCalledTimes(1);
    });

    const removeBtn = await screen.findByRole('button', { name: '移除证书' });
    await fireEvent.click(removeBtn);

    const confirmRemoveBtn = await screen.findAllByRole('button', { name: '移除证书' });
    await fireEvent.click(confirmRemoveBtn[confirmRemoveBtn.length - 1]);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('remove_macos_local_signing', undefined);
      expect(screen.getByRole('button', { name: '重新开启' })).toBeTruthy();
    });
  });

  it('shows optional local signing prompt inside MacPermissionGuideDialog when canEnableLocalSigning is true', async () => {
    setLocale('zh-CN');
    invokeMock.mockImplementation(async (command: string) => {
      if (command === 'get_macos_permission_guide_state') {
        return {
          platform: 'macos',
          currentVersion: '1.2.4',
          justUpdatedFrom: '1.2.3',
          shouldPrompt: true,
          avatarEnabled: true,
          isAdhocSigned: true,
          isLocalSigned: false,
          canEnableLocalSigning: true,
          screenCapture: false,
          accessibility: true,
          inputMonitoring: true,
        };
      }
      if (command === 'enable_macos_local_signing') {
        return {
          status: 'cancelled',
          requiresRelaunch: false,
          message: '已取消配置本机签名证书',
        };
      }
      return null;
    });

    render(MacPermissionGuideDialog);
    render(ConfirmDialog);
    render(Toast);

    const dialog = await screen.findByRole('dialog', {}, { timeout: 2000 });
    expect(dialog.textContent).toContain('不想每次更新都重新授权？');

    const enableBtn = screen.getByRole('button', { name: '开启' });
    await fireEvent.click(enableBtn);

    const confirmBtn = await screen.findByRole('button', { name: '继续开启' });
    await fireEvent.click(confirmBtn);

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith('enable_macos_local_signing', undefined);
      expect(relaunchMock).not.toHaveBeenCalled();
    });
  });
});

