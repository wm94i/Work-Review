import { writable, type Readable } from 'svelte/store';
import type { GithubUpdateInfo } from '$lib/utils/updater.ts';

export type UpdateModalPhase =
  | 'available'
  | 'downloading'
  | 'installing'
  | 'restarting'
  | 'handoff'
  | 'error';

export interface UpdateProgressSnapshot {
  stage: string;
  message: string;
  percent: number | null;
  downloadedBytes: number | null;
  totalBytes: number | null;
  sourceLabel: string | null;
}

export interface UpdaterUiState {
  availableUpdate: GithubUpdateInfo | null;
  modalOpen: boolean;
  phase: UpdateModalPhase;
  progress: UpdateProgressSnapshot | null;
  errorMessage: string | null;
  restartRequired: boolean;
}

const INITIAL_STATE: UpdaterUiState = {
  availableUpdate: null,
  modalOpen: false,
  phase: 'available',
  progress: null,
  errorMessage: null,
  restartRequired: false,
};

const { subscribe, set, update } = writable<UpdaterUiState>(INITIAL_STATE);

export const updaterStore: Readable<UpdaterUiState> = {
  subscribe,
};

export function isUpdateBusy(phase: UpdateModalPhase): boolean {
  return (
    phase === 'downloading'
    || phase === 'installing'
    || phase === 'restarting'
    || phase === 'handoff'
  );
}

/**
 * 从 GitHub Release Markdown 正文中提取精简纯文本要点（最多 6 条）。
 * 自动跳过顶部多语言链接、分隔线与末尾的 macOS 安装样板段落，绝不输出原始 HTML。
 */
export function extractReleaseHighlights(
  body: string | null | undefined,
  maxItems = 6,
): string[] {
  if (!body || typeof body !== 'string') {
    return [];
  }

  const lines = body.split(/\r?\n/);
  const items: string[] = [];
  let inCodeFence = false;

  for (const rawLine of lines) {
    const trimmed = rawLine.trim();
    if (/^```/.test(trimmed)) {
      inCodeFence = !inCodeFence;
      continue;
    }
    if (inCodeFence || !trimmed) continue;

    // 遇到文末 macOS 安装或升级样板段即截断（兼容简繁中英文标题），避免在弹窗里重复大段终端命令
    if (/^#{1,6}\s+(?:macOS\s+(?:安装|安裝|install)|(?:Upgrading|Before updating|升级|升級).*)/i.test(trimmed)) {
      break;
    }

    // 跳过顶部/底部语言切换链接、水平分隔线与纯标题
    if (
      /^(?:\*\*)?\[(?:English|繁體中文|中文变更记录|簡體中文變更記錄)/.test(trimmed)
      || /^---+$/.test(trimmed)
      || /^#{1,6}\s+/.test(trimmed)
    ) {
      continue;
    }

    const cleaned = trimmed
      .replace(/^[-*+]\s+/, '')
      .replace(/^\d+\.\s+/, '')
      .replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')
      .replace(/\*\*\*([^*]+)\*\*\*/g, '$1')
      .replace(/___([^_]+)___/g, '$1')
      .replace(/\*\*([^*]+)\*\*/g, '$1')
      .replace(/__([^_]+)__/g, '$1')
      .replace(/`([^`]+)`/g, '$1')
      .trim();

    if (!cleaned) continue;
    items.push(cleaned);
    if (items.length >= maxItems) {
      break;
    }
  }

  return items;
}

export function formatUpdateBytesMb(bytes: number | null | undefined): string | null {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes <= 0) {
    return null;
  }
  const mb = Math.max(0.1, bytes / (1024 * 1024));
  return `${mb.toFixed(1)} MB`;
}

export function setAvailableUpdate(info: GithubUpdateInfo | null): void {
  update((state) => ({
    ...state,
    availableUpdate: info,
  }));
}

export function openUpdateModal(info?: GithubUpdateInfo | null): void {
  update((state) => {
    // 正在下载/安装/重启/交接安装器时，保持当前进度不切换版本，避免误覆盖进行中的安装状态
    if (isUpdateBusy(state.phase)) {
      return {
        ...state,
        modalOpen: true,
      };
    }
    const target = info ?? state.availableUpdate;
    if (!target) {
      return state;
    }
    return {
      ...state,
      availableUpdate: target,
      modalOpen: true,
      phase: 'available',
      progress: null,
      errorMessage: null,
      restartRequired: false,
    };
  });
}

export function closeUpdateModal(force = false): void {
  update((state) => {
    if (!force && isUpdateBusy(state.phase)) {
      return state;
    }
    return {
      ...state,
      modalOpen: false,
      phase: state.phase === 'error' ? 'available' : state.phase,
      errorMessage: state.phase === 'error' ? null : state.errorMessage,
      restartRequired: state.phase === 'error' ? false : state.restartRequired,
    };
  });
}

export function beginUpdateInstall(initialMessage: string): void {
  update((state) => ({
    ...state,
    modalOpen: true,
    phase: 'downloading',
    errorMessage: null,
    restartRequired: false,
    progress: {
      stage: 'checking',
      message: initialMessage,
      percent: null,
      downloadedBytes: null,
      totalBytes: null,
      sourceLabel: null,
    },
  }));
}

export function applyUpdateProgress(snapshot: UpdateProgressSnapshot): void {
  update((state) => {
    let nextPhase: UpdateModalPhase = state.phase;
    if (snapshot.stage === 'installing') {
      nextPhase = 'installing';
    } else if (snapshot.stage === 'completed') {
      nextPhase = 'restarting';
    } else if (
      snapshot.stage === 'checking'
      || snapshot.stage === 'found'
      || snapshot.stage === 'downloading'
      || snapshot.stage === 'retrying'
    ) {
      nextPhase = 'downloading';
    }

    return {
      ...state,
      phase: nextPhase,
      progress: {
        ...snapshot,
        message: snapshot.message || state.progress?.message || '',
      },
      errorMessage: null,
    };
  });
}

export function markUpdateRestarting(message: string): void {
  update((state) => ({
    ...state,
    phase: 'restarting',
    progress: {
      stage: 'restarting',
      message,
      percent: 100,
      downloadedBytes: state.progress?.downloadedBytes ?? null,
      totalBytes: state.progress?.totalBytes ?? null,
      sourceLabel: state.progress?.sourceLabel ?? null,
    },
  }));
}

export function markUpdateInstallerHandoff(message: string): void {
  update((state) => ({
    ...state,
    phase: 'handoff',
    progress: {
      stage: 'handoff',
      message,
      percent: 100,
      downloadedBytes: state.progress?.downloadedBytes ?? null,
      totalBytes: state.progress?.totalBytes ?? null,
      sourceLabel: state.progress?.sourceLabel ?? null,
    },
  }));
}

export function setUpdateError(message: string): void {
  update((state) => ({
    ...state,
    phase: 'error',
    errorMessage: message,
    restartRequired: false,
  }));
}

export function setUpdateRestartRequired(message: string): void {
  update((state) => ({
    ...state,
    phase: 'error',
    errorMessage: message,
    restartRequired: true,
  }));
}

export function resetUpdaterStore(): void {
  set(INITIAL_STATE);
}
