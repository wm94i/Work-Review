<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { relaunch } from '@tauri-apps/plugin-process';
  import { locale, t, type InterpolationParams } from '$lib/i18n/index.ts';
  import { portalToBody } from '$lib/actions/portal.ts';
  import { trapFocus } from '$lib/utils/focusTrap.ts';
  import { showToast } from '$lib/stores/toast.ts';
  import { confirmAndEnableMacosLocalSigning } from '$lib/utils/macosLocalSigning.ts';

  type MacPermissionId = 'screen_capture' | 'accessibility' | 'input_monitoring';

  interface MacPermissionGuideState {
    platform: string;
    currentVersion: string;
    justUpdatedFrom: string | null;
    shouldPrompt: boolean;
    avatarEnabled: boolean;
    isAdhocSigned: boolean;
    isLocalSigned?: boolean;
    canEnableLocalSigning?: boolean;
    screenCapture: boolean;
    accessibility: boolean;
    inputMonitoring: boolean;
  }

  interface RawPermissionStatus {
    screen_capture: boolean;
    accessibility: boolean;
    input_monitoring: boolean;
  }

  interface PermissionRow {
    id: MacPermissionId;
    labelKey: string;
    descriptionKey: string;
    granted: boolean;
  }

  const DISMISS_KEY_PREFIX = 'work-review.macos-perm-guide-dismissed:';
  const POLL_INTERVAL_MS = 2000;

  const currentLocale = $derived($locale);
  const tr = $derived((key: string, params: InterpolationParams = {}) => {
    void currentLocale;
    return t(key, params);
  });

  let open = $state(false);
  let guideState = $state<MacPermissionGuideState | null>(null);
  let refreshing = false;
  let manualRefreshing = $state(false);
  let pendingRefresh = false;
  let pendingRefreshShowNotice = false;
  let openingId = $state<MacPermissionId | null>(null);
  let relaunching = $state(false);
  let enablingLocalSigning = $state(false);
  let openedAnySettings = $state(false);

  // macOS 三项核心权限始终完整展示（含 macOS 15+ 键盘联动所需的输入监控），与设置页保持一致。
  const rows = $derived.by<PermissionRow[]>(() => {
    if (!guideState) return [];
    return [
      {
        id: 'screen_capture',
        labelKey: 'settingsAppearance.avatarScreenCapturePermission',
        descriptionKey: 'settingsAppearance.avatarScreenCapturePermissionHint',
        granted: guideState.screenCapture,
      },
      {
        id: 'accessibility',
        labelKey: 'settingsAppearance.avatarAccessibilityPermission',
        descriptionKey: 'settingsAppearance.avatarAccessibilityPermissionHint',
        granted: guideState.accessibility,
      },
      {
        id: 'input_monitoring',
        labelKey: 'settingsAppearance.avatarInputMonitoringPermission',
        descriptionKey: 'settingsAppearance.avatarInputMonitoringPermissionHint',
        granted: guideState.inputMonitoring,
      },
    ];
  });

  const allRequiredGranted = $derived(rows.length > 0 && rows.every((row) => row.granted));
  const showRelaunchPrimary = $derived(
    openedAnySettings || Boolean(guideState && !guideState.screenCapture),
  );

  // 按版本号持久化“稍后处理”：用户显式关闭后，当前版本不再每次启动重复弹出；
  // 若后续升级到新版本，会自动以新版本号重新引导一次。
  function dismissStorageKey(version: string): string {
    return `${DISMISS_KEY_PREFIX}${version}`;
  }

  function isDismissedForVersion(version: string): boolean {
    const key = dismissStorageKey(version);
    try {
      if (typeof window.localStorage?.getItem === 'function' && window.localStorage.getItem(key) === '1') {
        return true;
      }
    } catch {
      // localStorage 不可用时降级检查 sessionStorage
    }
    try {
      return typeof window.sessionStorage?.getItem === 'function' && window.sessionStorage.getItem(key) === '1';
    } catch {
      return false;
    }
  }

  function pruneOldDismissKeys(storage: Storage, keepKey: string): void {
    try {
      const staleKeys: string[] = [];
      for (let index = 0; index < storage.length; index += 1) {
        const key = storage.key(index);
        if (key && key.startsWith(DISMISS_KEY_PREFIX) && key !== keepKey) {
          staleKeys.push(key);
        }
      }
      for (const staleKey of staleKeys) {
        storage.removeItem(staleKey);
      }
    } catch {
      // 存储枚举受限时跳过清理
    }
  }

  function markDismissedForVersion(version: string): void {
    const key = dismissStorageKey(version);
    try {
      if (typeof window.localStorage?.setItem === 'function') {
        pruneOldDismissKeys(window.localStorage, key);
        window.localStorage.setItem(key, '1');
        return;
      }
    } catch {
      // localStorage 不可用时降级写入 sessionStorage
    }
    try {
      if (typeof window.sessionStorage?.setItem === 'function') {
        pruneOldDismissKeys(window.sessionStorage, key);
        window.sessionStorage.setItem(key, '1');
      }
    } catch {
      // 浏览器存储不可用时忽略
    }
  }

  function dismissDialog(): void {
    if (guideState?.currentVersion) {
      markDismissedForVersion(guideState.currentVersion);
    }
    open = false;
  }

  async function refreshPermissions(showNotice = false): Promise<void> {
    if (!guideState) return;
    if (refreshing) {
      pendingRefresh = true;
      pendingRefreshShowNotice = pendingRefreshShowNotice || showNotice;
      return;
    }

    refreshing = true;
    if (showNotice) {
      manualRefreshing = true;
    }
    try {
      const status = await invoke<RawPermissionStatus | null>('check_permissions');
      if (!status || typeof status !== 'object') {
        if (showNotice) {
          showToast(tr('common.loadFailedRetry'), 'error');
        }
        return;
      }
      guideState = {
        ...guideState,
        screenCapture: Boolean(status.screen_capture),
        accessibility: Boolean(status.accessibility),
        inputMonitoring: Boolean(status.input_monitoring),
      };

      const nowReady =
        guideState.screenCapture
        && guideState.accessibility
        && guideState.inputMonitoring;

      if (nowReady) {
        open = false;
        showToast(tr('permissionGuide.allReadyToast'), 'success');
      } else if (showNotice) {
        showToast(tr('settingsGeneral.permissionsRefreshNotice'), 'info');
      }
    } catch (error) {
      console.warn('刷新 macOS 权限状态失败:', error);
      if (showNotice) {
        showToast(
          tr('settingsGeneral.permissionsLoadFailed', { error: String(error) }),
          'error',
        );
      }
    } finally {
      refreshing = false;
      manualRefreshing = false;
      if (pendingRefresh && open) {
        const nextShowNotice = pendingRefreshShowNotice;
        pendingRefresh = false;
        pendingRefreshShowNotice = false;
        void refreshPermissions(nextShowNotice);
      } else {
        pendingRefresh = false;
        pendingRefreshShowNotice = false;
      }
    }
  }

  async function handleOpenSettings(id: MacPermissionId, resetStale = false): Promise<void> {
    if (openingId) return;
    openingId = id;
    try {
      await invoke('open_permission_settings', { permission: id, resetStale });
      openedAnySettings = true;
    } catch (error) {
      console.error('打开系统权限设置失败:', error);
      showToast(tr('settingsGeneral.permissionsOpenFailed', { error: String(error) }), 'error');
    } finally {
      openingId = null;
    }
  }

  async function handleRelaunch(): Promise<void> {
    if (relaunching) return;
    relaunching = true;
    try {
      await relaunch();
    } catch (error) {
      console.error('重启应用失败:', error);
      showToast(tr('settingsGeneral.permissionsRelaunchFailed', { error: String(error) }), 'error');
      relaunching = false;
    }
  }

  async function handleEnableLocalSigning(): Promise<void> {
    if (enablingLocalSigning || !guideState) return;
    enablingLocalSigning = true;
    try {
      const hasGrantedPermissions =
        guideState.screenCapture || guideState.accessibility || guideState.inputMonitoring;
      const outcome = await confirmAndEnableMacosLocalSigning({ hasGrantedPermissions });
      if (outcome === 'enabled') {
        open = false;
      }
    } finally {
      enablingLocalSigning = false;
    }
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && open) {
      event.preventDefault();
      event.stopImmediatePropagation();
      dismissDialog();
    }
  }

  onMount(() => {
    let disposed = false;
    const timer = setTimeout(async () => {
      try {
        const state = await invoke<MacPermissionGuideState | null>(
          'get_macos_permission_guide_state',
        );
        if (disposed || !state || state.platform !== 'macos' || !state.shouldPrompt) {
          return;
        }
        const hasMissing =
          !state.screenCapture
          || !state.accessibility
          || !state.inputMonitoring;
        if (!hasMissing || isDismissedForVersion(state.currentVersion)) {
          return;
        }
        guideState = state;
        open = true;
      } catch (error) {
        console.warn('读取 macOS 权限引导状态失败:', error);
      }
    }, 650);

    return () => {
      disposed = true;
      clearTimeout(timer);
    };
  });

  $effect(() => {
    if (!open) return;

    const handleFocus = () => {
      void refreshPermissions(false);
    };
    window.addEventListener('focus', handleFocus);
    const pollTimer = setInterval(() => {
      void refreshPermissions(false);
    }, POLL_INTERVAL_MS);

    return () => {
      window.removeEventListener('focus', handleFocus);
      clearInterval(pollTimer);
    };
  });
</script>

<svelte:window onkeydowncapture={handleKeydown} />

{#if open && guideState && !allRequiredGranted}
  <div
    use:portalToBody
    class="fixed inset-0 z-[190] flex items-center justify-center px-4 py-6 bg-slate-950/50 backdrop-blur-md animate-fadeIn"
  >
    <div
      use:trapFocus
      class="w-full max-w-[468px] rounded-[var(--radius-lg)] border border-slate-200 dark:border-[#30363d] bg-white dark:bg-[#161b22] shadow-2xl shadow-slate-950/25 dark:shadow-black/50 p-6"
      role="dialog"
      aria-modal="true"
      aria-labelledby="mac-permission-guide-title"
    >
      <!-- Header -->
      <div class="flex items-start gap-3.5">
        <div class="w-11 h-11 rounded-xl overflow-hidden shadow-sm ring-1 ring-slate-200/70 dark:ring-[#30363d] shrink-0">
          <img src="/icons/256x256.png" alt="Work Review" class="w-full h-full object-cover" />
        </div>
        <div class="min-w-0 flex-1">
          <h3 id="mac-permission-guide-title" class="text-base font-semibold text-slate-900 dark:text-[#e6edf3]">
            {#if guideState.justUpdatedFrom}
              {tr('permissionGuide.updatedTitle', { version: guideState.currentVersion })}
            {:else}
              {tr('permissionGuide.missingTitle')}
            {/if}
          </h3>
          <p class="mt-1 text-xs leading-5 text-slate-500 dark:text-[#8b949e]">
            {#if guideState.justUpdatedFrom}
              {tr('permissionGuide.updatedSubtitle')}
            {:else}
              {tr('permissionGuide.missingSubtitle')}
            {/if}
          </p>
        </div>
        <button
          type="button"
          onclick={dismissDialog}
          aria-label={tr('permissionGuide.later')}
          class="rounded-lg p-1.5 text-slate-400 hover:text-slate-600 hover:bg-slate-100 dark:hover:text-[#c9d1d9] dark:hover:bg-[#21262d] transition-colors"
        >
          <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
          </svg>
        </button>
      </div>

      <!-- Permission Rows -->
      <div class="mt-4 space-y-2">
        {#each rows as row (row.id)}
          <div class="flex items-center justify-between gap-3 rounded-[var(--radius-md)] border border-slate-200/80 dark:border-[#30363d] bg-slate-50/75 dark:bg-[#0d1117]/65 px-3.5 py-2.5">
            <div class="flex items-center gap-2.5 min-w-0 flex-1">
              <span
                class={`h-2 w-2 shrink-0 rounded-full ${
                  row.granted ? 'bg-emerald-500' : 'bg-amber-500'
                }`}
              ></span>
              <div class="min-w-0 flex-1">
                <div class="text-sm font-medium text-slate-800 dark:text-[#e6edf3]">
                  {tr(row.labelKey)}
                </div>
                <div class="text-xs text-slate-500 dark:text-[#8b949e] truncate">
                  {tr(row.descriptionKey)}
                </div>
              </div>
            </div>

            {#if row.granted}
              <span class="shrink-0 inline-flex items-center rounded-full px-2.5 py-1 text-xs font-medium bg-emerald-50 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300">
                {tr('settingsGeneral.permissionsMacStatusAvailable')}
              </span>
            {:else}
              <button
                type="button"
                onclick={() => handleOpenSettings(row.id)}
                disabled={openingId !== null}
                class="shrink-0 inline-flex min-h-8 items-center justify-center rounded-lg bg-indigo-500 hover:bg-indigo-600 disabled:opacity-50 px-3 text-xs font-semibold text-white transition-colors"
              >
                {tr('permissionGuide.openSettings')}
              </button>
            {/if}
          </div>
        {/each}
      </div>

      <!-- Fallback collapsible guide -->
      <details class="mt-3 rounded-[var(--radius-md)] border border-slate-200/70 dark:border-[#30363d]/80 px-3.5 py-2 text-xs text-slate-500 dark:text-[#8b949e]">
        <summary class="cursor-pointer select-none font-medium text-slate-600 dark:text-[#adbac7]">
          {tr('permissionGuide.staleToggleSummary')}
        </summary>
        <p class="mt-2 leading-5">
          {tr('permissionGuide.staleToggleBody')}
        </p>
        {#if guideState.isAdhocSigned}
          <div class="mt-2.5 flex flex-wrap gap-2">
            {#each rows.filter((row) => !row.granted) as missingRow (missingRow.id)}
              <button
                type="button"
                onclick={() => handleOpenSettings(missingRow.id, true)}
                disabled={openingId !== null}
                class="inline-flex min-h-7 items-center justify-center rounded-md border border-amber-300/80 dark:border-amber-700/70 bg-amber-50/80 dark:bg-amber-950/40 px-2.5 py-1 text-[11px] font-medium text-amber-800 dark:text-amber-200 hover:bg-amber-100 dark:hover:bg-amber-900/40 disabled:opacity-50 transition-colors"
              >
                {tr('permissionGuide.resetAndOpen', { permission: tr(missingRow.labelKey) })}
              </button>
            {/each}
          </div>
        {/if}
      </details>

      <!-- Optional local fixed signing prompt -->
      {#if guideState.canEnableLocalSigning && !guideState.isLocalSigned}
        <div class="mt-3 flex items-center justify-between gap-3 rounded-[var(--radius-md)] border border-indigo-200/75 dark:border-indigo-800/60 bg-indigo-50/70 dark:bg-indigo-950/30 px-3.5 py-2.5">
          <div class="min-w-0 flex-1">
            <div class="text-xs font-semibold text-indigo-900 dark:text-indigo-200">
              {tr('localSigning.guideBannerTitle')}
            </div>
            <p class="mt-0.5 text-[11px] leading-4 text-indigo-700/90 dark:text-indigo-300/90">
              {tr('localSigning.guideBannerBody')}
            </p>
          </div>
          <button
            type="button"
            onclick={handleEnableLocalSigning}
            disabled={enablingLocalSigning}
            class="shrink-0 inline-flex min-h-8 items-center justify-center rounded-lg border border-indigo-300/90 dark:border-indigo-700/80 bg-white dark:bg-[#161b22] px-3 text-xs font-semibold text-indigo-700 dark:text-indigo-300 hover:bg-indigo-50 dark:hover:bg-indigo-950/50 disabled:opacity-50 transition-colors"
          >
            {enablingLocalSigning ? tr('localSigning.enabling') : tr('localSigning.enableButton')}
          </button>
        </div>
      {/if}

      <!-- Footer -->
      <div class="mt-5 flex items-center justify-between gap-2 flex-wrap">
        <button
          type="button"
          onclick={() => refreshPermissions(true)}
          disabled={manualRefreshing}
          class="inline-flex min-h-9 items-center justify-center rounded-[var(--radius-md)] border border-slate-200 dark:border-[#30363d] bg-white dark:bg-[#21262d] px-3 text-xs font-medium text-slate-700 dark:text-[#adbac7] transition-colors hover:bg-slate-50 dark:hover:bg-[#30363d] disabled:opacity-50"
        >
          {manualRefreshing ? tr('settingsGeneral.permissionsRefreshing') : tr('settingsGeneral.permissionsRefresh')}
        </button>

        <div class="flex items-center gap-2">
          <button
            type="button"
            onclick={dismissDialog}
            class="inline-flex min-h-9 items-center justify-center rounded-[var(--radius-md)] border border-slate-200 dark:border-[#30363d] bg-white dark:bg-[#21262d] px-3.5 text-xs font-medium text-slate-700 dark:text-[#adbac7] transition-colors hover:bg-slate-50 dark:hover:bg-[#30363d]"
          >
            {tr('permissionGuide.later')}
          </button>
          {#if showRelaunchPrimary}
            <button
              type="button"
              onclick={handleRelaunch}
              disabled={relaunching}
              class="inline-flex min-h-9 items-center justify-center rounded-[var(--radius-md)] bg-indigo-500 hover:bg-indigo-600 disabled:opacity-50 px-4 text-xs font-semibold text-white transition-colors"
            >
              {relaunching ? tr('settingsGeneral.permissionsRestarting') : tr('settingsGeneral.permissionsRestart')}
            </button>
          {/if}
        </div>
      </div>
    </div>
  </div>
{/if}
