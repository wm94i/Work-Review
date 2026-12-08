import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';

async function readCommandsSource() {
  // commands.rs 已按领域拆分为 commands/*.rs，这里拼接所有子模块以保持断言语义不变。
  const dir = new URL('../src-tauri/src/commands/', import.meta.url);
  const files = (await readdir(dir)).filter((f) => f.endsWith('.rs'));
  const parts = await Promise.all(files.map((f) => readFile(new URL(f, dir), 'utf8')));
  return parts.join('\n');
}

test('后端检查更新应验证当前平台安装清单且不能仅凭清单标记自动安装就绪', async () => {
  const source = await readCommandsSource();

  assert.match(source, /check_installable_update/);
  assert.match(source, /\.updater_builder\(\)/);
  assert.match(source, /match updater\.check\(\)\.await/);
  const candidateCheck = source.slice(source.indexOf('async fn check_installable_update('), source.indexOf('impl Default for UpdateSettings'));
  assert.match(candidateCheck, /auto_update_ready: false/);
  assert.doesNotMatch(candidateCheck, /auto_update_ready: true/);
  assert.match(source, /fn confirm_candidate_readiness\(/);
});

test('插件检查与下载必须共用连接及读超时配置而不限制总下载时长', async () => {
  const source = await readFile(new URL('../src-tauri/src/commands/updater.rs', import.meta.url), 'utf8');
  const configStart = source.indexOf('fn updater_client_config(');
  const checkStart = source.indexOf('async fn run_updater_check_once(');
  const fallbackStart = source.indexOf('async fn check_updater_endpoint_with_direct_fallback(');
  assert.ok(configStart >= 0 && checkStart > configStart && fallbackStart > checkStart);
  const config = source.slice(configStart, checkStart);
  const check = source.slice(checkStart, fallbackStart);

  assert.match(source, /const UPDATE_REQUEST_TIMEOUT_SECS: u64 = 35;/);
  assert.match(source, /const UPDATE_CONNECT_TIMEOUT_SECS: u64 = 12;/);
  assert.match(config, /-> tauri_plugin_updater::OnBeforeRequest/);
  assert.match(config, /\.connect_timeout\(Duration::from_secs\(UPDATE_CONNECT_TIMEOUT_SECS\)\)/);
  assert.match(config, /\.read_timeout\(read_timeout\)/);
  assert.match(config, /\.user_agent\("WorkReview-Updater"\)/);
  assert.match(config, /if no_proxy\s*\{\s*client\.no_proxy\(\)\s*\}\s*else\s*\{\s*client\s*\}/);
  assert.doesNotMatch(config, /\.timeout\(/);
  assert.match(check, /let configure_client\s*=\s*updater_client_config\(\s*no_proxy,\s*Duration::from_secs\(UPDATE_REQUEST_TIMEOUT_SECS\),?\s*\);/);
  assert.match(check, /\.configure_client\(move \|client\| configure_client\(client\)\)/);
  assert.match(check, /\.timeout\(Duration::from_secs\(UPDATE_REQUEST_TIMEOUT_SECS\)\)/);
});

test('安装前必须先验证更新签名及独立的官方资产摘要，不能直接下载安装', async () => {
  const source = await readFile(new URL('../src-tauri/src/commands/updater.rs', import.meta.url), 'utf8');
  const install = source.slice(source.indexOf('pub async fn download_and_install_github_update('), source.indexOf('#[cfg(test)]'));
  assert.match(install, /https:\/\/api\.github\.com\/repos\/wm94i\/Work-Review\/releases\/tags\/v/);
  assert.ok(install.indexOf('let trusted_release') < install.indexOf('for endpoint in UPDATER_JSON_ENDPOINTS'));
  assert.ok(install.indexOf('trusted_asset_digest(') < install.indexOf('.download('));
  assert.ok(install.indexOf('.download(') < install.indexOf('verify_asset_digest('));
  const installPosition = install.search(/update\s*\.install\(bytes\)/);
  assert.ok(installPosition > install.indexOf('verify_asset_digest('));
  assert.doesNotMatch(install, /\.download_and_install\(/);
});
