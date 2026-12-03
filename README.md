<p align="center">
  <img src="src-tauri/icons/icon.png" width="100" alt="Work Review">
</p>

<h1 align="center">Work Review</h1>

<p align="center">
  <strong>A local-first personal work review tool that records context, helps you review your day, and generates daily reports.</strong>
</p>

<p align="center">
  Automatically organizes the apps you used, websites you visited, window titles, and optional screenshots into a local timeline you can review, analyze, and ask questions about.<br />
  🔒 For personal use only — stored in local SQLite by default; AI and external services are completely optional and user-configured.
</p>

<p align="center">
  <strong>English</strong> · <a href="./README.zh.md">简体中文</a> · <a href="./README.tw.md">繁體中文</a>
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

## Why Work Review

Built for personal work reflection, helping you answer everyday questions effortlessly:

- What did I actually work on today and over the past few days?
- Roughly how much time went into a specific task or project?
- Which pages, windows, and context was I looking at earlier?
- How do I put together a clear daily report in seconds?

The focus is never surveillance — it is helping you **recall, organize, and review** your own work.

---

## Interface Preview

Captured directly from the running desktop app with representative local data:

<p align="center">
  <img src="docs/Introduction_en/工作流.gif" alt="Core workflow animation" width="720" />
</p>

<p align="center"><strong>Overview</strong></p>
<p align="center">
  <img src="docs/Introduction_en/概览.png" alt="Overview" width="720" />
</p>

<p align="center"><strong>Timeline</strong></p>
<p align="center">
  <img src="docs/Introduction_en/时间线.png" alt="Timeline" width="720" />
</p>

<p align="center"><strong>Daily Report</strong></p>
<p align="center">
  <img src="docs/Introduction_en/日报.png" alt="Daily Report" width="720" />
</p>

<p align="center"><strong>Work Assistant</strong></p>
<p align="center">
  <img src="docs/Introduction_en/助手.png" alt="Work Assistant" width="720" />
</p>

<details>
<summary>More screenshots (timeline detail, hourly summary, integrations, settings & about)</summary>

<p align="center"><strong>Timeline Detail</strong></p>
<p align="center">
  <img src="docs/Introduction_en/时间线详情.png" alt="Timeline Detail" width="720" />
</p>

<p align="center"><strong>Hourly Summary</strong></p>
<p align="center">
  <img src="docs/Introduction_en/小时总结.png" alt="Hourly Summary" width="720" />
</p>

<p align="center"><strong>Integrations</strong></p>
<p align="center">
  <img src="docs/Introduction_en/接入管理.png" alt="Integrations and MCP Server settings" width="720" />
</p>

<p align="center"><strong>General Settings</strong></p>
<p align="center">
  <img src="docs/Introduction_en/设置-通用.png" alt="General Settings" width="720" />
</p>

<p align="center"><strong>Appearance</strong></p>
<p align="center">
  <img src="docs/Introduction_en/设置-外观.png" alt="Appearance Settings" width="720" />
</p>

<p align="center"><strong>AI Models</strong></p>
<p align="center">
  <img src="docs/Introduction_en/设置-AI模型.png" alt="AI Model Settings" width="720" />
</p>

<p align="center"><strong>Desktop Avatar</strong></p>
<p align="center">
  <img src="docs/Introduction_en/设置-桌面化身.png" alt="Desktop Avatar Settings" width="720" />
</p>

<p align="center"><strong>Privacy</strong></p>
<p align="center">
  <img src="docs/Introduction_en/设置-隐私.png" alt="Privacy Settings" width="720" />
</p>

<p align="center"><strong>Storage</strong></p>
<p align="center">
  <img src="docs/Introduction_en/设置-存储.png" alt="Storage Settings" width="720" />
</p>

<p align="center"><strong>About</strong></p>
<p align="center">
  <img src="docs/Introduction_en/关于.png" alt="About Work Review" width="720" />
</p>

</details>

---

## Key Features

### 1. Automatic Recording & Timeline
- **Context capture**: Records foreground apps, window titles, browser URLs (Chrome / Edge / Arc / Safari / Firefox / Zen, etc.), and duration, with optional screenshots, multi-display strategies, and OCR.
- **Idle detection**: Combines keyboard/mouse activity with screen-change detection to avoid false idle records.
- **Timeline review**: Filter and inspect windows, URLs, and screenshot context for any period; fragmented activity is automatically grouped into continuous work sessions.

### 2. Overview & Smart Organization
- **Multi-range analytics**: Duration stats, category filtering, trend comparisons, and hourly activity across Today, Week, Date, and Range views.
- **Top website insights**: Aggregates visited domains with browser sources, page counts, duration, inline expansion, and editable semantic categorization (automatically backfilling history).
- **Project & focus metrics**: Attributes project time via app, window title, domain, and path rules, alongside focus, context-switch, and interruption metrics.
- **Built-in classification**: ~140 domains and 70 apps built in, plus optional AI auto-learning that updates historical records.

### 3. Daily & Periodic Reports
- **Structured reviews**: Generates daily, weekly, and monthly reports with multi-segment work hours (excluding breaks).
- **Flexible editing**: Paragraph-level editing, pin / hide / restore controls, custom prompt presets, and selectable reading/editing fonts.
- **Export & backup**: Supports Markdown / Obsidian incremental section export, date-range merging, auto-export, plus CSV / JSON export and local/remote backup in **Settings → Storage** (in-app backups exclude `skills/`, `agent_routines.json`, and `mcp_clients.json` — back these up separately).

### 4. Work Assistant & Experience
- **Q&A over local records**: Ask questions about your day using the zero-config basic template or your configured AI model, with dynamic opening prompts after a model is configured.
- **Assistant extensions**: Manage run history, personal local skills (`skills/<name>/SKILL.md`), read-only scheduled tasks, and per-call approved HTTP MCP tools under **Work Assistant → Assistant Extensions**.
- **Personalizable workspace**: Switch between Quiet Pro (A), Soft Layers (B), and Compact Data (C) visual styles with light/dark themes, menu bar / tray quick actions, optional Desktop Avatar (Beta), and 4 UI languages (Simplified Chinese, English, Traditional Chinese, and Arabic RTL).

---

## Privacy & AI Modes

> Work Review is built strictly for personal use — **not** for employee monitoring, team attendance, performance scoring, or covert tracking.

- **Per-app controls**: Set any app to Normal / Anonymize / Ignore; Anonymize automatically skips screenshots and OCR.
- **Sensitive content protection**: Keyword filtering, domain blacklist, and strict unknown-URL anonymization; auto-pauses on screen lock and supports instant manual pause/resume.
- **Local-first by default**: Records stay in local SQLite; data is only sent externally when you explicitly enable cloud models, web search, external MCP, or remote storage / sync.

| AI Mode | Description |
|------|------|
| **Basic Template (Default)** | Zero configuration and fully offline — produces clean, deterministic stats and reports |
| **AI Enhanced (Optional)** | Uses your own API key or local model for more natural Q&A, categorization, and summaries |

**Supported providers**: Ollama (local) / LM Studio (local) / OpenAI compatible / DeepSeek / Qwen / Zhipu / Kimi / Doubao / MiniMax / SiliconFlow / Gemini / Claude / OpenRouter / Groq / xAI Grok / Mistral / Custom endpoint.

---

## Quick Start

1. Download the installer for your platform from [Releases](https://github.com/wm94i/Work-Review/releases/latest)
2. Grant optional OS permissions as needed (macOS requires Screen Recording & Accessibility, plus Input Monitoring for Desktop Avatar linkage)
3. Let it run quietly in the background
4. Open **Overview / Timeline / Daily Report** to review your day

| Platform | Installer |
|------|--------|
| macOS (Apple Silicon / Intel) | `.dmg` |
| Windows | `.exe` / portable `.zip` |
| Linux x86_64 (X11 / Wayland) | `.deb` / `.rpm` / `.AppImage` |
| Linux ARM64 (aarch64) | `.deb` / `.rpm` / `.AppImage` |

<details>
<summary>macOS permissions & upgrade notes</summary>

- **Permissions**: Screenshots require **Screen & System Audio Recording**; Desktop Avatar linkage requires **Accessibility + Input Monitoring**. When Screen Recording is ungranted, screenshots are skipped silently without repeated OS prompts while app tracking continues normally.
- **"App is damaged" on first launch**: Run `sudo xattr -rd com.apple.quarantine "/Applications/Work Review.app"`.
- **Manual `.dmg` replacement**: Quit the tray process first via the menu bar icon (**Quit** or `⌘Q`) before replacing `/Applications/Work Review.app` (in-app **Update & Restart** handles this automatically).
- **Permissions after upgrade**: Use the built-in permission recovery guide; if access still fails, remove old **Work Review** entries with **`-`** in **System Settings › Privacy & Security**, re-add via **`+`**, and relaunch (see [#143](https://github.com/wm94i/Work-Review/issues/143)).

</details>

<details>
<summary>Windows installation & portable mode</summary>

- **Runtime**: Requires Microsoft Edge WebView2 Runtime.
- **Windows 11 Smart App Control**: Windows packages currently have no commercial Authenticode signing, so Windows may block startup. Download from the official release page and follow administrator policy on managed devices (see [#139](https://github.com/wm94i/Work-Review/issues/139)).
- **Portable mode (`.zip`)**: Includes an empty `Data` folder beside the EXE. When present, the database, config, screenshots, and update settings stay inside `Data` (no automatic import — fully exit before copying existing data into `Data`; an unreadable/unwritable `Data` folder aborts startup with an error instead of silently falling back). To update, exit and replace only the EXE while keeping `Data` (`Data` may contain API keys — never share publicly).

</details>

<details>
<summary>Linux dependencies, compatibility & troubleshooting</summary>

**Runtime toolchain dependencies:**

```bash
# Debian / Ubuntu (base & X11)
sudo apt install xprintidle tesseract-ocr xdotool x11-utils scrot
# Wayland (by desktop): gdbus (GNOME) / kdotool (KDE) / swaymsg / hyprctl; grim / gnome-screenshot / spectacle

# Fedora / RHEL / openSUSE
sudo dnf install xprintidle tesseract xdotool xorg-x11-utils gnome-screenshot procps-ng
sudo zypper install xprintidle tesseract-ocr xdotool xorg-x11-tools gnome-screenshot procps
```

**GLIBC compatibility boundary:**

AppImage is not a universal package for every Linux distribution. The GLIBC compatibility gate checks only the main program ELF inside each Linux release package; it does not scan every bundled library or plugin. The current maximum allowed GLIBC version is 2.35. The actual requirement of each build is shown in the release workflow's GLIBC check output.

**Ubuntu 24.04 / 24.10 Wayland (GNOME 46–47) screenshot flash / shutter sound fix:**

```bash
bash scripts/deb/reinstall.sh            # deb method (recommended)
bash scripts/deb/reinstall.sh --dry-run  # preview operations
```

See [scripts/ubuntu-wayland-README.md](scripts/ubuntu-wayland-README.md) for details.

**KDE Plasma / Wayland startup crash (`Gdk-Message: Error 71`):**

This is an upstream webkit2gtk/GTK bug on Wayland (see [tauri#10702](https://github.com/tauri-apps/tauri/issues/10702)). Recent builds inject the workaround automatically; on older builds, launch with:

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./Work_Review
```

If that still fails, fall back to X11 as a last resort:

```bash
GDK_BACKEND=x11 ./Work_Review
```

</details>

---

## Extended Capabilities (Beta)

<details>
<summary>Desktop Avatar</summary>

Standalone desktop pet window reflecting idle / working / reading / meeting / music / video states across platforms.

<p align="center">
  <img src="docs/桌宠.png" alt="Desktop Avatar" width="220" />
</p>

</details>

<details>
<summary>Bot Integration (Telegram / Feishu / DingTalk / WeCom)</summary>

Query records and generate daily reports remotely via local API + multi-device registration (`/devices`, `/report`, `/generate`, etc.).

- Feishu / DingTalk / WeCom require one-time sender binding via `/bind <code>` generated in **Settings → Integrations**.
- WeCom prefers the intelligent-bot long connection (Bot ID + Secret, no public URL; one live connection per bot).
- Restricted to personal and own multi-device use only.

</details>

<details>
<summary>Localhost API</summary>

When enabled in settings, exposes a local HTTP API (default `127.0.0.1:47831`) secured with a Bearer Token (auto-generated in `localhost_api_token.txt` inside the data directory).

**Authentication**: All endpoints except `/health` and Feishu callbacks require `Authorization: Bearer <token>` (or `?token=<token>`).

| Method | Path | Description |
|------|------|------|
| GET | `/health` | Health check (no auth) |
| GET | `/v1/device` | Device info |
| GET | `/v1/timeline/{date}` | Timeline (`YYYY-MM-DD`, supports `?limit=&offset=&include_ocr=`; default 500, max 2000; OCR requires `localhost_api_include_ocr: true` in `config.json` and `include_ocr=true`) |
| GET | `/v1/activities/{date}` | Activity list (`?limit=&include_ocr=`; same limits and OCR rule as timeline) |
| GET | `/v1/stats/projects` | Project time (`?date_from=&date_to=`; privacy rules take priority) |
| GET | `/v1/stats/today` | Today's stats |
| GET | `/v1/stats/overview` | Overview stats (`?mode=today\|date\|week\|range`) |
| GET | `/v1/stats/focus` | Focus & context-switch metrics (`?mode=today\|date\|week\|range`) |
| GET | `/v1/stats/daily/{date}` | Stats for a given date |
| GET | `/v1/reports` | Report list (`?limit=`) |
| GET | `/v1/reports/{date}` | Report for a given date (`?locale=`) |
| GET | `/v1/reports/generate` | Generate report (`?date=&locale=&force=true`) |
| POST | `/v1/reports/export-markdown` | Export report as Markdown (body: `{ date, locale }`) |
| GET | `/v1/apps/recent` | Recently used apps |
| GET | `/v1/apps/category-overview` | App category overview |
| GET | `/v1/categories` | App category list |
| GET | `/v1/categories/semantic` | Semantic category list |
| GET | `/v1/hourly-summaries/{date}` | Hourly summary |
| GET | `/v1/hourly-app-breakdown/{date}` | Hourly app breakdown |
| GET | `/v1/period-review` | Weekly / monthly review (`?type=month&key=2026-11&locale=en&force=true`; week keys use `2026-W47`) |
| GET | `/v1/weekly-review` | Weekly review (`?date_from=&date_to=&limit=`) |
| GET | `/v1/storage/stats` | Storage stats |
| POST | `/v1/screenshots/capture` | Capture active screen immediately as JPEG Base64 (respects screenshot privacy switch; never uploads) |

> Capture response fields: `capturedAt`, `width`, `height`, `mimeType`, `imageBase64`, and data-directory-relative `relativePath`.

```bash
curl -H "Authorization: Bearer $(cat ~/work-review/localhost_api_token.txt)" \
  http://127.0.0.1:47831/v1/timeline/2026-05-20
```

</details>

<details>
<summary>MCP Server</summary>

Connects local work records to AI coding tools (Claude Code / Cursor / VS Code Copilot, etc.) over stdio. Raw OCR text and screenshot paths are omitted by default (`mcp_include_ocr: false` in `config.json`) and current privacy rules are enforced.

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

## Development

```bash
npm install
npm run tauri:dev    # Development
npm run tauri:build  # Production build
```

Requires: Node.js 22+ / Rust stable / Tauri 2 CLI · Tech stack: Tauri 2 + Rust + Svelte 5 + SQLite

---

## Community

<div align="center">
<table>
  <tr>
    <td align="center">
      <strong>WeChat Group</strong><br /><br />
      <img src="docs/group/wechat-group.png" alt="WeChat Group" width="220" />
    </td>
    <td align="center">
      <strong>WeChat Official Account</strong><br /><br />
      <img src="docs/group/official-account.png" alt="Official Account" width="220" />
    </td>
  </tr>
</table>
</div>

<p align="center">
  <small>If the group QR code has expired, follow the official account for the latest invite, or join Telegram</small>
</p>

<p align="center">
  <a href="https://t.me/+stYJLlkZbDYwM2Rl"><img src="https://img.shields.io/badge/Telegram-Join-26A5E4?style=flat-square&logo=telegram&logoColor=white" alt="Telegram"></a>
</p>

## Acknowledgements

- Thanks to the [linux.do](https://linux.do/) community for discussion and feedback
- Desktop Avatar BongoCat assets adapted from [ayangweb/BongoCat](https://github.com/ayangweb/BongoCat) (MIT License), see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

## License

[MIT](./LICENSE) © 2026 wm94i

---

## Star History

<a href="https://www.star-history.com/?repos=wm94i%2FWork-Review&type=date&legend=top-left">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&theme=dark&legend=top-left" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&legend=top-left" />
    <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&legend=top-left" width="720" />
  </picture>
</a>
