import test from 'node:test';
import assert from 'node:assert/strict';
import * as presentation from './overviewDomainPresentation.ts';
import {
  buildDomainPresentation,
  buildDomainSourceTrack,
  buildProportionalDomainSegments,
  collectDomainBrowserSources,
  computeDomainBarRatio,
  formatDomainCompactSourceLabel,
  getSemanticCategoryColor,
} from './overviewDomainPresentation.ts';

test('域名来源应从前六域名对应的浏览器统计中聚合并稳定排序', async () => {
  assert.equal(typeof collectDomainBrowserSources, 'function', '应提供来源聚合纯函数');
  const browserUsage = [
    {
      browser_name: 'Safari',
      domains: [
        { domain: 'example.com', duration: 120 },
        { domain: 'other.test', duration: 999 },
      ],
    },
    {
      browser_name: 'Chrome',
      domains: [{ domain: 'example.com', duration: 300 }],
    },
    {
      browser_name: 'Safari',
      domains: [{ domain: 'example.com', duration: 80 }],
    },
  ];

  assert.deepEqual(collectDomainBrowserSources('example.com', browserUsage), [
    { browser_name: 'Chrome', duration: 300, percentage: 60 },
    { browser_name: 'Safari', duration: 200, percentage: 40 },
  ]);
  assert.deepEqual(collectDomainBrowserSources('missing.test', browserUsage), []);
});

test('后端显式 browser_sources 应优先用于全量摘要和单域名详情', async () => {
  const browserUsage = [{ browser_name: 'Chrome', domains: [{ domain: 'example.com', duration: 999 }] }];
  const explicitSources = [
    { browser_name: 'Firefox', duration: 90, percentage: 75 },
    { browser_name: 'Safari', duration: 30, percentage: 25 },
  ];

  assert.deepEqual(
    collectDomainBrowserSources('example.com', browserUsage, explicitSources),
    explicitSources,
  );
});

test('来源轨道应清洗非法值、限制宽度并保留可读来源文案', async () => {
  assert.equal(typeof buildDomainSourceTrack, 'function', '应提供来源轨道纯函数');
  assert.equal(typeof buildDomainPresentation, 'function', '应提供域名展示纯函数');

  assert.deepEqual(buildDomainSourceTrack([
    { browser_name: 'Chrome', duration: 70, percentage: 140 },
    { browser_name: 'Safari', duration: -5, percentage: -20 },
    { browser_name: '', duration: 30 },
  ], 100), [
    { browser_name: 'Chrome', duration: 70, percentage: 100, widthPct: 100 },
    { browser_name: 'Safari', duration: 0, percentage: 0, widthPct: 0 },
  ]);

  assert.deepEqual(
    buildDomainPresentation({
      domain: 'example.com',
      duration: 500,
      page_count: 4,
      browser_sources: [
        { browser_name: 'Chrome', duration: 300, percentage: 60 },
        { browser_name: 'Safari', duration: 200, percentage: 40 },
      ],
    }),
    {
      browserSources: [
        { browser_name: 'Chrome', duration: 300, percentage: 60 },
        { browser_name: 'Safari', duration: 200, percentage: 40 },
      ],
      sourceTrack: [
        { browser_name: 'Chrome', duration: 300, percentage: 60, widthPct: 60 },
        { browser_name: 'Safari', duration: 200, percentage: 40, widthPct: 40 },
      ],
      sourceLabel: 'Chrome 60% · Safari 40%',
      pageCount: 4,
    },
  );
});

test('域名展示层不再提供缩写印章或浏览器图标相关逻辑', async () => {
  assert.equal(Object.prototype.hasOwnProperty.call(presentation, 'getDomainInitials'), false);
  assert.equal(Object.prototype.hasOwnProperty.call(presentation, 'getDomainStampClass'), false);
});

test('语义分类色点应为内置分类提供稳定颜色并为自定义分类生成兜底色', async () => {
  assert.equal(typeof getSemanticCategoryColor, 'function', '应提供语义分类色点函数');
  assert.equal(getSemanticCategoryColor('编码开发'), '#3B82F6');
  assert.equal(getSemanticCategoryColor('设计创作'), '#F59E0B');
  assert.equal(getSemanticCategoryColor(''), '#94A3B8');
  assert.equal(getSemanticCategoryColor('自定义专注'), getSemanticCategoryColor('自定义专注'));
  assert.match(getSemanticCategoryColor('自定义专注'), /^#[0-9A-F]{6}$/);
});

test('非空显式来源即使清洗后为空也不应回退浏览器统计', async () => {
  const browserUsage = [
    { browser_name: 'Chrome', domains: [{ domain: 'example.com', duration: 120 }] },
  ];

  assert.deepEqual(
    collectDomainBrowserSources(
      'example.com',
      browserUsage,
      [{ browser_name: '  ', duration: 120 }],
    ),
    [],
  );
});

test('来源缺少百分比时应保持按来源总时长补齐的既有语义', async () => {
  assert.deepEqual(
    buildDomainSourceTrack([{ browser_name: 'Chrome', duration: 25 }], 100),
    [{ browser_name: 'Chrome', duration: 25, percentage: 100, widthPct: 100 }],
  );
  assert.equal(buildDomainPresentation({ urls: [{ url: 'a' }, { url: 'b' }] }).pageCount, 2);
});

test('常驻网站应按相对时长缩放进度条，单浏览器去重 100% 并复用语义分类色', () => {
  assert.equal(computeDomainBarRatio(1200, 1200), 100);
  assert.equal(computeDomainBarRatio(600, 1200), 50);
  assert.equal(computeDomainBarRatio(10, 1200), 6);
  assert.equal(computeDomainBarRatio(0, 1200), 0);

  assert.equal(
    formatDomainCompactSourceLabel(
      [{ browser_name: 'Google Chrome', duration: 1200, percentage: 100 }],
      1200,
      4200,
      '来源未知',
    ),
    '29% · Google Chrome',
  );
  assert.equal(
    formatDomainCompactSourceLabel(
      [
        { browser_name: 'Chrome', duration: 300, percentage: 60 },
        { browser_name: 'Arc', duration: 200, percentage: 40 },
      ],
      500,
      2000,
      '来源未知',
    ),
    'Chrome 60% · Arc 40%',
  );
  assert.equal(formatDomainCompactSourceLabel([], 100, 1000, '来源未知'), '来源未知');

  assert.deepEqual(
    buildProportionalDomainSegments(
      [{ browser_name: 'Google Chrome', duration: 600, percentage: 100, widthPct: 100 }],
      50,
      '#3B82F6',
    ),
    [
      {
        key: 'Google Chrome',
        browser_name: 'Google Chrome',
        percentage: 100,
        widthPct: 50,
        color: '#3B82F6',
      },
    ],
  );

  const multiSegments = buildProportionalDomainSegments(
    [
      { browser_name: 'Chrome', duration: 300, percentage: 60, widthPct: 60 },
      { browser_name: 'Arc', duration: 200, percentage: 40, widthPct: 40 },
    ],
    50,
    '#3B82F6',
  );
  assert.equal(multiSegments.length, 2);
  assert.equal(multiSegments[0]!.widthPct, 30);
  assert.equal(multiSegments[1]!.widthPct, 20);
});
