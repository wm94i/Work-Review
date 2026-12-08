<p align="center">
  <img src="src-tauri/icons/icon.png" width="100" alt="Work Review">
</p>

<h1 align="center">Work Review</h1>

<p align="center">
  <strong>本地优先的个人工作回顾工具：自动记录上下文，帮你复盘与生成日报。</strong>
</p>

<p align="center">
  自动整理你使用过的应用、访问过的网站、窗口标题与可选截图，沉淀为可回看、可统计、可追问的本地时间线。<br />
  🔒 仅供个人使用 —— 数据默认存放在本机 SQLite，AI 与外部服务完全可选且由你自行配置。
</p>

<p align="center">
  <strong>简体中文</strong> · <a href="./README.en.md">English</a> · <a href="./README.tw.md">繁體中文</a>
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

## 为什么做 Work Review

面向个人工作复盘，帮你快速回答日常最容易遗忘的问题：

- 今天到底做了什么？最近几天主要在推进哪些事？
- 某个任务或项目大概投入了多少时间？
- 当时看过哪个网页、哪个窗口与具体上下文？
- 下班前如何快速整理出一份有条理的日报？

它的目标不是「监控」，而是帮助你**回忆、整理与复盘**自己的工作过程。

---

## 界面预览

以下截图均由运行中的桌面应用基于代表性本地数据截取：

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

<p align="center"><strong>日报</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/日报.png" alt="日报" width="720" />
</p>

<p align="center"><strong>工作助手</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/助手.png" alt="工作助手" width="720" />
</p>

<details>
<summary>展开查看更多界面截图（详情、小时总结、接入管理、各项设置与关于页）</summary>

<p align="center"><strong>时间线详情</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/时间线详情.png" alt="时间线详情" width="720" />
</p>

<p align="center"><strong>小时总结</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/小时总结.png" alt="小时总结" width="720" />
</p>

<p align="center"><strong>接入管理</strong></p>
<p align="center">
  <img src="docs/Introduction_zh/接入管理.png" alt="接入管理和 MCP Server 设置" width="720" />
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

## 核心功能

### 1. 自动记录与时间线
- **上下文采集**：自动记录前台应用、窗口标题、浏览器 URL（Chrome / Edge / Arc / Safari / Firefox / Zen 等）及使用时长，支持可选截图、多屏策略与 OCR。
- **空闲识别**：结合键鼠活动与屏幕变化检测，减少挂机误记。
- **时间线回看**：按时间轴检索、筛选并回看任意时段的窗口、网页与截图上下文，碎片活动自动聚合为连续工作 Session。

### 2. 概览统计与智能归类
- **多维度视图**：支持时长统计、分类筛选、趋势对比，并可按今日、本周、指定日期、日期范围查看小时活跃度。
- **常驻网站洞察**：按域名聚合访问记录，展示浏览器来源、页面数和时长，支持卡片内展开全部网站并编辑语义分类（改类自动回填历史）。
- **项目工时与专注指标**：按应用、窗口标题、域名或路径规则自动归集项目工时，提供专注度、上下文切换与打断统计。
- **智能分类库**：内置约 140 个常见域名与 70 个应用规则，结合 AI 自动学习并回溯修正历史记录。

### 3. 日报与周期复盘
- **结构化报告**：支持日 / 周 / 月周期复盘，支持多段工作时间（排除午休等非工作时段）。
- **灵活编辑与管理**：支持段落级编辑、钉选 / 隐藏 / 恢复、自定义提示词预设，以及阅读与编辑字体切换。
- **导出与同步**：支持 Markdown / Obsidian 区块增量导出、区间合并导出、自动导出，以及在「设置 → 存储」中执行 CSV / JSON 导出与本地/远端备份（应用内备份不包含 `skills/`、`agent_routines.json`、`mcp_clients.json`，迁移时请另行备份）。

### 4. 工作助手与界面体验
- **本地记录问答**：基于本地记录回答「今天做了什么」「某任务花了多久」等问题，支持基础模板、AI 增强以及配置模型后显示动态开场提示。
- **助手扩展**：在「工作助手 → 助手扩展」中管理运行记录、个人技能（`skills/<name>/SKILL.md`）、只读自动任务，以及逐次审批的外部 HTTP MCP 工具连接。
- **个性化界面**：提供「专业清爽（A）」「柔和层次（B）」「紧凑数据（C）」三套界面风格与浅色 / 深色主题，支持菜单栏/系统托盘快捷操作、可选桌面化身（Beta），以及简体中文 / English / 繁體中文 / العربية（RTL）四语界面。

---

## 隐私边界与 AI 模式

> Work Review 仅面向个人使用，**不适用于**员工监控、团队考勤、绩效考核或隐形追踪。

- **按应用精细控制**：支持设为「正常 / 脱敏 / 忽略」，脱敏模式自动跳过截图与 OCR。
- **敏感内容防护**：支持敏感关键词过滤、域名黑名单与严格未知网址脱敏；锁屏自动暂停，也可随时手动暂停/恢复。
- **本地优先存储**：工作记录默认保存在本机 SQLite；仅在你主动开启云模型、联网工具、外部 MCP 或远程存储/同步时，才将对应内容发送至你自行配置的服务。

| AI 模式 | 说明 |
|------|------|
| **基础模板（默认）** | 零配置、无需联网，直接输出稳定的结构化统计与日报 |
| **AI 增强（可选）** | 使用你自己的 API Key 或本地模型，让问答、归类与复盘总结更自然 |

**支持的提供商**：Ollama（本地）/ LM Studio（本地）/ OpenAI 兼容 / DeepSeek / 通义千问 / 智谱 / Kimi / 豆包 / MiniMax / SiliconFlow / Gemini / Claude / OpenRouter / Groq / xAI Grok / Mistral / 自定义接口。

---

## 快速开始

1. 从 [Releases](https://github.com/wm94i/Work-Review/releases/latest) 下载对应平台安装包
2. 按需授予系统权限（macOS 需授予屏幕录制与辅助功能权限；启用桌宠联动时一并授予输入监控）
3. 让应用在后台自然运行一段时间
4. 打开 **概览 / 时间线 / 日报** 回顾今天的工作

| 平台 | 安装包 |
|------|--------|
| macOS (Apple Silicon / Intel) | `.dmg` |
| Windows | `.exe` / 便携版 `.zip` |
| Linux x86_64 (X11 / Wayland) | `.deb` / `.rpm` / `.AppImage` |
| Linux ARM64 (aarch64) | `.deb` / `.rpm` / `.AppImage` |

<details>
<summary>macOS 权限与升级说明</summary>

- **权限**：截图需「录屏与系统录音（屏幕录制）」，桌宠联动需「辅助功能 + 输入监控」。未授录屏权限时应用会静默跳过截图，不反复弹窗，仍正常统计应用时长。
- **首次提示「已损坏」**：执行 `sudo xattr -rd com.apple.quarantine "/Applications/Work Review.app"`。
- **手动覆盖安装**：先从顶部菜单栏图标点击「退出」（或 `⌘Q`）关闭后台进程，再拖入替换（应用内「更新并重启」会自动处理）。
- **升级后权限失效**：可使用内置权限恢复向导；若仍提示无权限，在「系统设置 › 隐私与安全性」对应列表中用 **`-`** 移除旧的 **Work Review** 条目后点 **`+`** 重新添加并重启（详见 [#143](https://github.com/wm94i/Work-Review/issues/143)）。

</details>

<details>
<summary>Windows 安装与便携模式说明</summary>

- **运行依赖**：依赖 Microsoft Edge WebView2 Runtime。
- **Windows 11 智能应用控制**：当前 Windows 包未配置商业 Authenticode 签名，系统可能拦截启动。请从官方发布页下载；受管理设备请遵循管理员策略（详见 [#139](https://github.com/wm94i/Work-Review/issues/139)）。
- **便携模式（`.zip`）**：压缩包附带空 `Data` 目录；当 `Data` 与 EXE 同级存在时，数据库、配置、截图与更新设置均保存在其中（不自动导入旧数据，迁移需完全退出后手动复制到 `Data`；目录不可读写会直接报错而不静默回退）。升级时保留 `Data` 仅替换 EXE 即可（`Data` 可能含 API Key，请勿公开分享）。

</details>

<details>
<summary>Linux 依赖、兼容性与排障说明</summary>

**运行时工具链依赖：**

```bash
# Debian / Ubuntu 基础与 X11
sudo apt install xprintidle tesseract-ocr xdotool x11-utils scrot
# Wayland 窗口追踪与截图按桌面选用：gdbus (GNOME) / kdotool (KDE) / swaymsg / hyprctl；grim / gnome-screenshot / spectacle

# Fedora / RHEL / openSUSE
sudo dnf install xprintidle tesseract xdotool xorg-x11-utils gnome-screenshot procps-ng
sudo zypper install xprintidle tesseract-ocr xdotool xorg-x11-tools gnome-screenshot procps
```

**GLIBC 兼容性边界：**

AppImage 并非适用于任意 Linux 发行版的万能包。GLIBC 兼容性门禁只检查每个 Linux 发布包内的主程序 ELF，不代表扫描包内所有库或插件。当前允许的 GLIBC 版本上限为 2.35。每次构建的实际要求以发布工作流中的 GLIBC 检测输出为准。

**Ubuntu 24.04 / 24.10 Wayland（GNOME 46–47）截图闪屏/快门声修复：**

```bash
bash scripts/deb/reinstall.sh            # deb 方案（推荐）
bash scripts/deb/reinstall.sh --dry-run  # 预览操作
```

详见 [scripts/ubuntu-wayland-README.md](scripts/ubuntu-wayland-README.md)。

**KDE Plasma / Wayland 启动崩溃（`Gdk-Message: Error 71`）：**

这是 webkit2gtk/GTK 在 Wayland 下的上游问题（见 [tauri#10702](https://github.com/tauri-apps/tauri/issues/10702)）。新版本已默认注入规避参数；旧版本如遇闪退，优先使用以下命令启动：

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./Work_Review
```

若仍无法启动，再回退到 X11 后端作为最后兜底：

```bash
GDK_BACKEND=x11 ./Work_Review
```

</details>

---

## 扩展能力（Beta）

<details>
<summary>桌面化身</summary>

独立桌宠窗口，随当前工作状态呈现待机 / 办公 / 阅读 / 会议 / 音乐 / 视频等反馈，支持多端交互联动。

<p align="center">
  <img src="docs/桌宠.png" alt="桌面化身" width="220" />
</p>

</details>

<details>
<summary>Bot 联动（Telegram / 飞书 / 钉钉 / 企业微信）</summary>

通过本地 API 与多设备注册，在 Telegram / 飞书 / 钉钉 / 企业微信中远程查询记录与生成日报（支持 `/devices`、`/report`、`/generate` 等命令）。

- 飞书 / 钉钉 / 企业微信需先在「设置 → 接入管理」生成一次性绑定码，并在对话中发送 `/bind 绑定码` 完成授权。
- 企业微信优先使用智能机器人长连接（Bot ID + Secret，无需公网；同一机器人同时仅允许一条长连接）。
- 仅限个人及本人多设备使用。

</details>

<details>
<summary>Localhost API</summary>

在设置中手动开启 Localhost API 后，应用会在本地监听 HTTP 接口（默认 `127.0.0.1:47831`），使用 Bearer Token 鉴权（自动生成于数据目录的 `localhost_api_token.txt`）。

**认证方式**：除 `/health` 与飞书回调外，请求需携带 `Authorization: Bearer <token>`（或 Query 参数 `?token=<token>`）。

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/health` | 健康检查（免鉴权） |
| GET | `/v1/device` | 设备信息 |
| GET | `/v1/timeline/{date}` | 时间线（`YYYY-MM-DD`，支持 `?limit=&offset=&include_ocr=`；默认 500、上限 2000，需在 `config.json` 开启 `localhost_api_include_ocr` 且传 `include_ocr=true` 才返回 OCR） |
| GET | `/v1/activities/{date}` | 活动列表（支持 `?limit=&include_ocr=`，上限与 OCR 规则同时间线） |
| GET | `/v1/stats/projects` | 项目工时（`?date_from=&date_to=`，隐私规则优先） |
| GET | `/v1/stats/today` | 今日统计 |
| GET | `/v1/stats/overview` | 综合统计（`?mode=today\|date\|week\|range`） |
| GET | `/v1/stats/focus` | 专注度与上下文切换/打断指标（`?mode=today\|date\|week\|range`） |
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
| POST | `/v1/screenshots/capture` | 立即截取当前活动界面并返回 JPEG Base64（需已启用截图，不绕过隐私开关、不自动上传） |

> 即时截图响应包含 `capturedAt`、`width`、`height`、`mimeType`、`imageBase64` 及相对数据目录的 `relativePath`。

```bash
curl -H "Authorization: Bearer $(cat ~/work-review/localhost_api_token.txt)" \
  http://127.0.0.1:47831/v1/timeline/2026-05-20
```

</details>

<details>
<summary>MCP Server</summary>

通过 stdio 协议将本地工作记录接入 Claude Code / Cursor / VS Code Copilot 等 AI 编码工具。默认不返回 OCR 原文与截图路径（需在 `config.json` 显式设置 `mcp_include_ocr: true`），并严格执行当前隐私规则。

```bash
cargo build --release -p work-review-mcp-server
```

```json
{
  "mcpServers": {
    "work-review": {
      "command": "/path/to/work-review-mcp-server",
      "env": {
        "WORK_REVIEW_DB_PATH": "/path/to/workreview.db",
        "WORK_REVIEW_CONFIG_PATH": "/path/to/config.json"
      }
    }
  }
}
```

</details>

---

## 本地开发

```bash
npm install
npm run tauri:dev    # 开发模式
npm run tauri:build  # 打包构建
```

要求：Node.js 22+ / Rust stable / Tauri 2 CLI · 技术栈：Tauri 2 + Rust + Svelte 5 + SQLite

---

## 社区交流

<div align="center">
<table>
  <tr>
    <td align="center">
      <strong>微信交流群</strong><br /><br />
      <img src="docs/group/wechat-group.png" alt="微信群" width="220" />
    </td>
    <td align="center">
      <strong>微信公众号</strong><br /><br />
      <img src="docs/group/official-account.png" alt="公众号" width="220" />
    </td>
  </tr>
</table>
</div>

<p align="center">
  <small>若群二维码过期，可关注右侧公众号获取最新入口，或直接加入 Telegram 群</small>
</p>

<p align="center">
  <a href="https://t.me/+stYJLlkZbDYwM2Rl"><img src="https://img.shields.io/badge/Telegram-加入群组-26A5E4?style=flat-square&logo=telegram&logoColor=white" alt="Telegram"></a>
</p>

## 致谢

- 感谢 [linux.do](https://linux.do/) 社区的交流与反馈支持
- 桌面化身 BongoCat 资源改编自 [ayangweb/BongoCat](https://github.com/ayangweb/BongoCat)（MIT License），详见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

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
