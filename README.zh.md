<p align="center">
  <img src="src-tauri/icons/icon.png" width="100" alt="Work Review">
</p>

<h1 align="center">Work Review</h1>

<p align="center">
  <strong>本地优先的个人工作回顾工具：自动记录上下文，帮你复盘和生成日报。</strong>
</p>

<p align="center">
  自动整理你使用过的应用、访问过的网站、窗口标题和可选截图，把零散工作痕迹变成可回看、可统计、可追问的时间线。
</p>

<p align="center">
  工作记录默认保存在本机。启用云模型、联网工具、外部 MCP 或远程存储 / 同步后，相关内容会按配置发送到对应服务；AI 功能完全可选。
</p>

<p align="center">
  <strong>🔒 仅供个人使用 —— 本地记录，外部服务由你配置。</strong>
</p>

<p align="center">
  <a href="./README.md">English</a> · <strong>简体中文</strong> · <a href="./README.tw.md">繁體中文</a>
</p>

<p align="center">
  <a href="https://github.com/wm94i/Work-Review/releases/latest">
    <img src="https://img.shields.io/github/v/release/wm94i/Work-Review?style=flat-square&color=blue" alt="Release">
  </a>
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue?style=flat-square" alt="Platform">
  <img src="https://img.shields.io/badge/%F0%9F%94%92%20local%20storage-green?style=flat-square" alt="Local Storage">
  <img src="https://img.shields.io/github/license/wm94i/Work-Review?style=flat-square" alt="License">
</p>

---

## 它解决什么问题

Work Review 面向个人工作复盘，适合用来回答这些问题：

- 我今天到底做了什么？
- 这几天主要在推进什么？
- 某个任务大概花了多少时间？
- 我当时看过哪个页面、哪个窗口、哪些上下文？
- 今天的日报怎么快速整理出来？

它的重点不是“监督”，而是帮助你**回忆、整理和复盘**自己的工作过程。

---

## 核心能力

- **自动记录工作上下文** — 记录前台应用、浏览器页面、窗口标题、使用时长、可选截图和 OCR 文本，减少手动补记
- **统一时间线和统计** — 概览、时间线、工作助手、日报共用同一份本地记录，既能看趋势，也能追到具体上下文
- **本地记录问答** — 用基础模板或你配置的模型回答“今天做了什么”“某个任务花了多久”“最近在推进什么”等问题
- **日报与周期复盘** — 生成日 / 周 / 月报告，支持 Markdown 与 Obsidian 增量导出、段落编辑及管理
- **助手扩展** — 查看运行与审批轨迹、维护个人技能、配置只读自动任务，并经逐次确认调用外部 MCP 工具
- **隐私优先，本地可控** — 数据默认保存在本地 SQLite；AI 可不启用，模型调用使用你自己的 API Key，不经第三方中转
- **桌面化身 Beta** — 用桌面化身反馈工作状态，并逐步扩展到主动提醒和上下文辅助
- **三套界面风格与浅深主题** — 在「专业清爽（A）」「柔和层次（B）」「紧凑数据（C）」之间即时切换，浅色 / 深色双主题下呈现清晰区分的配色层次、圆角、阴影与信息密度
- **多语言界面** — 支持简体中文、English、繁體中文、العربية（阿拉伯语，RTL 布局）

---

## 界面预览

以下截图由本地运行中的桌面应用自动截取，使用对应语言界面和代表性的本地数据，覆盖主要工作流和配置界面。

### 核心工作流

<p align="center">
  <img src="docs/Introduction_zh/工作流.gif" alt="核心工作流动图" width="720" />
</p>

<p align="center"><strong>概览</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/概览.png" alt="概览" width="720" />
</p>

<p align="center"><strong>时间线</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/时间线.png" alt="时间线" width="720" />
</p>

<p align="center"><strong>时间线详情</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/时间线详情.png" alt="时间线详情" width="720" />
</p>

<p align="center"><strong>日报</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/日报.png" alt="日报" width="720" />
</p>

<p align="center"><strong>工作助手</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/助手.png" alt="工作助手" width="720" />
</p>

<p align="center"><strong>接入管理</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/接入管理.png" alt="接入管理和 MCP Server 设置" width="720" />
</p>

<details>
<summary>更多截图：小时总结、设置与关于页</summary>

<p align="center"><strong>小时总结</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/小时总结.png" alt="小时总结" width="720" />
</p>

<p align="center"><strong>通用设置</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/设置-通用.png" alt="通用设置" width="720" />
</p>

<p align="center"><strong>外观设置</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/设置-外观.png" alt="外观设置" width="720" />
</p>

<p align="center"><strong>AI 模型</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/设置-AI模型.png" alt="AI 模型设置" width="720" />
</p>

<p align="center"><strong>桌面化身</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/设置-桌面化身.png" alt="桌面化身设置" width="720" />
</p>

<p align="center"><strong>隐私设置</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/设置-隐私.png" alt="隐私设置" width="720" />
</p>

<p align="center"><strong>存储设置</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/设置-存储.png" alt="存储设置" width="720" />
</p>

<p align="center"><strong>关于</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/关于.png" alt="关于 Work Review" width="720" />
</p>

</details>

---

## 隐私与边界

Work Review 从设计上面向个人使用，不适用于：员工监控 · 团队考勤 · 绩效考核 · 隐形追踪

你可以按需控制记录范围：

- 按应用设置为「正常 / 脱敏 / 忽略」，脱敏模式自动跳过截图和 OCR
- 敏感关键词自动过滤 · 域名黑名单 · 启用未知网址脱敏时严格保留未知状态（不拿同标题历史替代）
- 锁屏自动暂停 · 手动暂停/恢复 · macOS 未授录屏权限时静默跳过截图，不再反复触发系统弹框
- AI 仅在你主动配置模型后启用，默认关闭

---

## 功能概览

### 自动记录

- 前台应用（含跨平台原生应用图标）、窗口标题、浏览器 URL（支持 Chrome / Edge / Arc / Safari / Firefox / Zen 等主流浏览器）、使用时长和分类记录
- 可选截图与 OCR，支持多屏策略
- 键鼠活动 + 屏幕变化空闲检测，减少挂机误记
- 低内存常驻运行：历史缓存有界、缩略图按需加载、空闲 OCR 进程定时回收，隐藏主窗口时跳过重型 DOM 重绘
- 时间线回看任意时段的页面、窗口和上下文

### 智能整理

- 工作助手基于本地记录问答，支持基础模板、AI 增强，以及配置模型后显示动态开场提示
- 概览页答案优先：一句话洞察总结、KPI 卡带较上周同日对比、「今日节奏」主视觉卡（分类构成条 + 按天投入柱状图）
- 常驻网站按域名聚合，支持按相对时长缩放的比例进度条与语义分类着色，展示浏览器来源、页面数和时长，支持卡片内展开全部网站并编辑语义分类（展开态支持搜索与未分类筛选）
- 支持时长统计、分类筛选、趋势对比、自然语言时间范围，并可按今日、本周、指定日期、日期范围查看小时活跃度
- 本地记录通过应用名、窗口标题、域名和路径规则归集项目工时，并提供专注、上下文切换与打断指标
- 碎片活动聚合为连续工作 Session
- 内置分类知识库（约 140 个域名 + 70 个应用）+ AI 自动学习归类，并回溯修正历史

### 日报与复盘

- 结构化日报，含 TL;DR 洞察条、参照系 KPI、数据对照面板
- 支持日 / 周 / 月周期复盘、Markdown / Obsidian 区块增量导出，以及可选日报阅读与编辑字体
- 导出下拉菜单（Markdown / 区间合并导出 / 复制全文）+ 生成设置抽屉（预设 / 系统提示覆盖 / 段落管理）
- 生成中骨架屏 + 昨日日报醒目横幅
- 历史回看、自动导出、段落级钉选/隐藏/恢复，AI 编排顺序可缓存复用
- AI 增强下的附加提示词和自定义模型
- 网站语义分类：修改域名分类后自动回填历史
- 多段工作时间：如上午 + 下午，休息时间不计入

### 助手扩展

在「工作助手 → 助手扩展」管理：

- **运行记录**：查看状态、工具审批、数据边界及上下文压缩事件；输入与错误摘要会清洗常见凭证
- **个人技能**：创建或编辑本机 `skills/<name>/SKILL.md`，在工作复盘模式按需加载复用步骤
- **自动任务**：支持每日、间隔或手动触发，需应用保持运行；只读执行，默认使用本机统计或本地模型，调用云模型需对单条任务明确开启
- **工具连接（MCP）**：接入 HTTP MCP 服务，每次工具调用均需确认；公网使用 HTTPS，回环端点需显式允许，普通聊天、Bot 和后台任务不接入

在「设置 → 存储」可导出 CSV / JSON、备份与恢复。升级前请备份完整数据目录；1.2.0 自动迁移数据库至 Schema 4。应用内备份不包含个人技能、自动任务和 MCP 配置，请另行安全备份 `skills/`、`agent_routines.json`、`mcp_clients.json`；恢复会保留目标机器的这些文件。

### 界面、托盘与更新体验

- **三套界面风格**：**专业清爽（A）**（平直零阴影效率工具感）、**柔和层次（B）**（大圆角、柔和光晕与悬浮层次）、**紧凑数据（C）**（窄侧栏与全页高密度紧凑排版），均支持浅色 / 深色 / 跟随系统主题与可选自定义背景图
- **连续滚动设置页**：左侧分组导航跟随定位，向下滚动且存在未保存改动时底部浮现毛玻璃保存 / 放弃栏，支持 `⌘S` / `Ctrl+S` 快捷保存
- **菜单栏 / 系统托盘快捷操作**：顶部只读展示录制状态与今日时长，录制/暂停双态图标与悬停提示自动同步；支持直达时间线 / 今日日报 / 设置、定时暂停（15 / 30 / 60 分钟，到点自动恢复）与一键切换截屏开关
- **非侵入式静默更新**：启动后静默检查更新，发现新版本时点亮侧栏角标并弹出可操作轻提示；更新弹窗支持版本对比、下载进度、失败重试、直接重启、可选预发布通道与失效代理直连兜底

---

## AI 模式

Work Review 的核心始终是**本地记录**。AI 的作用是让记录更容易阅读和复盘，而不是使用前提。

| 模式 | 说明 |
|------|------|
| **基础模板** | 零配置，输出稳定的结构化结果 |
| **AI 增强** | 调用你自行配置的模型服务，让问答和总结更自然 |

支持的提供商：Ollama (本地) / LM Studio (本地) / OpenAI 兼容 / DeepSeek / 通义千问 / 智谱 / Kimi / 豆包 / MiniMax / SiliconFlow / Gemini / Claude / OpenRouter / Groq / xAI Grok / Mistral / 自定义接口

---

## 快速开始

1. 从 [Releases](https://github.com/wm94i/Work-Review/releases/latest) 下载对应平台安装包
2. macOS 需授予屏幕录制、辅助功能权限（启用桌宠联动时一并授予输入监控）
3. 保持后台运行一段时间
4. 回到概览 / 时间线 / 日报查看当天记录

| 平台 | 安装包 |
|------|--------|
| macOS (Apple Silicon / Intel) | `.dmg` |
| Windows | `.exe` / 便携版 `.zip` |
| Linux x86_64 (X11 / Wayland) | `.deb` / `.rpm` / `.AppImage` |
| Linux ARM64 (aarch64) | `.deb` / `.rpm` / `.AppImage` |

**macOS：** 截图需「录屏与系统录音（屏幕录制）」权限，桌宠联动需「辅助功能 + 输入监控」。未授予录屏权限时应用会静默跳过截图，不再反复触发系统弹框，同时继续正常记录应用使用时长。首次提示「已损坏」时：`sudo xattr -rd com.apple.quarantine "/Applications/Work Review.app"`。手动下载 `.dmg` 拖入替换前，请先从顶部菜单栏图标点击「退出」（或按 `⌘Q`）彻底关闭后台常驻进程（关闭主窗口默认隐藏到托盘；应用内「更新并重启」会自动替换）。`v1.2.2` 起内置三项权限恢复向导（覆盖屏幕录制、辅助功能与输入监控，升级后自动清理一次旧 ad-hoc TCC 残留、返回焦点自动刷新并支持一键重启）；升级后若仍持续提示无权限（即使开关已开启），请在「系统设置 › 隐私与安全性 › 录屏与系统录音（屏幕录制）/ 辅助功能」（如开启桌宠联动，一并检查「输入监控」）中，选中所有旧的 **Work Review** 条目点下方 **`-`** 号移除，再点 **`+`** 或拖入 `/Applications/Work Review.app` 重新勾选并重启应用即可恢复（原因见 [#143](https://github.com/wm94i/Work-Review/issues/143)）。

**Windows：** 依赖 Microsoft Edge WebView2 Runtime。

**Windows 便携模式（`v1.1.4-rc.2` 起提供，#182）：**
- 便携 ZIP 包含空 `Data` 目录。EXE 同级存在 `Data` 时，数据库、配置、截图和更新设置固定存放于其中，优先于本机自定义目录，不新增设置开关；没有该目录时沿用原有行为。
- 不自动导入旧数据。已有用户请先备份、完全退出程序，再将完整数据目录复制到 `Data`；移动时一起携带 EXE 和 `Data`。目录不可读写会明确报错，不悄悄回退。
- 更新需下载便携 ZIP，退出后替换 EXE 并保留原 `Data`，不运行安装版更新器。便携模式不能切换到外部数据目录；退出并备份、移走 `Data` 后可恢复本机原有目录。
- WebView2 缓存、自启动注册和用户选择的外部导出路径仍由系统管理；`Data` 可能含 API Key，请勿公开分享。

**[v1.2.2 正式版](https://github.com/wm94i/Work-Review/releases/tag/v1.2.2) 提供 Windows 安装包与便携 ZIP，包含三套界面风格视觉重构、原色精修图标与菜单栏快捷操作、常驻网站比例排行优化、常驻内存优化、跨平台原生图标与浏览器 URL 隐私修复、新版静默更新与 macOS 权限恢复向导；详见 [变更记录](./CHANGELOG.md#122---2026-12-03)。**

> **Windows 11 智能应用控制**：当前 Windows 包未配置商业 Authenticode 签名，系统可能拦截启动。请从官方发布页下载；受管理设备请遵循管理员策略。详见 [#139](https://github.com/wm94i/Work-Review/issues/139)。

**Linux：** 截图和窗口追踪依赖当前会话类型与工具链。<details><summary>依赖说明</summary>

```bash
# 基础
sudo apt install xprintidle tesseract-ocr
# X11
sudo apt install xdotool x11-utils scrot
# Wayland: gdbus (GNOME) / kdotool (KDE) / swaymsg (Sway) / hyprctl (Hyprland)
# 截图: grim / gnome-screenshot / spectacle

# RPM-based distributions
sudo dnf install xprintidle tesseract xdotool xorg-x11-utils gnome-screenshot procps-ng
sudo zypper install xprintidle tesseract-ocr xdotool xorg-x11-tools gnome-screenshot procps
```

</details>

AppImage 并非适用于任意 Linux 发行版的万能包。GLIBC 兼容性门禁只检查每个 Linux 发布包内的主程序 ELF，不代表扫描包内所有库或插件。当前允许的 GLIBC 版本上限为 2.35。每次构建的实际要求以发布工作流中的 GLIBC 检测输出为准。

Ubuntu 24.04 / 24.10 Wayland (GNOME 46–47) 用户如遇截图闪屏/快门声问题，可使用一键安装脚本自动修复：

```bash
bash scripts/deb/reinstall.sh      # deb 方案（推荐）
bash scripts/deb/reinstall.sh --dry-run  # 预览操作
```

详见 [scripts/ubuntu-wayland-README.md](scripts/ubuntu-wayland-README.md)。

**KDE Plasma / Wayland 启动崩溃（Fedora、Arch、openSUSE 等）：** 若应用启动后立即退出并报 `Gdk-Message: Error 71 (Protocol error) dispatching to Wayland display.`，这是 webkit2gtk/GTK 在 Wayland 下的上游缺陷（见 [tauri#10702](https://github.com/tauri-apps/tauri/issues/10702)），在 KDE Plasma + NVIDIA 上最常见。新版本已在启动时自动注入 `WEBKIT_DISABLE_DMABUF_RENDERER=1`。旧版本若仍崩溃，优先手动用同一个 workaround 启动：

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./Work_Review
```

如果仍无法启动，再强制走 X11 后端作为最后兜底。部分 Wayland 桌面下 X11 兜底可能会出现渲染异常：

```bash
GDK_BACKEND=x11 ./Work_Review
```

---

## 扩展能力（Beta）

<details>
<summary>桌面化身</summary>

用独立桌宠窗口反馈待机/办公/阅读/会议/音乐/视频等状态。

<img src="docs/桌宠.png" alt="桌面化身" width="220" />

当前仍在持续完善中，会继续改进交互联动、状态表达和预设细节。

</details>

<details>
<summary>Bot 联动（Telegram / 飞书 / 钉钉 / 企业微信）</summary>

通过本地 API + 多设备注册，从 Telegram / 飞书 / 钉钉 / 企业微信远程查询记录与生成日报。支持命令：`/devices`、`/report`、`/generate` 等。企业微信优先使用智能机器人长连接（Bot ID + Secret，无需公网）；同一机器人同时只能保持一条长连接。仅限个人和本人多设备联动使用。

</details>

<details>
<summary>Localhost API</summary>

开启 Localhost API 后，应用会在本地开放 HTTP API（默认 `127.0.0.1:47831`），鉴权方式为 Bearer Token（首次启动自动生成，保存在数据目录的 `localhost_api_token.txt`）。

### 认证

所有请求（`/health` 和飞书回调除外）需携带 Token：

```
Authorization: Bearer <token>
```

或通过 Query 参数：`?token=<token>`

### 接口列表

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/health` | 健康检查（免鉴权） |
| GET | `/v1/device` | 设备信息 |
| GET | `/v1/timeline/{date}` | 时间线（`date` 格式 `YYYY-MM-DD`，支持 `?limit=&offset=&include_ocr=`；默认 500 条、上限 2000 条；需在 config.json 开启 `localhost_api_include_ocr` 且请求带 `include_ocr=true` 才返回 OCR 文本） |
| GET | `/v1/activities/{date}` | 活动列表（支持 `?limit=&include_ocr=`；条数上限与 OCR 规则同时间线） |
| GET | `/v1/stats/projects` | 项目工时（`?date_from=&date_to=`，隐私规则优先） |
| GET | `/v1/stats/today` | 今日统计 |
| GET | `/v1/stats/overview` | 综合统计（`?mode=today|date|week|range`） |
| GET | `/v1/stats/focus` | 专注度与上下文切换/打断指标（`?mode=today|date|week|range`） |
| GET | `/v1/stats/daily/{date}` | 指定日期统计 |
| GET | `/v1/reports` | 日报列表（`?limit=`） |
| GET | `/v1/reports/{date}` | 指定日期日报（`?locale=`） |
| GET | `/v1/reports/generate` | 生成日报（`?date=&locale=&force=true`） |
| POST | `/v1/reports/export-markdown` | 导出日报 Markdown（body: `{ date, locale }`） |
| GET | `/v1/apps/recent` | 最近使用的应用 |
| GET | `/v1/apps/category-overview` | 应用分类概览 |
| GET | `/v1/categories` | 应用分类列表 |
| GET | `/v1/categories/semantic` | 语义分类列表 |
| GET | `/v1/hourly-summaries/{date}` | 按小时汇总 |
| GET | `/v1/hourly-app-breakdown/{date}` | 按小时应用分布 |
| GET | `/v1/period-review` | 周 / 月复盘（`?type=month&key=2026-11&locale=zh-CN&force=true`；周 key 如 `2026-W47`） |
| GET | `/v1/weekly-review` | 周报（`?date_from=&date_to=&limit=`） |
| GET | `/v1/storage/stats` | 存储统计 |
| POST | `/v1/screenshots/capture` | 立即截取当前活动界面并返回 JPEG Base64（需已启用截图） |

截图响应包含 `capturedAt`、`width`、`height`、`mimeType`、`imageBase64` 和相对于数据目录的 `relativePath`。该接口会绕过定时截图间隔，但不会绕过截图隐私开关，也不会自动上传图像。

### 示例

```bash
# 获取今日时间线
curl -H "Authorization: Bearer $(cat ~/work-review/localhost_api_token.txt)" \
  http://127.0.0.1:47831/v1/timeline/2026-05-20

# 生成日报
curl -H "Authorization: Bearer $(cat ~/work-review/localhost_api_token.txt)" \
  "http://127.0.0.1:47831/v1/reports/generate?date=2026-05-20"
```

</details>

<details>
<summary>MCP Server</summary>

通过 stdio 协议将工作记录接入 AI 编码工具（Claude Code / Cursor / VS Code Copilot 等）。MCP 默认不返回 OCR 原文与截图路径（需在 `config.json` 中显式设置 `mcp_include_ocr: true`）并按当前隐私规则脱敏；飞书 / 钉钉 / 企业微信 Bot 需先在「设置 → 接入管理」生成一次性绑定码并在对话中发送 `/bind 绑定码` 完成授权。

```bash
cargo build --release -p work-review-mcp-server
```

```json
{
  "mcpServers": {
    "work-review": {
      "command": "/path/to/work-review-mcp-server",
      "env": {
        "WORK_REVIEW_DB_PATH": "/path/to/work_review.db",
        "WORK_REVIEW_CONFIG_PATH": "/path/to/config.json"
      }
    }
  }
}
```

</details>

---

## 开发

```bash
npm install
npm run tauri:dev    # 开发
npm run tauri:build  # 构建
```

要求：Node.js 22+ / Rust stable / Tauri 2 CLI · 技术栈：Tauri 2 + Rust + Svelte 5 + SQLite

---

## 社区交流

<p align="center"><strong>微信群</strong></p>

<p align="center">
  <img src="docs/group/wechat-group.png" alt="微信群" width="220" />
</p>

<p align="center"><small>如果二维码失效，关注下方公众号获取最新进群方式，或者进 TG 群吐槽</small></p>

---

<p align="center"><strong>公众号</strong></p>

<p align="center">
  <img src="docs/group/official-account.png" alt="公众号" width="220" />
</p>

---

<p align="center">
  <a href="https://t.me/+stYJLlkZbDYwM2Rl"><img src="https://img.shields.io/badge/Telegram-加入群组-26A5E4?style=flat-square&logo=telegram&logoColor=white" alt="Telegram"></a>
</p>

## 致谢

- 感谢 [linux.do](https://linux.do/) 社区的交流与讨论支持
- 桌面化身 BongoCat 资源改编自 [ayangweb/BongoCat](https://github.com/ayangweb/BongoCat) (MIT License)，详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

## License

[MIT](./LICENSE) © 2026 wm94i

---

## 历史星标

<a href="https://www.star-history.com/?repos=wm94i%2FWork-Review&type=date&legend=top-left">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&theme=dark&legend=top-left" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&legend=top-left" />
    <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&legend=top-left" width="720" />
  </picture>
</a>
