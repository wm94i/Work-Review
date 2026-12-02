import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import { relaunch as relaunchApp } from '@tauri-apps/plugin-process';
import { open as openExternal } from '@tauri-apps/plugin-shell';
import { confirm as openConfirm, type ConfirmOptions } from '$lib/stores/confirm.ts';
import { resolveExternalHref } from '$lib/actions/externalLinks.ts';
import { showToast as defaultShowToast, type ToastType } from '$lib/stores/toast.ts';
import { t } from '$lib/i18n/index.ts';

const UPDATE_STATUS_EVENT = 'update-status';

function defaultInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return tauriInvoke<T>(command, args);
}

let sharedRuntimeUpdateInFlight = false;

export interface GithubUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  available: boolean;
  autoUpdateReady: boolean;
  prerelease: boolean;
  releaseUrl: string;
  body: string | null;
  source: string | null;
}

export interface GithubUpdateInstallResult {
  updated: boolean;
  available: boolean;
  version: string | null;
  source: string | null;
  message: string;
  attemptedSources: string[];
}

export interface GithubUpdateStatusPayload {
  stage: string;
  message: string;
  source: string | null;
  version: string | null;
  downloadedBytes: number | null;
  totalBytes: number | null;
  percent: number | null;
}

export interface RunUpdateFlowOptions {
  silentWhenUpToDate?: boolean;
  confirmBeforeDownload?: boolean;
  notifyOnly?: boolean;
  silentOnError?: boolean;
  onStatusChange?: (status: string) => void;
  onUpdateAvailable?: (release: GithubUpdateInfo) => void;
  onProgress?: (payload: GithubUpdateStatusPayload, localizedMessage: string) => void;
}

export type RunUpdateFlowResult =
  | { skipped: true; reason: 'in-flight' }
  | { updated: false; available: false }
  | {
      updated: false;
      available: true;
      notified: true;
      release: GithubUpdateInfo;
    }
  | {
      updated: false;
      available: true;
      autoUpdateReady: false;
      releaseUrl: string;
    }
  | { updated: false; cancelled: true }
  | { updated: true; handoffToInstaller: true }
  | { updated: true }
  | { updated: false; error: string };

export type RunUpdateFlow = (
  options?: RunUpdateFlowOptions,
) => Promise<RunUpdateFlowResult>;

export interface UpdateFlowDependencies {
  invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  listen: <T>(
    event: string,
    handler: (event: { payload: T }) => void,
  ) => Promise<() => void>;
  relaunch: () => Promise<void>;
  open: (url: string) => Promise<void>;
  confirm: (options?: ConfirmOptions) => Promise<boolean>;
  showToast: (message: unknown, type?: ToastType, duration?: number) => void;
  translate: (key: string, params?: Record<string, unknown>) => string;
  warn: (message: string, error: unknown) => void;
  error: (message: string, error: unknown) => void;
}

export function localizeRuntimeStatusMessage(
  message: unknown,
  translate: UpdateFlowDependencies['translate'],
): string {
  const text = String(message || '').trim();
  if (!text) {
    return '';
  }

  let matched = text.match(/^正在检查更新源\s+(.+)\.\.\.$/);
  if (matched) {
    return translate('updater.checkingSource', { sourceLabel: matched[1] });
  }

  matched = text.match(/^发现新版本\s+(.+?)，准备从\s+(.+)\s+下载\.\.\.$/);
  if (matched) {
    return translate('updater.preparingDownload', {
      version: matched[1],
      sourceLabel: matched[2],
    });
  }

  matched = text.match(/^更新安装完成，来源\s+(.+)$/);
  if (matched) {
    return translate('updater.installedFromSource', { sourceLabel: matched[1] });
  }

  matched = text.match(/^未找到可用于版本\s+(.+)\s+的在线更新源$/);
  if (matched) {
    return translate('updater.noSourceForVersion', { version: matched[1] });
  }

  matched = text.match(/^在线更新失败，已尝试全部更新源：(.+)$/);
  if (matched) {
    return translate('updater.failedWithDetails', { details: matched[1] });
  }

  if (text === '在线更新已完成') {
    return translate('updater.completed');
  }

  if (text === '当前未发现可安装的在线更新') {
    return translate('updater.noInstallAvailable');
  }

  matched = text.match(/^正在下载更新\s+(\d+)%（(.+)）$/);
  if (matched) {
    return translate('updater.downloadingPercent', {
      percent: matched[1],
      sourceLabel: matched[2],
    });
  }

  matched = text.match(/^正在下载更新\s+([\d.]+)\s*MB（(.+)）$/);
  if (matched) {
    return translate('updater.downloadingSize', {
      size: matched[1],
      sourceLabel: matched[2],
    });
  }

  matched = text.match(/^下载(?:及校验)?完成，正在安装（(.+)）\.\.\.$/);
  if (matched) {
    return translate('updater.installingFromSource', { sourceLabel: matched[1] });
  }

  matched = text.match(/^源\s+(.+)\s+更新失败，准备尝试下一个源\.\.\.$/);
  if (matched) {
    return translate('updater.sourceFailedRetrying', { sourceLabel: matched[1] });
  }

  // 未识别的后端状态不能直接透出，避免在非中文界面泄漏中文消息。
  return translate('updater.inProgress');
}

export function createUpdateFlow(dependencies: UpdateFlowDependencies): RunUpdateFlow {
  const {
    invoke,
    listen,
    relaunch,
    open,
    confirm,
    showToast,
    translate,
    warn,
    error: logError,
  } = dependencies;

  const isRuntimeSingleton = dependencies.invoke === defaultInvoke;
  let updateInFlight = false;
  let runtimePlatformPromise: Promise<string> | null = null;

  async function getRuntimePlatform(): Promise<string> {
    if (!runtimePlatformPromise) {
      runtimePlatformPromise = invoke<string>('get_runtime_platform').catch((error) => {
        runtimePlatformPromise = null;
        throw error;
      });
    }

    return runtimePlatformPromise;
  }

  return async function runUpdateFlow(options = {}): Promise<RunUpdateFlowResult> {
    const {
      silentWhenUpToDate = false,
      confirmBeforeDownload = true,
      notifyOnly = false,
      silentOnError = false,
      onStatusChange = () => {},
      onUpdateAvailable,
      onProgress,
    } = options;

    if (updateInFlight || (isRuntimeSingleton && sharedRuntimeUpdateInFlight)) {
      return { skipped: true, reason: 'in-flight' };
    }

    updateInFlight = true;
    if (isRuntimeSingleton) {
      sharedRuntimeUpdateInFlight = true;
    }

    try {
      onStatusChange(translate('updater.checking'));

      const releaseInfo = await invoke<GithubUpdateInfo>('check_github_update');
      await invoke<void>('update_last_check_time').catch((error) => {
        warn('记录更新检查时间失败:', error);
      });

      if (!releaseInfo.available) {
        onStatusChange(silentWhenUpToDate ? '' : translate('updater.upToDate'));
        return { updated: false, available: false };
      }

      if (notifyOnly) {
        onStatusChange('');
        onUpdateAvailable?.(releaseInfo);
        return {
          updated: false,
          available: true,
          notified: true,
          release: releaseInfo,
        };
      }

      if (!releaseInfo.autoUpdateReady) {
        onStatusChange(translate('updater.availableManual'));
        showToast(translate('updater.availableManual'), 'info', 4500);

        if ((confirmBeforeDownload || releaseInfo.prerelease) && releaseInfo.releaseUrl) {
          const shouldOpenRelease = await confirm({
            title: translate(releaseInfo.prerelease ? 'updater.prereleaseTitle' : 'updater.newVersionTitle'),
            message: translate(releaseInfo.prerelease ? 'updater.prereleaseManualMessage' : 'updater.openReleaseMessage', {
              version: releaseInfo.latestVersion,
            }) + (releaseInfo.source === 'portable-release-api' ? `\n\n${translate('updater.portableUpdateHint')}` : ''),
            confirmText: translate('updater.openRelease'),
            cancelText: translate('updater.later'),
            tone: releaseInfo.prerelease ? 'warning' : 'info',
          });

          if (shouldOpenRelease) {
            const safeReleaseUrl = resolveExternalHref(releaseInfo.releaseUrl);
            if (safeReleaseUrl && safeReleaseUrl.startsWith('https://')) {
              await open(releaseInfo.releaseUrl);
            }
          }
        }

        return {
          updated: false,
          available: true,
          autoUpdateReady: false,
          releaseUrl: releaseInfo.releaseUrl,
        };
      }

      if (confirmBeforeDownload || releaseInfo.prerelease) {
        const shouldStart = await confirm({
          title: translate(releaseInfo.prerelease ? 'updater.prereleaseTitle' : 'updater.newVersionTitle'),
          message: translate(releaseInfo.prerelease ? 'updater.prereleaseMessage' : 'updater.startUpdateMessage', {
            version: releaseInfo.latestVersion,
          }),
          confirmText: translate('updater.startUpdate'),
          cancelText: translate('updater.later'),
          tone: releaseInfo.prerelease ? 'warning' : 'info',
        });

        if (!shouldStart) {
          onStatusChange('');
          return { updated: false, cancelled: true };
        }
      }

      const unlistenUpdateStatus = await listen<
        GithubUpdateStatusPayload | null | undefined
      >(
        UPDATE_STATUS_EVENT,
        (event) => {
          const payload = event.payload;
          if (!payload) return;
          const localized = payload.message
            ? localizeRuntimeStatusMessage(payload.message, translate)
            : '';
          if (localized) {
            onStatusChange(localized);
          }
          onProgress?.(payload, localized);
        },
      );

      try {
        await invoke<GithubUpdateInstallResult>('download_and_install_github_update', {
          expectedVersion: releaseInfo.latestVersion,
        });
      } finally {
        await unlistenUpdateStatus();
      }

      const runtimePlatform = await getRuntimePlatform();
      if (runtimePlatform === 'windows') {
        onStatusChange(translate('updater.installerStartedStatus'));
        showToast(translate('updater.installerStartedToast'), 'success');
        await invoke<void>('quit_app_for_update');
        return { updated: true, handoffToInstaller: true };
      }

      onStatusChange(translate('updater.restarting'));
      await relaunch();
      return { updated: true };
    } catch (error) {
      const errMsg = String(error);
      logError('检查更新失败:', error);

      if (silentOnError) {
        onStatusChange('');
        return { updated: false, error: errMsg };
      }

      const lowerErr = errMsg.toLowerCase();
      if (lowerErr.includes('timeout') || lowerErr.includes('timed out')) {
        onStatusChange(translate('updater.failed'));
        showToast(translate('updater.timeout'), 'error');
      } else if (
        lowerErr.includes('download request failed')
        || lowerErr.includes('failed to download')
        || lowerErr.includes('network')
      ) {
        onStatusChange(translate('updater.failed'));
        showToast(translate('updater.failedAllSources'), 'error');
      } else {
        onStatusChange(translate('updater.failed'));
        showToast(translate('updater.failed'), 'error');
      }

      await confirm({
        title: translate('updater.errorTitle'),
        message: translate('updater.errorMessage', { error: errMsg }),
        confirmText: translate('updater.acknowledge'),
        cancelText: translate('updater.retryLater'),
        tone: 'error',
      });

      return { updated: false, error: errMsg };
    } finally {
      updateInFlight = false;
      if (isRuntimeSingleton) {
        sharedRuntimeUpdateInFlight = false;
      }
    }
  };
}

export const runUpdateFlow: RunUpdateFlow = createUpdateFlow({
  invoke: defaultInvoke,
  listen: <T>(event: string, handler: (event: { payload: T }) => void) =>
    tauriListen<T>(event, handler),
  relaunch: relaunchApp,
  open: (url: string) => openExternal(url),
  confirm: openConfirm,
  showToast: defaultShowToast,
  translate: t,
  warn: (message: string, error: unknown) => console.warn(message, error),
  error: (message: string, error: unknown) => console.error(message, error),
});

export interface InstallConfirmedUpdateCallbacks {
  onStart?: (initialMessage: string) => void;
  onProgress?: (payload: GithubUpdateStatusPayload, localizedMessage: string) => void;
  onRestarting?: (message: string) => void;
  onInstallerHandoff?: (message: string) => void;
  onError?: (localizedSummary: string, rawError: string) => void;
}

export interface InstallConfirmedUpdateDependencies {
  invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
  listen: <T>(
    event: string,
    handler: (event: { payload: T }) => void,
  ) => Promise<() => void>;
  relaunch: () => Promise<void>;
  open: (url: string) => Promise<void>;
  showToast: (message: unknown, type?: ToastType, duration?: number) => void;
  translate: (key: string, params?: Record<string, unknown>) => string;
  error: (message: string, error: unknown) => void;
}

export type InstallConfirmedUpdateResult =
  | RunUpdateFlowResult
  | { updated: true; restartRequired: true; error: string };

export async function openSafeReleaseUrl(
  url: string,
  openFn: (url: string) => Promise<void> = openExternal,
): Promise<boolean> {
  const safeUrl = resolveExternalHref(url);
  if (!safeUrl || !safeUrl.startsWith('https://')) {
    return false;
  }
  await openFn(safeUrl);
  return true;
}

export async function installConfirmedUpdate(
  releaseInfo: GithubUpdateInfo,
  callbacks: InstallConfirmedUpdateCallbacks = {},
  dependencies: Partial<InstallConfirmedUpdateDependencies> = {},
): Promise<InstallConfirmedUpdateResult> {
  const invokeFn = dependencies.invoke ?? defaultInvoke;
  const listenFn = dependencies.listen
    ?? (<T>(event: string, handler: (event: { payload: T }) => void) =>
      tauriListen<T>(event, handler));
  const relaunchFn = dependencies.relaunch ?? relaunchApp;
  const openFn = dependencies.open ?? openExternal;
  const showToastFn = dependencies.showToast ?? defaultShowToast;
  const translateFn = dependencies.translate ?? t;
  const logErrorFn = dependencies.error ?? ((message: string, error: unknown) => console.error(message, error));

  if (sharedRuntimeUpdateInFlight) {
    return { skipped: true, reason: 'in-flight' };
  }

  if (!releaseInfo.autoUpdateReady) {
    await openSafeReleaseUrl(releaseInfo.releaseUrl, openFn);
    return {
      updated: false,
      available: true,
      autoUpdateReady: false,
      releaseUrl: releaseInfo.releaseUrl,
    };
  }

  sharedRuntimeUpdateInFlight = true;
  let unlisten: (() => void) | null = null;

  try {
    try {
      callbacks.onStart?.(translateFn('updater.inProgress'));
      unlisten = await listenFn<GithubUpdateStatusPayload | null | undefined>(
        UPDATE_STATUS_EVENT,
        (event) => {
          const payload = event.payload;
          if (!payload) return;
          const localized = payload.message
            ? localizeRuntimeStatusMessage(payload.message, translateFn)
            : '';
          callbacks.onProgress?.(payload, localized);
        },
      );

      await invokeFn<GithubUpdateInstallResult>('download_and_install_github_update', {
        expectedVersion: releaseInfo.latestVersion,
      });
    } catch (error) {
      const errMsg = String(error);
      logErrorFn('安装更新失败:', error);
      const lowerErr = errMsg.toLowerCase();
      let summary = translateFn('updater.failed');
      if (lowerErr.includes('timeout') || lowerErr.includes('timed out')) {
        summary = translateFn('updater.timeout');
      } else if (
        lowerErr.includes('download request failed')
        || lowerErr.includes('failed to download')
        || lowerErr.includes('network')
      ) {
        summary = translateFn('updater.failedAllSources');
      }
      callbacks.onError?.(summary, errMsg);
      return { updated: false, error: errMsg };
    } finally {
      if (unlisten) {
        try {
          unlisten();
        } catch {}
        unlisten = null;
      }
    }

    // 下载与安装已成功完成：将退出/重启与下载安装失败分开处理，避免已安装完成却误报“更新失败”。
    try {
      const runtimePlatform = await invokeFn<string>('get_runtime_platform');
      if (runtimePlatform === 'windows') {
        const handoffMessage = translateFn('updater.installerStartedStatus');
        callbacks.onInstallerHandoff?.(handoffMessage);
        showToastFn(translateFn('updater.installerStartedToast'), 'success');
        await invokeFn<void>('quit_app_for_update');
        return { updated: true, handoffToInstaller: true };
      }

      const restartingMessage = translateFn('updater.restarting');
      callbacks.onRestarting?.(restartingMessage);
      await relaunchFn();
      return { updated: true };
    } catch (handoffError) {
      const errMsg = String(handoffError);
      logErrorFn('更新已安装，但重启应用失败:', handoffError);
      const restartErrorSummary = translateFn('settingsGeneral.permissionsRelaunchFailed', {
        error: errMsg,
      });
      showToastFn(restartErrorSummary, 'warning', 6000);
      callbacks.onError?.(translateFn('updater.completed'), restartErrorSummary);
      return { updated: true, restartRequired: true, error: errMsg };
    }
  } finally {
    sharedRuntimeUpdateInFlight = false;
  }
}
