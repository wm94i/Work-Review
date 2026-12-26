import test from 'node:test';
import assert from 'node:assert/strict';
import { access, readFile } from 'node:fs/promises';

import {
  createUpdateFlow,
  installConfirmedUpdate,
  openSafeReleaseUrl,
  type GithubUpdateInfo,
  type GithubUpdateInstallResult,
  type GithubUpdateStatusPayload,
  type UpdateFlowDependencies,
} from './updater.ts';

const updaterUrl = new URL('./updater.ts', import.meta.url);

function releaseInfo(overrides: Partial<GithubUpdateInfo> = {}): GithubUpdateInfo {
  return {
    currentVersion: '1.0.0',
    latestVersion: '1.1.0',
    available: true,
    autoUpdateReady: true,
    prerelease: false,
    releaseUrl: 'https://example.com/releases/1.1.0',
    body: null,
    source: 'test-source',
    ...overrides,
  };
}

function installResult(release: GithubUpdateInfo): GithubUpdateInstallResult {
  return {
    updated: true,
    available: true,
    version: release.latestVersion,
    source: 'test-source',
    message: '在线更新已完成',
    attemptedSources: ['test-source'],
  };
}

function updateStatusPayload(
  overrides: Partial<GithubUpdateStatusPayload> = {},
): GithubUpdateStatusPayload {
  return {
    stage: 'completed',
    message: '在线更新已完成',
    source: 'test-source',
    version: '1.1.0',
    downloadedBytes: null,
    totalBytes: null,
    percent: null,
    ...overrides,
  };
}

interface CommandCall {
  command: string;
  args: Record<string, unknown> | undefined;
}

interface ToastCall {
  message: unknown;
  type: Parameters<UpdateFlowDependencies['showToast']>[1];
  duration: number | undefined;
}

interface WarningCall {
  message: string;
  error: unknown;
}

type ConfirmationOptions = Parameters<UpdateFlowDependencies['confirm']>[0];
type UpdateStatusPayload = GithubUpdateStatusPayload | null | undefined;

interface HarnessOptions {
  checkedRelease?: GithubUpdateInfo;
  platform?: string;
  confirmResults?: boolean[];
  commandErrors?: Record<string, unknown>;
  checkPromise?: Promise<GithubUpdateInfo> | null;
  statusPayload?: UpdateStatusPayload;
}

interface UpdateHarness {
  commands: CommandCall[];
  statuses: string[];
  toasts: ToastCall[];
  confirmations: ConfirmationOptions[];
  opened: string[];
  warnings: WarningCall[];
  dependencies: UpdateFlowDependencies;
  readonly unlistenCount: number;
  readonly relaunchCount: number;
}

function createHarness(options: HarnessOptions = {}): UpdateHarness {
  const {
    checkedRelease = releaseInfo(),
    platform = 'linux',
    confirmResults = [],
    commandErrors = {},
    checkPromise = null,
    statusPayload = updateStatusPayload(),
  } = options;
  const commands: CommandCall[] = [];
  const statuses: string[] = [];
  const toasts: ToastCall[] = [];
  const confirmations: ConfirmationOptions[] = [];
  const opened: string[] = [];
  const warnings: WarningCall[] = [];
  let dispatchStatus: ((payload: UpdateStatusPayload) => void) | null = null;
  let unlistenCount = 0;
  let relaunchCount = 0;

  const invokeUnknown = async (
    command: string,
    args?: Record<string, unknown>,
  ): Promise<unknown> => {
    commands.push({ command, args });
    const configuredError = commandErrors[command];
    if (Array.isArray(configuredError)) {
      const nextError: unknown = configuredError.shift();
      if (nextError) throw nextError;
    } else if (configuredError) {
      throw configuredError;
    }

    switch (command) {
      case 'check_github_update':
        return checkPromise ? checkPromise : checkedRelease;
      case 'update_last_check_time':
      case 'quit_app_for_update':
        return undefined;
      case 'download_and_install_github_update':
        dispatchStatus?.(statusPayload);
        return installResult(checkedRelease);
      case 'get_runtime_platform':
        return platform;
      default:
        throw new Error(`未处理的测试命令: ${command}`);
    }
  };

  const dependencies: UpdateFlowDependencies = {
    invoke: async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
      const value = await invokeUnknown(command, args);
      return value as T;
    },
    listen: async <T>(event: string, handler: (event: { payload: T }) => void) => {
      assert.equal(event, 'update-status');
      dispatchStatus = (payload: UpdateStatusPayload) => {
        handler({ payload: payload as T });
      };
      return () => {
        unlistenCount += 1;
      };
    },
    relaunch: async () => {
      relaunchCount += 1;
    },
    open: async (url: string) => {
      opened.push(url);
    },
    confirm: async (confirmOptions?: ConfirmationOptions) => {
      confirmations.push(confirmOptions);
      return confirmResults.shift() ?? true;
    },
    showToast: (message: unknown, type, duration?: number) => {
      toasts.push({ message, type, duration });
    },
    translate: (key: string, params?: Record<string, unknown>) => (
      params ? `${key}:${JSON.stringify(params)}` : key
    ),
    warn: (message: string, error: unknown) => {
      warnings.push({ message, error });
    },
    error: (_message: string, _error: unknown) => {},
  };

  return {
    commands,
    statuses,
    toasts,
    confirmations,
    opened,
    warnings,
    dependencies,
    get unlistenCount() {
      return unlistenCount;
    },
    get relaunchCount() {
      return relaunchCount;
    },
  };
}

test('更新流程应迁移到 TypeScript 并保留模块级单例实例', async () => {
  await access(updaterUrl);

  const source = await readFile(updaterUrl, 'utf8');
  assert.match(
    source,
    /export const runUpdateFlow: RunUpdateFlow = createUpdateFlow\(\{/,
  );
});

test('发现新版本但当前发布未准备好在线更新时不应继续安装', async () => {
  const source = await readFile(updaterUrl, 'utf8');

  assert.match(source, /if \(!releaseInfo\.autoUpdateReady\)/);
  assert.match(source, /translate\('updater\.availableManual'\)/);
  assert.match(source, /open\(releaseInfo\.releaseUrl\)/);

  const harness = createHarness({
    checkedRelease: releaseInfo({ autoUpdateReady: false }),
    confirmResults: [true],
  });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const result = await runUpdateFlow({
    confirmBeforeDownload: true,
    onStatusChange: (status) => harness.statuses.push(status),
  });

  assert.deepEqual(result, {
    updated: false,
    available: true,
    autoUpdateReady: false,
    releaseUrl: 'https://example.com/releases/1.1.0',
  });
  assert.deepEqual(harness.opened, ['https://example.com/releases/1.1.0']);
  assert.equal(
    harness.commands.some(({ command }) => command === 'download_and_install_github_update'),
    false
  );
});

test('Windows 便携版只打开发布页并提示保留Data，测试版仍需风险确认', async () => {
  for (const prerelease of [false, true]) {
    for (const confirmed of [false, true]) {
      const release = releaseInfo({
        autoUpdateReady: false,
        source: 'portable-release-api',
        prerelease,
      });
      const harness = createHarness({
        checkedRelease: release,
        platform: 'windows',
        confirmResults: [confirmed],
      });
      await createUpdateFlow(harness.dependencies)();
      assert.match(String(harness.confirmations[0]?.message), /updater\.portableUpdateHint/);
      if (prerelease) {
        assert.match(String(harness.confirmations[0]?.message), /updater\.prereleaseManualMessage/);
        assert.equal(harness.confirmations[0]?.tone, 'warning');
      }
      assert.deepEqual(harness.opened, confirmed ? [release.releaseUrl] : []);
      assert.equal(harness.relaunchCount, 0);
      assert.ok(harness.commands.every(({ command }) =>
        command !== 'download_and_install_github_update' && command !== 'quit_app_for_update'));
    }
  }
});

test('无更新时应在成功检查后记录时间并支持静默状态', async () => {
  const harness = createHarness({
    checkedRelease: releaseInfo({ available: false, autoUpdateReady: false }),
  });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const result = await runUpdateFlow({
    silentWhenUpToDate: true,
    onStatusChange: (status) => harness.statuses.push(status),
  });

  assert.deepEqual(result, { updated: false, available: false });
  assert.deepEqual(
    harness.commands.map(({ command }) => command),
    ['check_github_update', 'update_last_check_time']
  );
  assert.deepEqual(harness.statuses, ['updater.checking', '']);
});

test('记录检查时间失败时应告警但不打断更新检查结果', async () => {
  const writeError = new Error('write failed');
  const harness = createHarness({
    checkedRelease: releaseInfo({ available: false, autoUpdateReady: false }),
    commandErrors: { update_last_check_time: writeError },
  });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const result = await runUpdateFlow();

  assert.deepEqual(result, { updated: false, available: false });
  assert.deepEqual(harness.warnings, [
    { message: '记录更新检查时间失败:', error: writeError },
  ]);
});

test('并发调用应跳过第二次更新且不重复检查', async () => {
  let resolveCheck: ((value: GithubUpdateInfo | PromiseLike<GithubUpdateInfo>) => void) | undefined;
  const pendingCheck = new Promise<GithubUpdateInfo>((resolve) => {
    resolveCheck = resolve;
  });
  const harness = createHarness({ checkPromise: pendingCheck });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const firstRun = runUpdateFlow();
  const secondResult = await runUpdateFlow();

  assert.deepEqual(secondResult, { skipped: true, reason: 'in-flight' });
  assert.equal(
    harness.commands.filter(({ command }) => command === 'check_github_update').length,
    1
  );

  assert.ok(resolveCheck);
  resolveCheck(releaseInfo({ available: false, autoUpdateReady: false }));
  await firstRun;
});

test('在线更新应本地化后端状态、释放监听并在非 Windows 重启', async () => {
  const harness = createHarness();
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const result = await runUpdateFlow({
    onStatusChange: (status) => harness.statuses.push(status),
  });

  assert.deepEqual(result, { updated: true });
  assert.equal(harness.unlistenCount, 1);
  assert.equal(harness.relaunchCount, 1);
  assert.ok(harness.statuses.includes('updater.completed'));
  assert.equal(harness.statuses.at(-1), 'updater.restarting');
  assert.deepEqual(
    harness.commands.find(({ command }) => command === 'download_and_install_github_update'),
    {
      command: 'download_and_install_github_update',
      args: { expectedVersion: '1.1.0' },
    }
  );
});

test('更新状态事件载荷为空时仍应完成更新并释放监听', async () => {
  const harness = createHarness({ statusPayload: null });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const result = await runUpdateFlow();

  assert.deepEqual(result, { updated: true });
  assert.equal(harness.unlistenCount, 1);
  assert.equal(harness.relaunchCount, 1);
});

test('Windows 更新完成后应交给安装器退出而不是重启 WebView', async () => {
  const harness = createHarness({ platform: 'windows' });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const result = await runUpdateFlow();

  assert.deepEqual(result, { updated: true, handoffToInstaller: true });
  assert.equal(harness.relaunchCount, 0);
  assert.ok(harness.commands.some(({ command }) => command === 'quit_app_for_update'));
});

test('下载安装失败仍应释放监听、提示错误并解除并发锁', async () => {
  const harness = createHarness({
    commandErrors: {
      download_and_install_github_update: new Error('Download request failed: timeout'),
    },
  });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const firstResult = await runUpdateFlow();

  assert.ok('error' in firstResult);
  assert.equal(firstResult.updated, false);
  assert.match(firstResult.error, /Download request failed: timeout/);
  assert.equal(harness.unlistenCount, 1);
  assert.deepEqual(harness.toasts.at(-1), {
    message: 'updater.timeout',
    type: 'error',
    duration: undefined,
  });

  const secondResult = await runUpdateFlow();
  assert.deepEqual(secondResult, {
    updated: false,
    error: 'Error: Download request failed: timeout',
  });
  assert.equal(
    harness.commands.filter(({ command }) => command === 'check_github_update').length,
    2
  );
});

test('首次状态回调抛错后仍应释放并发锁', async () => {
  const harness = createHarness({
    checkedRelease: releaseInfo({ available: false, autoUpdateReady: false }),
  });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  await assert.rejects(
    runUpdateFlow({
      onStatusChange: () => {
        throw new Error('status callback failed');
      },
    }),
    /status callback failed/
  );

  const secondResult = await runUpdateFlow();
  assert.deepEqual(secondResult, { updated: false, available: false });
  assert.equal(
    harness.commands.filter(({ command }) => command === 'check_github_update').length,
    1
  );
});

test('平台探测失败后应清空缓存并允许下次更新重试', async () => {
  const platformError = new Error('platform unavailable');
  const harness = createHarness({
    commandErrors: { get_runtime_platform: [platformError] },
  });
  const runUpdateFlow = createUpdateFlow(harness.dependencies);

  const firstResult = await runUpdateFlow();
  const secondResult = await runUpdateFlow();

  assert.deepEqual(firstResult, {
    updated: false,
    error: 'Error: platform unavailable',
  });
  assert.deepEqual(secondResult, { updated: true });
  assert.equal(
    harness.commands.filter(({ command }) => command === 'get_runtime_platform').length,
    2
  );
});

test('默认检查必须先确认版本，取消后不得下载或退出应用', async () => {
  const harness = createHarness({ confirmResults: [false] });
  const result = await createUpdateFlow(harness.dependencies)();
  assert.deepEqual(result, { updated: false, cancelled: true });
  assert.equal(harness.confirmations.length, 1);
  assert.equal(harness.confirmations[0]?.title, 'updater.newVersionTitle');
  assert.match(harness.confirmations[0]?.message ?? '', /1\.1\.0/);
  assert.equal(harness.commands.some(c => c.command === 'download_and_install_github_update'), false);
  assert.equal(harness.relaunchCount, 0);
});

test('RC 即使关闭普通确认也必须提示测试风险并允许取消', async () => {
  const harness = createHarness({
    checkedRelease: releaseInfo({ latestVersion: '1.1.4-rc.3', prerelease: true }),
    confirmResults: [false],
  });
  const result = await createUpdateFlow(harness.dependencies)({ confirmBeforeDownload: false });
  assert.deepEqual(result, { updated: false, cancelled: true });
  assert.equal(harness.confirmations[0]?.title, 'updater.prereleaseTitle');
  assert.equal(harness.confirmations[0]?.tone, 'warning');
  assert.match(harness.confirmations[0]?.message ?? '', /updater\.prereleaseMessage.*1\.1\.4-rc\.3/);
  assert.equal(harness.commands.some(c => c.command === 'download_and_install_github_update'), false);
});

test('确认 RC 后应只请求安装已展示的完整版本号', async () => {
  const harness = createHarness({
    checkedRelease: releaseInfo({ latestVersion: '1.1.4-rc.10', prerelease: true }),
  });
  const result = await createUpdateFlow(harness.dependencies)();
  assert.deepEqual(result, { updated: true });
  assert.equal(harness.confirmations.length, 1);
  assert.deepEqual(
    harness.commands.find(c => c.command === 'download_and_install_github_update')?.args,
    { expectedVersion: '1.1.4-rc.10' },
  );
});

test('平台没有 RC 在线包时应警告并打开对应发布页，不尝试安装', async () => {
  const releaseUrl = 'https://github.com/wm94i/Work-Review/releases/tag/v1.1.4-rc.1';
  const harness = createHarness({
    checkedRelease: releaseInfo({
      latestVersion: '1.1.4-rc.1', prerelease: true, autoUpdateReady: false, releaseUrl,
    }),
  });
  const result = await createUpdateFlow(harness.dependencies)();
  assert.ok('autoUpdateReady' in result && !result.autoUpdateReady);
  assert.equal(harness.confirmations[0]?.tone, 'warning');
  assert.match(harness.confirmations[0]?.message ?? '', /updater\.prereleaseManualMessage.*1\.1\.4-rc\.1/);
  assert.deepEqual(harness.opened, [releaseUrl]);
  assert.equal(harness.commands.some(c => c.command === 'download_and_install_github_update'), false);
});

test('notifyOnly 模式发现新版本时仅通知回调，不弹确认框也不开始下载', async () => {
  const notified: Array<{ latestVersion: string }> = [];
  const harness = createHarness({
    checkedRelease: releaseInfo({ latestVersion: '1.2.2-rc.1', prerelease: true }),
  });

  const result = await createUpdateFlow(harness.dependencies)({
    silentWhenUpToDate: true,
    confirmBeforeDownload: true,
    notifyOnly: true,
    silentOnError: true,
    onUpdateAvailable: (release) => notified.push({ latestVersion: release.latestVersion }),
  });

  assert.equal('notified' in result && result.notified, true);
  assert.deepEqual(notified, [{ latestVersion: '1.2.2-rc.1' }]);
  assert.equal(harness.confirmations.length, 0);
  assert.equal(
    harness.commands.some(({ command }) => command === 'download_and_install_github_update'),
    false,
  );
});

test('silentOnError 模式检查失败时静默返回错误，不弹错误确认框', async () => {
  const harness = createHarness({
    commandErrors: { check_github_update: [new Error('network down')] },
  });

  const result = await createUpdateFlow(harness.dependencies)({
    notifyOnly: true,
    silentOnError: true,
  });

  assert.deepEqual(result, { updated: false, error: 'Error: network down' });
  assert.equal(harness.confirmations.length, 0);
  assert.equal(harness.toasts.length, 0);
});

test('下载及校验完成状态消息应正确本地化为安装阶段文案', async () => {
  const harness = createHarness({
    statusPayload: updateStatusPayload({
      stage: 'installing',
      message: '下载及校验完成，正在安装（github.com）...',
    }),
    confirmResults: [true],
  });

  const result = await createUpdateFlow(harness.dependencies)({
    onStatusChange: (status) => harness.statuses.push(status),
  });

  assert.deepEqual(result, { updated: true });
  assert.ok(
    harness.statuses.some((status) => status.includes('updater.installingFromSource')),
    `期望匹配安装阶段文案，实际状态: ${harness.statuses.join(' | ')}`,
  );
});

test('openSafeReleaseUrl 应只允许 https 链接并拒绝危险协议', async () => {
  const opened: string[] = [];
  const openFn = async (url: string) => {
    opened.push(url);
  };

  assert.equal(await openSafeReleaseUrl('http://example.com/release', openFn), false);
  assert.equal(await openSafeReleaseUrl('javascript:alert(1)', openFn), false);
  assert.equal(await openSafeReleaseUrl('data:text/html,hi', openFn), false);
  assert.equal(await openSafeReleaseUrl('', openFn), false);
  assert.equal(opened.length, 0);

  assert.equal(
    await openSafeReleaseUrl('https://github.com/wm94i/Work-Review/releases/tag/v1.2.2', openFn),
    true,
  );
  assert.deepEqual(opened, ['https://github.com/wm94i/Work-Review/releases/tag/v1.2.2']);
});

test('installConfirmedUpdate 应覆盖手动发布页分支、并发防重入、纯字节进度与失败清理', async () => {
  // 1. autoUpdateReady: false 仅打开 https 发布页，不触发安装命令
  const openedUrls: string[] = [];
  const manualResult = await installConfirmedUpdate(
    releaseInfo({ autoUpdateReady: false, releaseUrl: 'https://github.com/wm94i/Work-Review/releases' }),
    {},
    {
      open: async (url) => {
        openedUrls.push(url);
      },
      invoke: async () => {
        throw new Error('should not invoke');
      },
    },
  );
  assert.equal('autoUpdateReady' in manualResult && manualResult.autoUpdateReady, false);
  assert.deepEqual(openedUrls, ['https://github.com/wm94i/Work-Review/releases']);

  // 2. 并发重入拦截 + 纯字节进度回调 + 安装失败时正确 unlisten 且识别小写 network 错误
  let releaseInstall!: () => void;
  let unlistened = 0;
  let capturedErrorSummary = '';
  const progressSnapshots: Array<{ percent: number | null; message: string }> = [];
  const statusRef: {
    handler: ((event: { payload: GithubUpdateStatusPayload | null | undefined }) => void) | null;
  } = { handler: null };

  const firstPromise = installConfirmedUpdate(
    releaseInfo({ latestVersion: '1.2.2' }),
    {
      onProgress: (payload, localized) => {
        progressSnapshots.push({ percent: payload.percent, message: localized });
      },
      onError: (summary) => {
        capturedErrorSummary = summary;
      },
    },
    {
      listen: async (_event, handler) => {
        statusRef.handler = handler as typeof statusRef.handler;
        return () => {
          unlistened += 1;
        };
      },
      invoke: async (command) => {
        if (command === 'download_and_install_github_update') {
          await new Promise<void>((resolve) => {
            releaseInstall = resolve;
          });
          throw new Error('transient network error');
        }
        return 'macos' as never;
      },
      translate: (key) => key,
      error: () => {},
    },
  );

  // 等待进入 install 命令
  await new Promise((resolve) => setTimeout(resolve, 0));
  const concurrentResult = await installConfirmedUpdate(releaseInfo({ latestVersion: '1.2.2' }));
  assert.deepEqual(concurrentResult, { skipped: true, reason: 'in-flight' });

  // 推送无 message 的纯字节进度事件，应仍然送达 onProgress
  statusRef.handler?.({
    payload: updateStatusPayload({
      stage: 'downloading',
      message: '',
      percent: 62,
      downloadedBytes: 620,
      totalBytes: 1000,
    }),
  });

  releaseInstall();
  const failedResult = await firstPromise;
  assert.equal('updated' in failedResult && failedResult.updated, false);
  assert.equal(unlistened, 1);
  assert.equal(capturedErrorSummary, 'updater.failedAllSources');
  assert.deepEqual(progressSnapshots, [{ percent: 62, message: '' }]);
});

test('installConfirmedUpdate 在 Windows 交接或重启失败时不应误报更新安装失败', async () => {
  const toasts: Array<{ message: unknown; type?: string }> = [];
  let errorSummary = '';

  const result = await installConfirmedUpdate(
    releaseInfo({ latestVersion: '1.2.2' }),
    {
      onError: (summary) => {
        errorSummary = summary;
      },
    },
    {
      listen: async () => () => {},
      invoke: async (command) => {
        if (command === 'download_and_install_github_update') {
          return {
            updated: true,
            available: true,
            version: '1.2.2',
            source: 'github.com',
            message: 'ok',
            attemptedSources: ['github.com'],
          } as never;
        }
        if (command === 'get_runtime_platform') {
          return 'windows' as never;
        }
        if (command === 'quit_app_for_update') {
          throw new Error('exit blocked');
        }
        return null as never;
      },
      showToast: (message, type) => {
        toasts.push({ message, type });
      },
      translate: (key) => key,
      error: () => {},
    },
  );

  assert.equal('restartRequired' in result && result.restartRequired, true);
  assert.equal('updated' in result && result.updated, true);
  assert.equal(errorSummary, 'updater.completed');
  assert.ok(toasts.some((item) => item.type === 'warning'));
});

test('Connection refused (os error 61) 与 dns error 应归类为网络失败，timeout 优先于连接错误', async () => {
  const connHarness = createHarness({
    commandErrors: {
      check_github_update: [
        new Error(
          'HTTP请求错误: error sending request for url (https://api.github.com/repos/wm94i/Work-Review/releases?per_page=100): error trying to connect: tcp connect error: Connection refused (os error 61)',
        ),
      ],
    },
  });
  const connResult = await createUpdateFlow(connHarness.dependencies)();
  assert.equal('updated' in connResult && connResult.updated, false);
  assert.equal(connHarness.toasts.at(-1)?.message, 'updater.failedAllSources');

  const dnsHarness = createHarness({
    commandErrors: {
      check_github_update: [new Error('dns error: failed to lookup address')],
    },
  });
  await createUpdateFlow(dnsHarness.dependencies)();
  assert.equal(dnsHarness.toasts.at(-1)?.message, 'updater.failedAllSources');

  const timeoutHarness = createHarness({
    commandErrors: {
      check_github_update: [new Error('error trying to connect: operation timed out')],
    },
  });
  await createUpdateFlow(timeoutHarness.dependencies)();
  assert.equal(timeoutHarness.toasts.at(-1)?.message, 'updater.timeout');
});

test('检查更新时应将当前界面语言透传给 check_github_update', async () => {
  const { setLocale } = await import('$lib/i18n/index.ts');
  setLocale('en');
  try {
    const harness = createHarness({
      checkedRelease: releaseInfo({ available: false, autoUpdateReady: false }),
    });
    await createUpdateFlow(harness.dependencies)();
    assert.deepEqual(
      harness.commands.find(({ command }) => command === 'check_github_update')?.args,
      { locale: 'en' },
    );
  } finally {
    setLocale('zh-CN');
  }
});

