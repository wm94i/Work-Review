import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');
const between = (text: string, start: string, end: string) => {
  const a = text.indexOf(start);
  const b = text.indexOf(end, a);
  assert.ok(a >= 0 && b > a, `Missing source boundaries: ${start}, ${end}`);
  return text.slice(a, b);
};

test('采集循环先处理连续性边界，尾段使用独立的已观察结算快照', () => {
  const task = source('./src-tauri/src/tasks/recording.rs');
  const merge = source('./src-tauri/src/recording/merge.rs');
  const loop = task.slice(task.indexOf('async fn background_screenshot_task('));
  const boundary = loop.indexOf('let Some(poll_sample) = activity_clock.sample() else');
  const lookup = loop.indexOf('monitor::get_active_window');
  assert.ok(boundary >= 0 && lookup > boundary);
  assert.match(loop.slice(boundary, lookup), /flush_observed_tail_and_reset\(/);
  assert.match(loop, /if !accounting_sample\.follows\(poll_sample\)/);
  assert.match(loop, /let current_timestamp = accounting_sample\.timestamp\(\)/);
  assert.doesNotMatch(loop, /last_capture_time\.elapsed\(\)/);
  const tail = between(merge, 'fn persist_observed_tail(', 'fn flush_active_recording_session(');
  assert.match(tail, /session\.data_epoch != state\.data_epoch/);
  assert.match(tail, /session\.last_observed_timestamp/);
  assert.match(tail, /persist_previous_activity_backfill\(/);
  const privacy = between(merge, 'fn persist_previous_activity_backfill(', 'fn recording_loop_decision(');
  assert.match(privacy, /check_privacy_full\(/);
  assert.match(privacy, /PrivacyAction::Skip/);
});

test('截图与合并保留安排时代次，取消不得降级为无截图活动', () => {
  const task = source('./src-tauri/src/tasks/recording.rs');
  for (const name of ['capture_screenshot_for_window_with_options', 'capture_merge_ocr_for_window']) {
    const capture = between(task, `async fn ${name}(`, '\n}\n');
    assert.match(capture, /sample: activity_clock::Sample/);
    assert.match(capture, /generation: u64/);
    assert.match(capture, /recording_sample_is_current\(&state_guard, generation, sample\)/);
    assert.match(capture, /finish_recording_capture\(/);
  }
  assert.match(task, /Err\(RecordingCaptureError::Cancelled\) => continue/);
  assert.match(task, /discard_screenshot\(&screenshot_result\)/);
});

test('全部用户暂停入口仅作废代次，不等待截图屏障', () => {
  for (const [file, start, end] of [
    ['commands/recording.rs', 'pub async fn pause_recording(', '/// 恢复录制'],
    ['tray.rs', 'fn apply_timed_pause(', '/// 检查定时暂停'],
    ['main.rs', 'RecordingToggleAction::Pause =>', 'RecordingToggleAction::Resume =>'],
    ['commands/ask.rs', 'AssistantAction::PauseRecording =>', 'AssistantAction::ResumeRecording =>'],
  ]) {
    const pause = between(source(`./src-tauri/src/${file}`), start, end);
    assert.match(pause, /screenshot_service\.cancel_pending_captures\(\)/);
    assert.doesNotMatch(pause, /wait_for_pending_captures/);
  }
  const screenshot = source('./src-tauri/src/screenshot.rs');
  const cancel = between(screenshot, 'pub fn cancel_pending_captures(', 'pub fn wait_for_pending_captures(');
  assert.doesNotMatch(cancel, /capture_lock\.lock/);
  assert.match(between(screenshot, 'pub fn wait_for_pending_captures(', 'fn with_capture_generation'), /capture_lock\.lock/);
});

test('已落库 OCR 与远程 URL 只受 data epoch 约束，行为回归由默认 Rust 单测覆盖', () => {
  const task = source('./src-tauri/src/tasks/recording.rs');
  const valid = between(task, 'fn recording_data_is_current(', 'fn append_recording_ocr(');
  assert.match(valid, /state\.data_epoch == data_epoch/);
  assert.doesNotMatch(valid, /is_paused|is_recording|generation/);
  for (const name of ['append_recording_ocr', 'save_recording_screenshot_url']) {
    const callback = between(task, `fn ${name}(`, '\n}\n');
    assert.match(callback, /recording_data_is_current\(state, data_epoch\)/);
  }
  assert.match(task, /#\[cfg\(test\)\]\s*pub\(crate\) mod recording_continuity_tests/);
  assert.doesNotMatch(task.slice(task.indexOf('pub(crate) mod recording_continuity_tests')), /#\[ignore/);
});

test('仅计时活动落库后的实时事件也必须带上数据库 ID，才能删除本次记录', () => {
  const task = source('./src-tauri/src/tasks/recording.rs');
  const anonymized = between(task, 'PrivacyAction::Anonymize =>', 'PrivacyAction::Record =>');
  assert.match(anonymized, /Ok\(id\) => Some\([\s\S]*?id: Some\(id\)/);
});

test('录制和桌宠日志不能直接写入前台标题、网址、隐私应用名或窗口签名', () => {
  for (const file of ['tasks/recording', 'tasks/avatar', 'recording/merge', 'monitor', 'avatar_proactive', '../../crates/core/src/privacy']) {
    const code = source(`./src-tauri/src/${file}.rs`);
    for (const [statement] of code.matchAll(/log::\w+!\([\s\S]*?\);/g)) {
      assert.doesNotMatch(statement, /window_title|browser_url|resolved_url|window_signature|app_name|process_name|browser_name|owner_name|app_path|\{url\}|\{content\}|stderr/, file);
    }
  }
});

test('桌宠在跟进与模型提醒之前检查窗口权限，隐私规则变化取消待发送任务', () => {
  const task = source('./src-tauri/src/tasks/avatar.rs');
  const loop = task.slice(task.indexOf('let active_window = match'));
  const gate = loop.indexOf('active_window.privacy_action(');
  assert.ok(gate >= 0 && gate < loop.indexOf('derive_avatar_state_with_rules('));
  assert.ok(gate < loop.indexOf('find_followup_suggestion_from_sessions('));
  assert.ok(gate < loop.indexOf('avatar_proactive::decide('));
  const update = source('./src-tauri/src/commands/shared.rs');
  assert.match(update, /previous_privacy_fingerprint != new_privacy_fingerprint\s*\{\s*crate::avatar_proactive::cancel_pending\(\)/);
});
