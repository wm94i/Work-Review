import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { setLocale } from '$lib/i18n/index.ts';
import Toast from '$lib/components/Toast.svelte';
import UpdateDialog from '$lib/components/UpdateDialog.svelte';
import MacPermissionGuideDialog from '$lib/components/MacPermissionGuideDialog.svelte';
import { clearToast, showToast } from '$lib/stores/toast.ts';
import {
  applyUpdateProgress,
  beginUpdateInstall,
  openUpdateModal,
  resetUpdaterStore,
  setUpdateError,
  setUpdateRestartRequired,
} from '$lib/stores/updater.ts';

const invokeMock = vi.fn<(command: string, args?: unknown) => Promise<unknown>>();
const listenMock = vi.fn<(...args: unknown[]) => Promise<() => void>>(async () => () => {});
const relaunchMock = vi.fn<() => Promise<void>>(async () => {});
const openMock = vi.fn<(...args: unknown[]) => Promise<void>>(async () => {});

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string, args?: unknown) => invokeMock(command, args),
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
});

