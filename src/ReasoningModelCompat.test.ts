import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

test('OpenAI 兼容链路的输出上限应为思考模型留足空间', async () => {
  const source = await readFile(
    new URL('../src-tauri/src/agent/model.rs', import.meta.url),
    'utf8'
  );

  assert.match(source, /generation_params::apply_openai_compatible\(&mut body, model_config, streaming\)/);
  assert.match(source, /build_openai_compatible_body\(model_config, messages, tools, false\)/);
  assert.match(source, /build_openai_compatible_body\(model_config, messages, tools, true\)/);
  const params = await readFile(
    new URL('../crates/core/src/generation_params.rs', import.meta.url),
    'utf8',
  );
  assert.match(params, /resolved_max_tokens\(config, 8192\)/);
  assert.match(params, /resolved_max_tokens\(config, 1600\)/);
});

test('连接测试必须校验模型返回非空内容，消灭假阳性', async () => {
  const source = await readFile(
    new URL('../src-tauri/src/commands/ai.rs', import.meta.url),
    'utf8'
  );

  // content 或 reasoning_content 任一非空才算可用（[\s\S] 允许 rustfmt 换行）
  assert.match(
    source,
    /let has_output = message\["content"\][\s\S]*?\.is_some_and/
  );
  assert.match(source, /API 可达但模型未返回内容/);
  // 测试请求额度提升到 256（思考模型能产出思维链片段）
  assert.match(source, /assert_eq!\(openai_connection_test_max_tokens\(\), 256\)/);
});
