import { writable, type Readable } from 'svelte/store';

export interface CacheActivity {
  readonly id: number | null;
}

export interface CacheEntry<TData = unknown> {
  data: TData;
  timestamp: number;
}

export interface OverviewCacheEntry<TData = unknown>
  extends CacheEntry<TData | null> {
  loading: boolean;
  date: string | null;
}

export interface TimelineCacheEntry<
  TActivity extends CacheActivity = CacheActivity,
  TSummary = unknown,
> extends CacheEntry<TActivity[]> {
  summaries: TSummary[];
}

export interface CacheState {
  overview: OverviewCacheEntry;
  timeline: Record<string, TimelineCacheEntry>;
  reports: Record<string, CacheEntry>;
  hourlySummaries: Record<string, unknown>;
  reportGenerating: boolean;
  config: unknown | null;
}

export type CacheInvalidationType = 'overview' | 'timeline' | 'report' | 'activities';
export type CacheValidityKey = 'overview' | 'timeline' | 'reports';

export interface CacheStore {
  subscribe: Readable<CacheState>['subscribe'];
  isValid(state: CacheState, key: 'overview'): boolean;
  isValid(
    entry: CacheEntry | null | undefined,
    key?: CacheValidityKey | null,
  ): boolean;
  setOverview: (data: unknown) => void;
  setTimeline: (
    date: string,
    data: CacheActivity[],
    summaries: unknown[],
  ) => void;
  setReport: (date: string, data: unknown) => void;
  setReportGenerating: (generating: boolean) => void;
  setConfig: (data: unknown | null) => void;
  getConfigVersion: () => number;
  addActivity: (activity: CacheActivity) => void;
  clear: () => void;
  invalidate: (type: CacheInvalidationType, date?: string | null) => void;
}

const CACHE_TTL: Record<CacheValidityKey | 'default', number> = {
  overview: 15_000,
  timeline: 30_000,
  reports: 300_000,
  default: 30_000,
};

const MAX_CACHE_DAYS = 7;
const MAX_CACHED_TIMELINE_ACTIVITIES = 120;

function getLocalDateString(): string {
  const now = new Date();
  const year = now.getFullYear();
  const month = String(now.getMonth() + 1).padStart(2, '0');
  const day = String(now.getDate()).padStart(2, '0');
  return `${year}-${month}-${day}`;
}

function createInitialState(): CacheState {
  return {
    overview: {
      data: null,
      timestamp: 0,
      loading: false,
      date: null,
    },
    timeline: {},
    reports: {},
    hourlySummaries: {},
    reportGenerating: false,
    config: null,
  };
}

function evictOldEntries<TEntry extends { timestamp?: number }>(
  entries: Record<string, TEntry>,
  currentDate: string,
): Record<string, TEntry> {
  if (Object.keys(entries).length <= MAX_CACHE_DAYS) {
    return entries;
  }

  // 日报 key 可能带有 locale 后缀，淘汰时只比较日期部分。
  const baseDate = String(currentDate).split(':')[0];
  const cutoff = new Date(`${baseDate}T12:00:00`);
  const filtered: Record<string, TEntry> = {};

  if (!Number.isNaN(cutoff.getTime())) {
    cutoff.setDate(cutoff.getDate() - MAX_CACHE_DAYS);
    const cutoffString = [
      cutoff.getFullYear(),
      String(cutoff.getMonth() + 1).padStart(2, '0'),
      String(cutoff.getDate()).padStart(2, '0'),
    ].join('-');

    for (const [key, value] of Object.entries(entries)) {
      if (String(key).split(':')[0] >= cutoffString) {
        filtered[key] = value;
      }
    }
  } else {
    Object.assign(filtered, entries);
  }

  // 兜底硬上限：向过去翻阅历史日期时，较新的日期都 >= cutoffString，
  // 若不做数量截断会导致缓存随历史浏览无限增长。
  // 同时始终钉住“当天（todayBase）”与即将写入的 baseDate，避免连续翻阅历史日期时把今天的时间线/日报淘汰掉
  // （否则 live addActivity 会因缺少今日缓存而丢失实时更新）；其余历史日期按最新访问截断，
  // 写入新条目后总保留天数仍稳定不超过 MAX_CACHE_DAYS + 1。
  const todayBase = getLocalDateString();
  const pinnedDates = new Set<string>([baseDate]);
  let hasPinnedToday = false;
  for (const key of Object.keys(filtered)) {
    const entryDate = String(key).split(':')[0];
    if (entryDate === todayBase && entryDate !== baseDate) {
      hasPinnedToday = true;
      pinnedDates.add(todayBase);
      break;
    }
  }
  const maxOtherDates = Math.max(0, MAX_CACHE_DAYS - (hasPinnedToday ? 1 : 0));

  const otherDateOrder = new Map<string, { timestamp: number; order: number }>();
  let order = 0;
  for (const [key, value] of Object.entries(filtered)) {
    const entryDate = String(key).split(':')[0];
    if (pinnedDates.has(entryDate)) {
      continue;
    }
    const ts = Number(value?.timestamp ?? 0);
    const existingMeta = otherDateOrder.get(entryDate);
    if (!existingMeta) {
      otherDateOrder.set(entryDate, { timestamp: ts, order });
      order += 1;
    } else if (ts > existingMeta.timestamp) {
      existingMeta.timestamp = ts;
    }
  }
  if (otherDateOrder.size <= maxOtherDates) {
    return filtered;
  }

  const orderedDates = Array.from(otherDateOrder.entries())
    .sort(([, a], [, b]) => (a.timestamp - b.timestamp) || (a.order - b.order));
  const keepDates = new Set(
    orderedDates.slice(orderedDates.length - maxOtherDates).map(([date]) => date),
  );
  const bounded: Record<string, TEntry> = {};
  for (const [key, value] of Object.entries(filtered)) {
    const entryDate = String(key).split(':')[0];
    if (pinnedDates.has(entryDate) || keepDates.has(entryDate)) {
      bounded[key] = value;
    }
  }

  return bounded;
}

function isCacheValid(state: CacheState, key: 'overview'): boolean;
function isCacheValid(
  entry: CacheEntry | null | undefined,
  key?: CacheValidityKey | null,
): boolean;
function isCacheValid(
  cache: unknown,
  key: CacheValidityKey | null = null,
): boolean {
  if (!cache || typeof cache !== 'object') {
    return false;
  }

  const cacheRecord = cache as Record<string, unknown>;
  const data = key !== null && cacheRecord[key] !== undefined
    ? cacheRecord[key]
    : cache;

  if (!data || typeof data !== 'object') {
    return false;
  }

  const entry = data as { timestamp?: unknown; date?: unknown };
  if (!entry.timestamp) {
    return false;
  }

  if (
    key === 'overview'
    && entry.date
    && entry.date !== getLocalDateString()
  ) {
    return false;
  }

  const ttl = key ? CACHE_TTL[key] : CACHE_TTL.default;
  return Date.now() - Number(entry.timestamp) < ttl;
}

function createCache(): CacheStore {
  const { subscribe, set, update } = writable<CacheState>(createInitialState());
  let configVersion = 0;

  return {
    subscribe,
    isValid: isCacheValid,

    setOverview(data) {
      update((state) => ({
        ...state,
        overview: {
          data,
          timestamp: Date.now(),
          loading: false,
          date: getLocalDateString(),
        },
      }));
    },

    setTimeline(date, data, summaries) {
      update((state) => {
        const timeline = {
          ...evictOldEntries(state.timeline, date),
          [date]: { data, summaries, timestamp: Date.now() },
        };
        return { ...state, timeline };
      });
    },

    setReport(date, data) {
      update((state) => {
        const reports = {
          ...evictOldEntries(state.reports, date),
          [date]: { data, timestamp: Date.now() },
        };
        return { ...state, reports };
      });
    },

    setReportGenerating(generating) {
      update((state) => ({ ...state, reportGenerating: generating }));
    },

    setConfig(data) {
      configVersion += 1;
      update((state) => ({ ...state, config: data }));
    },

    getConfigVersion() {
      return configVersion;
    },

    addActivity(activity) {
      update((state) => {
        const today = getLocalDateString();
        const cachedTimeline = state.timeline[today];
        if (!cachedTimeline) {
          return state;
        }

        const existing = cachedTimeline.data || [];
        if (
          activity.id != null
          && existing.some((item) => item.id === activity.id)
        ) {
          return state;
        }

        // 以“基础上限”和“已加载快照长度”的较大值为界，既防止长时间静默增长，
        // 又避免整日加载超过 120 条记录时在下一次实时截屏后被突然截断。
        const maxActivities = Math.max(MAX_CACHED_TIMELINE_ACTIVITIES, existing.length);
        const nextActivities = [activity, ...existing];
        const boundedActivities = nextActivities.length > maxActivities
          ? nextActivities.slice(0, maxActivities)
          : nextActivities;

        return {
          ...state,
          timeline: {
            ...state.timeline,
            [today]: {
              ...cachedTimeline,
              data: boundedActivities,
              timestamp: Date.now(),
            },
          },
        };
      });
    },

    clear() {
      configVersion += 1;
      set(createInitialState());
    },

    invalidate(type, date = null) {
      update((state) => {
        if (type === 'activities') {
          // 按应用或区间清理可能跨日期、跨语言；不能顺带清掉配置和生成锁。
          return { ...createInitialState(), config: state.config, reportGenerating: state.reportGenerating };
        }
        if (type === 'overview') {
          return {
            ...state,
            overview: { ...state.overview, timestamp: 0 },
          };
        }

        if (type === 'timeline' && date) {
          const timeline = { ...state.timeline };
          delete timeline[date];
          return { ...state, timeline };
        }

        if (type === 'report' && date) {
          const reports = { ...state.reports };
          delete reports[date];
          return { ...state, reports };
        }

        return state;
      });
    },
  };
}

export const cache: CacheStore = createCache();
export const getLocalDate: () => string = getLocalDateString;
