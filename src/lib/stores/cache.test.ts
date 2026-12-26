import test, { afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { get } from 'svelte/store';

import { cache, getLocalDate, type CacheActivity } from './cache.ts';

type TitledCacheActivity = CacheActivity & { title: string };

function titledActivity(id: number | null, title: string): TitledCacheActivity {
  return { id, title };
}

function hasTitle(activity: CacheActivity): activity is TitledCacheActivity {
  return 'title' in activity && typeof activity.title === 'string';
}

afterEach(() => {
  cache.clear();
});

test('概览缓存应按 TTL 校验并在跨日时失效', () => {
  const originalNow = Date.now;
  let now = 1_000_000;
  Date.now = () => now;

  try {
    cache.setOverview({ totalDuration: 120 });
    const state = get(cache);

    assert.equal(cache.isValid(state, 'overview'), true);

    now += 15_000;
    assert.equal(cache.isValid(state, 'overview'), false);
    assert.equal(
      cache.isValid({
        ...state,
        overview: { ...state.overview, date: '2000-01-01' },
      }, 'overview'),
      false,
    );
  } finally {
    Date.now = originalNow;
  }
});

test('日报条目应支持直接校验并使用五分钟 TTL', () => {
  const originalNow = Date.now;
  let now = 2_000_000;
  Date.now = () => now;

  try {
    cache.setReport('2026-08-09:en', { content: 'report' });
    const entry = get(cache).reports['2026-08-09:en'];

    now += 299_999;
    assert.equal(cache.isValid(entry, 'reports'), true);

    now += 1;
    assert.equal(cache.isValid(entry, 'reports'), false);
  } finally {
    Date.now = originalNow;
  }
});

test('按日期缓存应淘汰七天窗口之外的旧条目并保留日报 locale 后缀', () => {
  for (let day = 1; day <= 9; day += 1) {
    const date = `2026-08-${String(day).padStart(2, '0')}`;
    cache.setTimeline(date, [{ id: day }], []);
    cache.setReport(`${date}:zh-CN`, `report-${day}`);
  }

  const state = get(cache);
  assert.equal(state.timeline['2026-08-01'], undefined);
  assert.equal(state.reports['2026-08-01:zh-CN'], undefined);
  assert.deepEqual(Object.keys(state.timeline), [
    '2026-08-02',
    '2026-08-03',
    '2026-08-04',
    '2026-08-05',
    '2026-08-06',
    '2026-08-07',
    '2026-08-08',
    '2026-08-09',
  ]);
  assert.equal(state.reports['2026-08-09:zh-CN'].data, 'report-9');
});

test('新增活动应只按非空 id 去重并把新活动放到最前面', () => {
  const today = getLocalDate();
  cache.setTimeline(today, [titledActivity(1, 'existing')], []);

  cache.addActivity(titledActivity(1, 'duplicate'));
  cache.addActivity(titledActivity(2, 'new'));
  cache.addActivity(titledActivity(null, 'anonymous-a'));
  cache.addActivity(titledActivity(null, 'anonymous-b'));

  const activities = get(cache).timeline[today].data;
  assert.ok(activities.every(hasTitle));
  assert.deepEqual(
    activities.map((activity) => activity.title),
    ['anonymous-b', 'anonymous-a', 'new', 'existing'],
  );
});

test('新增活动不应创建缺失的今日缓存或替换重复活动与摘要', () => {
  const today = getLocalDate();
  cache.setTimeline('2000-01-01', [{ id: 1 }], ['old-summary']);

  cache.addActivity(titledActivity(2, 'ignored'));
  assert.equal(get(cache).timeline[today], undefined);

  cache.setTimeline(today, [titledActivity(1, 'existing')], ['summary']);
  const stateBeforeDuplicate = get(cache);
  const summaries = stateBeforeDuplicate.timeline[today].summaries;

  cache.addActivity(titledActivity(1, 'replacement'));
  const stateAfterDuplicate = get(cache);

  assert.equal(stateAfterDuplicate, stateBeforeDuplicate);
  assert.deepEqual(stateAfterDuplicate.timeline[today].data, [
    { id: 1, title: 'existing' },
  ]);
  assert.equal(stateAfterDuplicate.timeline[today].summaries, summaries);
});

test('缓存 setter 应保留输入数据引用而不做隐式转换', () => {
  const overview = { totalDuration: 120 };
  const report = { content: 'report' };
  const config = { language: 'en' };
  const summaries = [{ hour: 9 }];
  const activities = [{ id: 1 }];

  cache.setOverview(overview);
  cache.setReport('2026-08-09:en', report);
  cache.setConfig(config);
  const versionAfterFirstSet = cache.getConfigVersion();
  // 原地修改同一对象引用后重新 setConfig 也应递增版本号，而无关缓存更新不得递增
  config.language = 'zh-CN';
  cache.setConfig(config);
  assert.equal(cache.getConfigVersion(), versionAfterFirstSet + 1);
  cache.setOverview({ totalDuration: 240 });
  cache.invalidate('overview');
  cache.addActivity(titledActivity(99, 'unrelated'));
  assert.equal(cache.getConfigVersion(), versionAfterFirstSet + 1);
  cache.setOverview(overview);
  cache.setTimeline('2026-08-09', activities, summaries);

  const state = get(cache);
  assert.equal(state.overview.data, overview);
  assert.equal(state.reports['2026-08-09:en'].data, report);
  assert.equal(state.config, config);
  assert.equal(state.timeline['2026-08-09'].data, activities);
  assert.equal(state.timeline['2026-08-09'].summaries, summaries);
});

test('invalidate 应只失效目标缓存，clear 应恢复完整初始状态', () => {
  const today = getLocalDate();
  cache.setOverview({ totalDuration: 120 });
  cache.setTimeline(today, [{ id: 1 }], []);
  cache.setReport(`${today}:en`, 'report');
  cache.setReportGenerating(true);
  cache.setConfig({ language: 'en' });

  cache.invalidate('overview');
  cache.invalidate('timeline', today);
  cache.invalidate('report', `${today}:en`);

  let state = get(cache);
  assert.equal(state.overview.timestamp, 0);
  assert.equal(state.timeline[today], undefined);
  assert.equal(state.reports[`${today}:en`], undefined);
  assert.equal(state.reportGenerating, true);

  const versionBeforeClear = cache.getConfigVersion();
  cache.clear();
  assert.equal(cache.getConfigVersion(), versionBeforeClear + 1);
  state = get(cache);
  assert.deepEqual(state, {
    overview: { data: null, timestamp: 0, loading: false, date: null },
    timeline: {},
    reports: {},
    hourlySummaries: {},
    reportGenerating: false,
    config: null,
  });
});

test('向过去倒序浏览历史日期时，缓存总数也应受最大天数硬上限约束', () => {
  const originalNow = Date.now;
  let now = 5_000_000;
  Date.now = () => {
    now += 100;
    return now;
  };

  try {
    for (let day = 20; day >= 1; day -= 1) {
      const date = `2026-08-${String(day).padStart(2, '0')}`;
      cache.setTimeline(date, [{ id: day }], []);
      cache.setReport(`${date}:zh-CN`, `report-${day}`);
    }

    const state = get(cache);
    assert.equal(Object.keys(state.timeline).length, 8);
    assert.equal(Object.keys(state.reports).length, 8);
    assert.equal(state.timeline['2026-08-20'], undefined);
    assert.ok(state.timeline['2026-08-01']);
    assert.ok(state.reports['2026-08-01:zh-CN']);
  } finally {
    Date.now = originalNow;
  }
});

test('今日时间线增量追加活动时应限制最大缓存长度且不截断已加载全天快照', () => {
  const today = getLocalDate();
  cache.setTimeline(today, [], []);

  for (let id = 1; id <= 145; id += 1) {
    cache.addActivity(titledActivity(id, `activity-${id}`));
  }

  const activities = get(cache).timeline[today].data;
  assert.equal(activities.length, 120);
  assert.equal(activities[0]?.id, 145);
  assert.equal(activities[activities.length - 1]?.id, 26);

  // 已完整加载超过 120 条时，增量追加应维持原长度而不突然坍缩到 120 条
  const preloaded = Array.from({ length: 200 }, (_, idx) => titledActivity(1000 - idx, `full-${idx}`));
  cache.setTimeline(today, preloaded, ['hour-summary']);
  cache.addActivity(titledActivity(1001, 'live-new'));

  const updated = get(cache).timeline[today];
  assert.equal(updated.data.length, 200);
  assert.equal(updated.data[0]?.id, 1001);
  assert.equal(updated.data[updated.data.length - 1]?.id, 802);
  assert.deepEqual(updated.summaries, ['hour-summary']);
});

test('多语言日报缓存硬上限应按日期而非 locale 键数量计数', () => {
  const originalNow = Date.now;
  let now = 8_000_000;
  Date.now = () => {
    now += 100;
    return now;
  };

  try {
    for (let day = 10; day >= 1; day -= 1) {
      const date = `2026-08-${String(day).padStart(2, '0')}`;
      cache.setReport(`${date}:zh-CN`, `zh-${day}`);
      cache.setReport(`${date}:en`, `en-${day}`);
    }

    const reportKeys = Object.keys(get(cache).reports);
    const distinctDates = new Set(reportKeys.map((key) => key.split(':')[0]));
    assert.equal(distinctDates.size, 8);
    assert.equal(reportKeys.length, 16);
    assert.equal(get(cache).reports['2026-08-10:zh-CN'], undefined);
    assert.equal(get(cache).reports['2026-08-10:en'], undefined);
    assert.equal(get(cache).reports['2026-08-01:zh-CN'].data, 'zh-1');
    assert.equal(get(cache).reports['2026-08-01:en'].data, 'en-1');
  } finally {
    Date.now = originalNow;
  }
});

test('连续倒序翻阅历史日期时不得淘汰当天的时间线与日报缓存', () => {
  const originalNow = Date.now;
  let now = 9_000_000;
  Date.now = () => {
    now += 100;
    return now;
  };

  try {
    const today = getLocalDate();
    const todayDate = new Date(`${today}T12:00:00`);
    cache.setTimeline(today, [titledActivity(1, 'today-initial')], []);
    cache.setReport(`${today}:zh-CN`, 'today-report');

    // 连续向过去翻阅 10 天（时间戳均晚于今日条目）
    for (let offset = 1; offset <= 10; offset += 1) {
      const past = new Date(todayDate.getTime() - offset * 86_400_000);
      const pastKey = `${past.getFullYear()}-${String(past.getMonth() + 1).padStart(2, '0')}-${String(past.getDate()).padStart(2, '0')}`;
      cache.setTimeline(pastKey, [titledActivity(offset + 10, `past-${offset}`)], []);
      cache.setReport(`${pastKey}:zh-CN`, `past-report-${offset}`);
    }

    const state = get(cache);
    assert.equal(Object.keys(state.timeline).length, 8);
    assert.equal(Object.keys(state.reports).length, 8);
    assert.ok(state.timeline[today], '今日时间线缓存必须被钉住而不能被历史浏览挤出');
    assert.equal(state.reports[`${today}:zh-CN`]?.data, 'today-report');

    cache.addActivity(titledActivity(999, 'live-after-history-browse'));
    assert.equal(get(cache).timeline[today].data[0]?.id, 999);
  } finally {
    Date.now = originalNow;
  }
});

test('清理活动应清除跨日和各语言的派生缓存，保留配置与生成锁', () => {
  cache.setConfig({ language: 'en' });
  cache.setReportGenerating(true);
  cache.setOverview({ totalDuration: 30 });
  cache.setTimeline('2026-08-01', [{ id: 1 }], []);
  cache.setReport('2026-08-01:zh-CN', '日报');
  cache.setReport('2026-08-02:en', 'report');
  cache.invalidate('activities');
  const state = get(cache);
  assert.deepEqual(state.reports, {});
  assert.deepEqual(state.timeline, {});
  assert.equal(state.overview.data, null);
  assert.deepEqual(state.config, { language: 'en' });
  assert.equal(state.reportGenerating, true);
});
