<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { relaunch } from '@tauri-apps/plugin-process';
  import { locale, t, type InterpolationParams } from '$lib/i18n/index.ts';
  import { portalToBody } from '$lib/actions/portal.ts';
  import { trapFocus } from '$lib/utils/focusTrap.ts';
  import { showToast } from '$lib/stores/toast.ts';
  import {
    applyUpdateProgress,
    beginUpdateInstall,
    closeUpdateModal,
    extractReleaseHighlights,
    formatUpdateBytesMb,
    isUpdateBusy,
    markUpdateInstallerHandoff,
    markUpdateRestarting,
    setUpdateError,
    setUpdateRestartRequired,
    updaterStore,
  } from '$lib/stores/updater.ts';
  import {
    installConfirmedUpdate,
    openSafeReleaseUrl,
  } from '$lib/utils/updater.ts';
  import { fetchMacosLocalSigningStatus } from '$lib/utils/macosLocalSigning.ts';

  const currentLocale = $derived($locale);
  const tr = $derived((key: string, params: InterpolationParams = {}) => {
    void currentLocale;
    return t(key, params);
  });

  const uiState = $derived($updaterStore);
  const release = $derived(uiState.availableUpdate);
  const busy = $derived(isUpdateBusy(uiState.phase));
  const highlights = $derived(extractReleaseHighlights(release?.body));
  const isPortable = $derived(release?.source === 'portable-release-api');

  let runtimePlatform = $state('');
  let localSigningActive = $state(false);
  let localSigningChecked = $state(false);
  let relaunching = $state(false);
  const isVerificationFallback = $derived(
    Boolean(release)
    && !release?.autoUpdateReady
    && !isPortable
    && (
      release?.source === 'github-release-mirror'
      || runtimePlatform === 'macos'
      || runtimePlatform === 'windows'
    ),
  );

  $effect(() => {
    if (!uiState.modalOpen || runtimePlatform) {
      return;
    }
    invoke<string>('get_runtime_platform')
      .then((platform) => {
        runtimePlatform = platform;
      })
      .catch(() => {
        runtimePlatform = '';
      });
  });

  $effect(() => {
    if (!uiState.modalOpen) {
      localSigningChecked = false;
      return;
    }
    if (runtimePlatform !== 'macos' || localSigningChecked) {
      return;
    }
    localSigningChecked = true;
    fetchMacosLocalSigningStatus().then((status) => {
      localSigningActive = Boolean(
        status
        && (
          status.signatureKind === 'developerId'
          || (status.isLocalSigned && (!status.isManagedLocalSigner || status.hasKeychainIdentity))
        ),
      );
    });
  });

  const progressPercent = $derived(
    typeof uiState.progress?.percent === 'number'
      ? Math.max(0, Math.min(100, uiState.progress.percent))
      : null,
  );
  const downloadedLabel = $derived(formatUpdateBytesMb(uiState.progress?.downloadedBytes));
  const totalLabel = $derived(formatUpdateBytesMb(uiState.progress?.totalBytes));

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && uiState.modalOpen && !busy) {
      event.preventDefault();
      event.stopImmediatePropagation();
      closeUpdateModal();
    }
  }

  async function handleOpenReleasePage(): Promise<void> {
    if (!release?.releaseUrl) return;
    try {
      const opened = await openSafeReleaseUrl(release.releaseUrl);
      if (!opened) {
        showToast(tr('updater.failed'), 'error');
        return;
      }
      if (!busy) {
        closeUpdateModal();
      }
    } catch (error) {
      console.error('打开发布页失败:', error);
      showToast(tr('updater.failed'), 'error');
    }
  }

  async function handleStartInstall(): Promise<void> {
    if (!release || busy) return;
    if (!release.autoUpdateReady) {
      await handleOpenReleasePage();
      return;
    }

    const result = await installConfirmedUpdate(release, {
      onStart: (initialMessage) => {
        beginUpdateInstall(initialMessage);
      },
      onProgress: (payload, localizedMessage) => {
        applyUpdateProgress({
          stage: payload.stage,
          message: localizedMessage,
          percent: payload.percent,
          downloadedBytes: payload.downloadedBytes,
          totalBytes: payload.totalBytes,
          sourceLabel: payload.source,
        });
      },
      onInstallerHandoff: (message) => {
        markUpdateInstallerHandoff(message);
      },
      onRestarting: (message) => {
        markUpdateRestarting(message);
      },
      onError: (summary, rawError) => {
        setUpdateError(
          rawError && rawError !== summary
            ? `${summary}\n${rawError}`
            : summary,
        );
      },
    });

    if ('skipped' in result && result.skipped) {
      showToast(tr('updater.inProgress'), 'info');
    } else if ('restartRequired' in result && result.restartRequired) {
      const detail = result.error
        ? tr('settingsGeneral.permissionsRelaunchFailed', { error: result.error })
        : '';
      setUpdateRestartRequired(
        detail ? `${tr('updater.completed')}\n${detail}` : tr('updater.completed'),
      );
    }
  }

  async function handleManualRelaunch(): Promise<void> {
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
</script>

<svelte:window onkeydowncapture={handleKeydown} />

{#if uiState.modalOpen && release}
  <div
    use:portalToBody
    class="fixed inset-0 z-[195] flex items-center justify-center px-4 py-6 bg-slate-950/50 backdrop-blur-md animate-fadeIn"
  >
    <div
      use:trapFocus
      class="w-full max-w-[480px] rounded-[var(--radius-lg)] border border-slate-200 dark:border-[#30363d] bg-white dark:bg-[#161b22] shadow-2xl shadow-slate-950/25 dark:shadow-black/50 p-6"
      role="dialog"
      aria-modal="true"
      aria-labelledby="update-dialog-title"
    >
      <!-- Header -->
      <div class="flex items-start gap-3.5">
        <div class="w-11 h-11 rounded-xl overflow-hidden shadow-sm ring-1 ring-slate-200/70 dark:ring-[#30363d] shrink-0">
          <img src="/icons/256x256.png" alt="Work Review" class="w-full h-full object-cover" />
        </div>
        <div class="min-w-0 flex-1">
          <div class="flex items-center gap-2 flex-wrap">
            <h3 id="update-dialog-title" class="text-base font-semibold text-slate-900 dark:text-[#e6edf3]">
              {release.prerelease ? tr('updater.prereleaseTitle') : tr('updater.newVersionTitle')}
            </h3>
            {#if release.prerelease}
              <span class="inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-semibold bg-amber-100 text-amber-800 dark:bg-amber-950/60 dark:text-amber-300">
                {tr('updater.prereleaseBadge')}
              </span>
            {/if}
          </div>
          <p class="mt-1 text-xs font-medium text-slate-500 dark:text-[#8b949e]">
            v{release.currentVersion} → v{release.latestVersion}
          </p>
        </div>
        {#if !busy}
          <button
            type="button"
            onclick={() => closeUpdateModal()}
            aria-label={tr('updater.later')}
            class="rounded-lg p-1.5 text-slate-400 hover:text-slate-600 hover:bg-slate-100 dark:hover:text-[#c9d1d9] dark:hover:bg-[#21262d] transition-colors"
          >
            <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24" aria-hidden="true">
              <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
            </svg>
          </button>
        {/if}
      </div>

      <!-- Body -->
      {#if uiState.phase === 'available'}
        <div class="mt-4 space-y-3">
          {#if release.prerelease}
            <div class="rounded-[var(--radius-md)] border border-amber-200/80 dark:border-amber-800/60 bg-amber-50/80 dark:bg-amber-950/30 px-3.5 py-2.5 text-xs leading-5 text-amber-800 dark:text-amber-200">
              {tr('updater.prereleaseRiskNote')}
            </div>
          {/if}

          {#if isPortable}
            <div class="rounded-[var(--radius-md)] border border-blue-200/80 dark:border-blue-800/60 bg-blue-50/75 dark:bg-blue-950/30 px-3.5 py-2.5 text-xs leading-5 text-blue-800 dark:text-blue-200">
              {tr('updater.portableUpdateHint')}
            </div>
          {:else if !release.autoUpdateReady}
            <p class="text-sm leading-6 text-slate-600 dark:text-[#adbac7]">
              {tr(
                isVerificationFallback ? 'updater.verificationFallbackNote' : 'updater.manualDownloadNote',
                { version: release.latestVersion },
              )}
            </p>
          {/if}

          {#if highlights.length > 0}
            <div class="rounded-[var(--radius-md)] border border-slate-200/80 dark:border-[#30363d] bg-slate-50/75 dark:bg-[#0d1117]/70 p-3.5">
              <div class="text-xs font-semibold text-slate-700 dark:text-[#c9d1d9]">
                {tr('updater.releaseNotesTitle')}
              </div>
              <ul class="mt-2 max-h-40 overflow-y-auto space-y-1.5 pr-1 text-xs leading-5 text-slate-600 dark:text-[#8b949e]">
                {#each highlights as item}
                  <li class="flex items-start gap-2">
                    <span class="mt-2 h-1 w-1 shrink-0 rounded-full bg-slate-400 dark:bg-[#6e7681]"></span>
                    <span class="min-w-0 break-words">{item}</span>
                  </li>
                {/each}
              </ul>
            </div>
          {/if}

          {#if runtimePlatform === 'macos' && release.autoUpdateReady}
            <p class="text-xs leading-5 text-slate-500 dark:text-[#8b949e]">
              {tr(localSigningActive ? 'updater.macosUpgradeNoteLocalSigned' : 'updater.macosUpgradeNote')}
            </p>
          {/if}
        </div>
      {:else if uiState.phase === 'error'}
        <div
          aria-live="polite"
          class="mt-4 rounded-[var(--radius-md)] border border-rose-200/80 dark:border-rose-800/60 bg-rose-50/80 dark:bg-rose-950/30 px-3.5 py-3 text-xs leading-5 text-rose-700 dark:text-rose-200 whitespace-pre-line break-words"
        >
          {uiState.errorMessage || tr('updater.failed')}
        </div>
      {:else}
        <div class="mt-4 rounded-[var(--radius-md)] border border-slate-200/80 dark:border-[#30363d] bg-slate-50/80 dark:bg-[#0d1117]/70 p-4 space-y-2.5">
          <div
            aria-live="polite"
            class="flex items-center justify-between gap-2 text-xs font-medium text-slate-700 dark:text-[#e6edf3]"
          >
            <span class="truncate">{uiState.progress?.message || tr('updater.inProgress')}</span>
            {#if progressPercent !== null}
              <span class="shrink-0 tabular-nums text-indigo-600 dark:text-indigo-400">{progressPercent}%</span>
            {/if}
          </div>

          <div
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={progressPercent ?? undefined}
            aria-label={uiState.progress?.message || tr('updater.inProgress')}
            class="h-2 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-[#21262d]"
          >
            {#if progressPercent !== null}
              <div
                class="h-full rounded-full bg-indigo-500 transition-[width] duration-200"
                style={`width: ${progressPercent}%`}
              ></div>
            {:else}
              <div class="h-full w-2/5 rounded-full bg-indigo-500/80 animate-pulse"></div>
            {/if}
          </div>

          {#if downloadedLabel || uiState.progress?.sourceLabel}
            <div class="flex items-center justify-between gap-2 text-[11px] text-slate-500 dark:text-[#8b949e]">
              <span>
                {#if downloadedLabel && totalLabel}
                  {downloadedLabel} / {totalLabel}
                {:else if downloadedLabel}
                  {downloadedLabel}
                {/if}
              </span>
              {#if uiState.progress?.sourceLabel}
                <span class="truncate">{uiState.progress.sourceLabel}</span>
              {/if}
            </div>
          {/if}
        </div>
      {/if}

      <!-- Footer -->
      <div class="mt-5 flex items-center justify-between gap-2 flex-wrap">
        <div>
          {#if release.releaseUrl && !busy}
            <button
              type="button"
              onclick={handleOpenReleasePage}
              class="text-xs font-medium text-slate-500 hover:text-indigo-600 dark:text-[#8b949e] dark:hover:text-indigo-400 transition-colors"
            >
              {tr('updater.viewFullNotes')}
            </button>
          {/if}
        </div>

        <div class="flex items-center gap-2.5">
          {#if uiState.phase === 'available'}
            <button
              type="button"
              onclick={() => closeUpdateModal()}
              class="inline-flex min-h-9 items-center justify-center rounded-[var(--radius-md)] border border-slate-200 dark:border-[#30363d] bg-white dark:bg-[#21262d] px-4 text-xs font-medium text-slate-700 dark:text-[#adbac7] transition-colors hover:bg-slate-50 dark:hover:bg-[#30363d]"
            >
              {tr('updater.later')}
            </button>
            <button
              type="button"
              onclick={handleStartInstall}
              class={`inline-flex min-h-9 items-center justify-center rounded-[var(--radius-md)] px-4 text-xs font-semibold text-white transition-colors ${
                release.prerelease
                  ? 'bg-amber-500 hover:bg-amber-600'
                  : 'bg-indigo-500 hover:bg-indigo-600'
              }`}
            >
              {release.autoUpdateReady ? tr('updater.updateAndRestart') : tr('updater.openRelease')}
            </button>
          {:else if uiState.phase === 'error'}
            <button
              type="button"
              onclick={() => closeUpdateModal()}
              class="inline-flex min-h-9 items-center justify-center rounded-[var(--radius-md)] border border-slate-200 dark:border-[#30363d] bg-white dark:bg-[#21262d] px-3.5 text-xs font-medium text-slate-700 dark:text-[#adbac7] transition-colors hover:bg-slate-50 dark:hover:bg-[#30363d]"
            >
              {tr('updater.later')}
            </button>
            {#if uiState.restartRequired}
              <button
                type="button"
                onclick={handleManualRelaunch}
                disabled={relaunching}
                class="inline-flex min-h-9 items-center justify-center rounded-[var(--radius-md)] bg-indigo-500 hover:bg-indigo-600 disabled:opacity-50 px-4 text-xs font-semibold text-white transition-colors"
              >
                {relaunching ? tr('settingsGeneral.permissionsRestarting') : tr('settingsGeneral.permissionsRestart')}
              </button>
            {:else if release.autoUpdateReady}
              <button
                type="button"
                onclick={handleStartInstall}
                class="inline-flex min-h-9 items-center justify-center rounded-[var(--radius-md)] bg-indigo-500 hover:bg-indigo-600 px-4 text-xs font-semibold text-white transition-colors"
              >
                {tr('updater.retryNow')}
              </button>
            {/if}
          {:else}
            <button
              type="button"
              disabled
              class="inline-flex min-h-9 items-center justify-center gap-2 rounded-[var(--radius-md)] bg-indigo-500/75 px-4 text-xs font-semibold text-white cursor-not-allowed"
            >
              <svg class="h-3.5 w-3.5 animate-spin" fill="none" viewBox="0 0 24 24" aria-hidden="true">
                <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
                <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4z"></path>
              </svg>
              <span>{tr('updater.inProgress')}</span>
            </button>
          {/if}
        </div>
      </div>
    </div>
  </div>
{/if}
