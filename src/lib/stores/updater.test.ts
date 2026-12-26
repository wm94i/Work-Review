import test from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';
import {
  applyUpdateProgress,
  beginUpdateInstall,
  closeUpdateModal,
  extractReleaseHighlights,
  formatUpdateBytesMb,
  isUpdateBusy,
  markUpdateInstallerHandoff,
  markUpdateRestarting,
  openUpdateModal,
  resetUpdaterStore,
  setAvailableUpdate,
  setUpdateError,
  updaterStore,
} from './updater.ts';
import type { GithubUpdateInfo } from '$lib/utils/updater.ts';

function sampleRelease(overrides: Partial<GithubUpdateInfo> = {}): GithubUpdateInfo {
  return {
    currentVersion: '1.2.1',
    latestVersion: '1.2.2-rc.1',
    available: true,
    autoUpdateReady: true,
    prerelease: true,
    releaseUrl: 'https://github.com/wm94i/Work-Review/releases/tag/v1.2.2-rc.1',
    body: [
      '**[English →](https://example.com/en.md) | [繁體中文 →](https://example.com/tw.md)**',
      '',
      '---',
      '',
      '### 修复',
      '- **分类确认** (#194)：避免自动保存把用户确认态覆盖',
      '```bash',
      'echo "should be ignored"',
      '```',
      '- 修复 `updater` 进度反馈缺失问题',
      '',
      '### macOS 安装与升级说明',
      '- 首次打开可能提示已损坏',
      '```bash',
      "sudo xattr -rd com.apple.quarantine '/Applications/Work Review.app'",
      '```',
    ].join('\n'),
    source: 'github.com',
    ...overrides,
  };
}

test('extractReleaseHighlights 应提取精简要点并截断 macOS 样板段落', () => {
  const highlights = extractReleaseHighlights(sampleRelease().body);

  assert.deepEqual(highlights, [
    '分类确认 (#194)：避免自动保存把用户确认态覆盖',
    '修复 updater 进度反馈缺失问题',
  ]);
  assert.deepEqual(extractReleaseHighlights(null), []);
});

test('formatUpdateBytesMb 应格式化有效字节并忽略零值与无效输入', () => {
  assert.equal(formatUpdateBytesMb(10 * 1024 * 1024), '10.0 MB');
  assert.equal(formatUpdateBytesMb(512), '0.1 MB');
  assert.equal(formatUpdateBytesMb(0), null);
  assert.equal(formatUpdateBytesMb(null), null);
});

test('extractReleaseHighlights 应正确处理 CRLF、英文 macOS 段落、未闭合代码块、粗斜体与条目上限', () => {
  const englishBody = [
    '# Release Notes',
    '### Highlights',
    '- ***Bold Italic*** item with [link](https://example.com) and ___underline___',
    '- Item 2',
    '- Item 3',
    '- Item 4',
    '## macOS Installation',
    '- sudo xattr -rd com.apple.quarantine ...',
  ].join('\r\n');

  assert.deepEqual(extractReleaseHighlights(englishBody, 3), [
    'Bold Italic item with link and underline',
    'Item 2',
    'Item 3',
  ]);

  assert.deepEqual(
    extractReleaseHighlights('# Only Heading\n## Subheading\n---'),
    [],
  );

  assert.deepEqual(
    extractReleaseHighlights('- Visible before fence\n```bash\necho hidden\n- also hidden'),
    ['Visible before fence'],
  );

  const localizedEnglishNotes = [
    '# Work Review v1.2.3',
    '',
    '**[中文变更记录](../../CHANGELOG.md) | [繁體中文](./v1.2.3-tw.md)**',
    '',
    '---',
    '',
    '## Performance & Settings',
    '- **Non-blocking Storage Stats (#198)**: Cache historical date folders.',
    '- **JPEG Quality Control**: Expose screenshot quality selector.',
    '',
    '## Upgrading & macOS Notes',
    '- Existing installations upgrade in place.',
  ].join('\n');

  assert.deepEqual(extractReleaseHighlights(localizedEnglishNotes), [
    'Non-blocking Storage Stats (#198): Cache historical date folders.',
    'JPEG Quality Control: Expose screenshot quality selector.',
  ]);

  const localizedTraditionalNotes = [
    '# Work Review v1.2.3',
    '',
    '**[簡體中文變更記錄](../../CHANGELOG.md) | [English](./v1.2.3-en.md)**',
    '',
    '## 效能與設定改進',
    '- **儲存統計非阻塞載入 (#198)**：不阻塞設定頁首屏。',
    '',
    '## 升級與 macOS 說明',
    '- 既有安裝可直接覆蓋升級。',
  ].join('\n');

  assert.deepEqual(extractReleaseHighlights(localizedTraditionalNotes), [
    '儲存統計非阻塞載入 (#198)：不阻塞設定頁首屏。',
  ]);
});

test('updaterStore 应在下载/安装/交接期间保持繁忙态不切换版本，force 关闭应生效', () => {
  resetUpdaterStore();
  const release = sampleRelease();

  setAvailableUpdate(release);
  assert.equal(get(updaterStore).availableUpdate?.latestVersion, '1.2.2-rc.1');
  assert.equal(get(updaterStore).modalOpen, false);

  openUpdateModal();
  assert.equal(get(updaterStore).modalOpen, true);
  assert.equal(get(updaterStore).phase, 'available');

  beginUpdateInstall('正在更新...');
  assert.equal(get(updaterStore).phase, 'downloading');
  assert.equal(isUpdateBusy('downloading'), true);

  // 繁忙态传入其他版本不应重置正在进行的下载阶段
  openUpdateModal(sampleRelease({ latestVersion: '1.3.0' }));
  assert.equal(get(updaterStore).phase, 'downloading');
  assert.equal(get(updaterStore).availableUpdate?.latestVersion, '1.2.2-rc.1');

  // 下载过程中普通关闭请求应被拦截，防止丢失安装进度
  closeUpdateModal();
  assert.equal(get(updaterStore).modalOpen, true);

  // 无文本纯字节进度应保留上一条阶段文案
  applyUpdateProgress({
    stage: 'downloading',
    message: '',
    percent: 40,
    downloadedBytes: 8 * 1024 * 1024,
    totalBytes: 20 * 1024 * 1024,
    sourceLabel: 'github.com',
  });
  assert.equal(get(updaterStore).progress?.message, '正在更新...');
  assert.equal(get(updaterStore).progress?.percent, 40);

  applyUpdateProgress({
    stage: 'installing',
    message: '正在安装...',
    percent: 100,
    downloadedBytes: 24 * 1024 * 1024,
    totalBytes: 24 * 1024 * 1024,
    sourceLabel: 'github.com',
  });
  assert.equal(get(updaterStore).phase, 'installing');

  markUpdateRestarting('正在重启...');
  assert.equal(get(updaterStore).phase, 'restarting');

  markUpdateInstallerHandoff('安装器已启动');
  assert.equal(get(updaterStore).phase, 'handoff');
  assert.equal(isUpdateBusy('handoff'), true);
  closeUpdateModal();
  assert.equal(get(updaterStore).modalOpen, true);
  closeUpdateModal(true);
  assert.equal(get(updaterStore).modalOpen, false);

  setUpdateError('在线更新超时');
  assert.equal(get(updaterStore).phase, 'error');
  assert.equal(get(updaterStore).errorMessage, '在线更新超时');

  // 错误态允许关闭，并恢复为 available 以便再次打开
  closeUpdateModal();
  assert.equal(get(updaterStore).modalOpen, false);
  assert.equal(get(updaterStore).phase, 'available');

  resetUpdaterStore();
});

