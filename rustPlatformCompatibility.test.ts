import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const readSource = (path: string) =>
  readFileSync(new URL(path, import.meta.url), 'utf8');

test('Linux 发布构建不应编译仅供 macOS 或测试使用的符号', () => {
  const avatar = readSource('./src-tauri/src/commands/avatar.rs');
  const system = readSource('./src-tauri/src/commands/system.rs');
  const bootstrap = readSource('./src-tauri/src/bootstrap.rs');
  const monitor = readSource('./src-tauri/src/monitor.rs');
  const screenshot = readSource('./src-tauri/src/screenshot.rs');

  assert.doesNotMatch(
    avatar,
    /current_linux_desktop_session, LinuxDesktopSession/,
    'avatar 命令不得导入未使用的 LinuxDesktopSession',
  );
  assert.match(
    system,
    /use std::path::\{Path, PathBuf\};/,
    'system 命令已在 macOS / Windows / Linux 统一复用 Path 与 PathBuf',
  );
  assert.match(
    bootstrap,
    /#\[cfg\(any\(target_os = "macos", test\)\)\]\npub\(crate\) fn should_request_screen_capture_permission/,
  );
  assert.match(
    monitor,
    /#\[cfg\(any\(target_os = "macos", test\)\)\]\nfn normalize_electron_app_name/,
  );
  for (const functionName of [
    'firefox_family_profile_dir_from_ini',
    'decode_mozlz4_bytes',
    'normalize_session_store_title',
    'pick_best_firefox_tab_url',
  ]) {
    assert.match(
      monitor,
      new RegExp(
        `#\\[cfg\\(any\\(target_os = "windows", target_os = "macos", target_os = "linux", test\\)\\)\\]\\nfn ${functionName}`,
      ),
    );
  }
  assert.doesNotMatch(monitor, /\binfer_browser_page_hint_from_text\b/);
  assert.match(
    screenshot,
    /#\[cfg\(any\(target_os = "macos", target_os = "windows", test\)\)\]\n    fn persist_dynamic_image_capture/,
  );

  const macosSigning = readSource('./src-tauri/src/macos_signing.rs');
  assert.match(
    macosSigning,
    /#\[cfg\(any\(target_os = "macos", test\)\)\]\npub const LOCAL_SIGNER_COMMON_NAME/,
    'LOCAL_SIGNER_COMMON_NAME 不应在非 macOS 发布构建中触发 dead_code',
  );
  assert.match(
    macosSigning,
    /#\[cfg\(any\(target_os = "macos", test\)\)\]\n#\[derive\(Debug, Clone, PartialEq, Eq\)\]\npub struct CodeSignatureInfo/,
    'CodeSignatureInfo 应仅在 macOS 或测试构建中编译',
  );
  assert.match(
    macosSigning,
    /#\[cfg_attr\(not\(target_os = "macos"\), allow\(dead_code\)\)\]\n#\[derive\(Debug, Clone, Copy, PartialEq, Eq, Serialize\)\]\n#\[serde\(rename_all = "camelCase"\)\]\npub enum CodeSignatureKind/,
    'CodeSignatureKind 应在非 macOS 构建中显式豁免未使用变体告警',
  );

  const autostart = readSource('./src-tauri/src/autostart.rs');
  assert.match(
    autostart,
    /WindowsEnableMode::CurrentUser/,
    'Windows 开机自启应固定使用 CurrentUser 模式，避免 HKLM/HKCU 注册项分裂',
  );
  assert.doesNotMatch(
    autostart,
    /WindowsEnableMode::Dynamic/,
    '不得使用 WindowsEnableMode::Dynamic，防止提权场景写入 HKLM',
  );
});

test('Linux X11 属性解码与 macOS URL 缓存应满足跨平台零警告门禁', () => {
  const monitor = readSource('./src-tauri/src/monitor.rs');

  assert.match(
    monitor,
    /const C_LONG_SIZE: usize = std::mem::size_of::<c_long>\(\);/,
    'Linux X11 属性解码应复用 C_LONG_SIZE 常量，避免 copy_from_slice 自借用 E0502',
  );
  assert.doesNotMatch(
    monitor,
    /\b(?:raw_long|buf)\.copy_from_slice\(&\w+\[\.\.(?:raw_long|buf)\.len\(\)\]\)/,
    'Linux X11 copy_from_slice 不得在可变借用期间再次不可变借用同一数组',
  );
  assert.match(
    monitor,
    /type MacosBrowserUrlCache = HashMap<MacosBrowserUrlCacheKey, MacosBrowserUrlCacheEntry>;[\s\S]*?static MACOS_BROWSER_URL_CACHE: Lazy<Mutex<MacosBrowserUrlCache>>/,
    'macOS 浏览器 URL 缓存静态量应通过类型别名拆解，避免触发 clippy::type_complexity',
  );
});

test('macOS 浏览器 URL 轮询不应反复启动 osascript 子进程', () => {
  const monitor = readSource('./src-tauri/src/monitor.rs');
  assert.doesNotMatch(
    monitor,
    /Command::new\(\s*"(?:\/usr\/bin\/)?osascript"/,
    '浏览器 AppleScript 与 System Events 兜底均应在进程内执行',
  );
});

test('Windows 发布构建应保留明确类型并隔离 Unix 测试依赖', () => {
  const monitor = readSource('./src-tauri/src/monitor.rs');
  const ocr = readSource('./src-tauri/src/ocr.rs');
  const screenshot = readSource('./src-tauri/src/screenshot.rs');
  const system = readSource('./src-tauri/src/commands/system.rs');

  assert.match(
    monitor,
    /let queue: Arc<\(Mutex<LatestOnlySlot<BrowserUrlQueryJob>>, Condvar\)>\s*=\s*Arc::new/,
    'Windows 最新任务槽必须显式标注类型',
  );
  assert.match(
    monitor,
    /#\[cfg\(any\(target_os = "windows", target_os = "macos", target_os = "linux", test\)\)\]\nuse std::path::\{Path, PathBuf\};/,
    'Firefox 会话路径依赖应显式限定在桌面平台与测试构建中',
  );
  assert.match(
    monitor,
    /#\[cfg\(any\(target_os = "windows", target_os = "macos", target_os = "linux", test\)\)\]\nuse serde_json::Value;/,
    'Firefox 与 Linux 窗口解析依赖应显式限定在桌面平台与测试构建中',
  );
  assert.match(
    ocr,
    /#\[cfg\(unix\)\]\n    use super::\{[\s\S]*?PaddleModelConfig[\s\S]*?\};/,
    'Paddle worker 测试依赖只应在 Unix 测试中导入',
  );
  assert.match(
    screenshot,
    /#\[cfg\(any\(target_os = "macos", target_os = "linux"\)\)\]\nuse std::process::\{Command, Output, Stdio\};/,
  );
  assert.match(
    system,
    /#\[cfg\(any\(target_os = "macos", target_os = "windows", test\)\)\]\nfn normalize_app_icon_png\(/,
    'normalize_app_icon_png 仅在 macOS / Windows UWP 及测试构建中编译，避免 Linux 触发 dead_code',
  );
});

test('Tauri 构建的 macOS SDK 应跟随所选 Xcode，而不是固定为 CLT SDK', () => {
  const config = readSource('./src-tauri/.cargo/config.toml');
  assert.doesNotMatch(config, /^\s*SDKROOT\s*=/m,
    '固定的 CLT SDK 可能高于所选 Xcode 链接器，导致 libSystem.tbd unknown architecture');
  for (const target of ['aarch64_apple_darwin', 'x86_64_apple_darwin']) {
    assert.ok(config.includes(`CC_${target} = "/usr/bin/cc"`), '保留显式系统编译器，防止 PATH 中的同名工具覆盖');
  }
});

test('常规 CI 应在 macOS、Linux 和 Windows 执行 Rust 零警告门禁', () => {
  const workflow = readSource('./.github/workflows/ci.yml');
  const backend = workflow.match(/\n  backend:\n[\s\S]*$/)?.[0] ?? '';

  assert.ok(backend, '应能读取 backend job');
  assert.match(backend, /runs-on: \$\{\{ matrix\.platform \}\}/);
  assert.match(backend, /platform: macos-latest/);
  assert.match(backend, /platform: ubuntu-22\.04/);
  assert.match(backend, /platform: windows-latest/);
  assert.match(backend, /if: startsWith\(matrix\.platform, 'ubuntu'\)/);
  assert.match(backend, /components: rustfmt, clippy/);

  const requiredSteps = [
    ['cargo fmt', 'cargo fmt --all -- --check'],
    ['cargo check（0 warning 基线）', 'cargo check --workspace --all-targets'],
    ['cargo clippy', 'cargo clippy --workspace --all-targets -- -D warnings'],
    ['cargo test', 'cargo test --workspace --all-targets'],
  ] as const;

  for (const [name, command] of requiredSteps) {
    const escapedName = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const step = backend.match(
      new RegExp(`- name: ${escapedName}\\n[\\s\\S]*?(?=\\n      - name:|$)`),
    )?.[0] ?? '';
    assert.ok(step, `backend 应包含 ${name} step`);
    assert.match(step, new RegExp(`run: ${command.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}`));
    assert.doesNotMatch(step, /\n\s+if:/, `${name} 不得只在单一平台执行`);
  }

  assert.match(backend, /RUSTFLAGS: -D warnings/);
});
