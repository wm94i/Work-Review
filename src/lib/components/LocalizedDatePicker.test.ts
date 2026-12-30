import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';

test('本地化日期选择器应支持 single 与 range 两种模式，并基于传入 locale 渲染', async () => {
  const source = await readFile(new URL('./LocalizedDatePicker.svelte', import.meta.url), 'utf8');

  assert.match(source, /export let mode(?:\s*:\s*DatePickerMode)? = 'single';/);
  assert.match(source, /export let localeCode = 'zh-CN';/);
  assert.match(source, /Intl\.DateTimeFormat\(localeCode/);
  assert.match(source, /mode === 'range'/);
  assert.match(source, /startDate/);
  assert.match(source, /endDate/);
  assert.match(source, /localized-date-picker__selection/);
  assert.match(source, /localized-date-picker__selection-chip/);
  assert.match(source, /startDate && endDate && startDate === endDate/);
});

test('本地化日期选择器应通过自定义面板展示日期，而不再依赖原生 type=date', async () => {
  const source = await readFile(new URL('./LocalizedDatePicker.svelte', import.meta.url), 'utf8');
  const appCss = await readFile(new URL('../../app.css', import.meta.url), 'utf8');

  assert.doesNotMatch(source, /type="date"/);
  assert.match(source, /popover/);
  assert.match(source, /inlinePanel/);
  assert.match(source, /localized-date-picker__popover--inline/);
  assert.match(source, /function portalToBody/);
  assert.match(source, /document\.body\.appendChild\(node\)/);
  assert.match(source, /updateFloatingPanelPosition/);
  assert.match(source, /localized-date-picker__popover--floating/);
  assert.match(appCss, /\.localized-date-picker__popover--floating/);
  assert.match(source, /document\.addEventListener\('mousedown'/);
  assert.match(source, /document\.addEventListener\('scroll'/);
  assert.match(source, /window\.addEventListener\('resize'/);
  assert.match(source, /keydown/);
  assert.match(source, /selectStart/);
  assert.match(source, /selectEnd/);
  assert.match(source, /localized-date-picker__day--start/);
  assert.match(source, /localized-date-picker__day--end/);
});

test('日期选择器星期表头应基于本地正午构造，在负偏移时区下仍与日历首列对齐', async () => {
  const source = await readFile(new URL('./LocalizedDatePicker.svelte', import.meta.url), 'utf8');

  assert.doesNotMatch(source, /const weekdayBase = new Date\(Date\.UTC\(/);
  assert.match(source, /const weekdayBase = new Date\(2026,\s*2,\s*1,\s*12\);/);

  const probeScript = `
    const weekdayBase = new Date(2026, 2, 1, 12);
    const addDays = (date, days) => { const next = new Date(date); next.setDate(next.getDate() + days); return next; };
    const monthStart = new Date(2026, 2, 1, 12);
    const gridStart = addDays(monthStart, -monthStart.getDay());
    const fmt = (date) => new Intl.DateTimeFormat('en', { weekday: 'short' }).format(date);
    const headers = Array.from({ length: 7 }, (_, i) => fmt(addDays(weekdayBase, i)));
    const firstRowWeekdays = Array.from({ length: 7 }, (_, i) => fmt(addDays(gridStart, i)));
    process.stdout.write(JSON.stringify({
      tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
      headers,
      firstRowWeekdays,
      firstDay: gridStart.getDate(),
    }));
  `;

  for (const tz of ['America/Los_Angeles', 'UTC', 'Asia/Shanghai']) {
    const raw = execFileSync(process.execPath, ['-e', probeScript], {
      env: { ...process.env, TZ: tz },
      encoding: 'utf8',
    });
    const parsed = JSON.parse(raw) as {
      tz: string;
      headers: string[];
      firstRowWeekdays: string[];
      firstDay: number;
    };
    assert.deepEqual(parsed.headers, parsed.firstRowWeekdays, `时区 ${tz} (实际 ${parsed.tz}) 表头应与首行星期一致`);
    assert.equal(parsed.headers[0], 'Sun');
    assert.equal(parsed.firstDay, 1);
  }
});
