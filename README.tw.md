<p align="center">
  <img src="src-tauri/icons/icon.png" width="100" alt="Work Review">
</p>

<h1 align="center">Work Review</h1>

<p align="center">
  <strong>本地優先的個人工作回顧工具：自動記錄上下文，幫你復盤與產生日報。</strong>
</p>

<p align="center">
  自動整理你使用過的應用、造訪過的網站、視窗標題與可選截圖，沉澱為可回看、可統計、可追問的本機時間線。<br />
  🔒 僅供個人使用 —— 資料預設儲存在本機 SQLite，AI 與外部服務完全可選且由你自行設定。
</p>

<p align="center">
  <a href="./README.md">English</a> · <a href="./README.zh.md">简体中文</a> · <strong>繁體中文</strong>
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

## 為什麼做 Work Review

面向個人工作復盤，幫你快速回答日常最容易遺忘的問題：

- 今天到底做了什麼？最近幾天主要在推進哪些事？
- 某個任務或專案大概投入了多少時間？
- 當時看過哪個網頁、哪個視窗與具體上下文？
- 下班前如何快速整理出一份有條理的日報？

它的目標不是「監控」，而是幫助你**回憶、整理與復盤**自己的工作過程。

---

## 介面預覽

以下截圖均由執行中的桌面應用基於代表性本機資料擷取：

<p align="center">
  <img src="docs/Introduction_tw/工作流.gif" alt="核心工作流動圖" width="720" />
</p>

<p align="center"><strong>概覽</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/概览.png" alt="概覽" width="720" />
</p>

<p align="center"><strong>時間線</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/时间线.png" alt="時間線" width="720" />
</p>

<p align="center"><strong>日報</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/日报.png" alt="日報" width="720" />
</p>

<p align="center"><strong>工作助手</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/助手.png" alt="工作助手" width="720" />
</p>

<details>
<summary>展開查看更多介面截圖（詳情、小時總結、接入管理、各項設定與關於頁）</summary>

<p align="center"><strong>時間線詳情</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/时间线详情.png" alt="時間線詳情" width="720" />
</p>

<p align="center"><strong>小時總結</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/小时总结.png" alt="小時總結" width="720" />
</p>

<p align="center"><strong>接入管理</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/接入管理.png" alt="接入管理和 MCP Server 設定" width="720" />
</p>

<p align="center"><strong>通用設定</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-通用.png" alt="通用設定" width="720" />
</p>

<p align="center"><strong>外觀設定</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-外观.png" alt="外觀設定" width="720" />
</p>

<p align="center"><strong>AI 模型</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-AI模型.png" alt="AI 模型設定" width="720" />
</p>

<p align="center"><strong>桌面化身</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-桌面化身.png" alt="桌面化身設定" width="720" />
</p>

<p align="center"><strong>隱私設定</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-隐私.png" alt="隱私設定" width="720" />
</p>

<p align="center"><strong>儲存設定</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-存储.png" alt="儲存設定" width="720" />
</p>

<p align="center"><strong>關於</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/关于.png" alt="關於 Work Review" width="720" />
</p>

</details>

---

## 核心功能

### 1. 自動記錄與時間線
- **上下文擷取**：自動記錄前景應用、視窗標題、瀏覽器 URL（Chrome / Edge / Arc / Safari / Firefox / Zen 等）及使用時長，支援可選截圖、多螢幕策略與 OCR。
- **空閒辨識**：結合鍵鼠活動與螢幕變化檢測，減少掛機誤記。
- **時間線回看**：依時間軸檢索、篩選並回看任意時段的視窗、網頁與截圖上下文，碎片活動自動聚合為連續工作 Session。

### 2. 概覽統計與智慧歸類
- **多維度視圖**：支援時長統計、分類篩選、趨勢對比，並可按今日、本週、指定日期、日期範圍查看小時活躍度。
- **常駐網站洞察**：依網域聚合造訪記錄，展示瀏覽器來源、頁面數和時長，支援在卡片內展開全部網站並編輯語義分類（改類自動回填歷史）。
- **專案工時與專注指標**：依應用、視窗標題、網域或路徑規則自動歸集專案工時，提供專注度、上下文切換與打斷統計。
- **智慧分類庫**：內建約 140 個常見網域與 70 個應用規則，結合 AI 自動學習並回溯修正歷史記錄。

### 3. 日報與週期復盤
- **結構化報告**：支援日／週／月週期復盤，支援多段工作時間（排除午休等非工作時段）。
- **靈活編輯與管理**：支援段落級編輯、釘選／隱藏／恢復、自訂提示詞預設，以及閱讀與編輯字型切換。
- **匯出與同步**：支援 Markdown／Obsidian 區塊增量匯出、區間合併匯出、自動匯出，以及在「設定 → 儲存」中執行 CSV / JSON 匯出與本機/遠端備份（應用內備份不包含 `skills/`、`agent_routines.json`、`mcp_clients.json`，遷移時請另行備份）。

### 4. 工作助手與介面體驗
- **本機記錄問答**：基於本機記錄回答「今天做了什麼」「某任務花了多久」等問題，支援基礎模板、AI 增強以及配置模型後顯示動態開場提示。
- **助手擴充**：在「工作助手 → 助手擴充」中管理執行記錄、個人技能（`skills/<name>/SKILL.md`）、唯讀自動任務，以及逐次審批的外部 HTTP MCP 工具連線。
- **個人化介面**：提供「專業清爽（A）」「柔和層次（B）」「緊湊資料（C）」三套介面風格與淺色／深色主題，支援選單列／系統列快捷操作、可選桌面化身（Beta），以及简体中文 / English / 繁體中文 / العربية（RTL）四語介面。

---

## 隱私邊界與 AI 模式

> Work Review 僅面向個人使用，**不適用於**員工監控、團隊考勤、績效考核或隱形追蹤。

- **依應用精細控制**：支援設為「正常 / 脫敏 / 忽略」，脫敏模式自動跳過截圖與 OCR。
- **敏感內容防護**：支援敏感關鍵詞過濾、網域黑名單與嚴格未知網址脫敏；鎖屏自動暫停，也可隨時手動暫停／恢復。
- **本機優先儲存**：工作記錄預設儲存在本機 SQLite；僅在你主動啟用雲端模型、聯網工具、外部 MCP 或遠端儲存／同步時，才將對應內容傳送至你自行設定的服務。

| AI 模式 | 說明 |
|------|------|
| **基礎模板（預設）** | 零配置、無需聯網，直接輸出穩定的結構化統計與日報 |
| **AI 增強（可選）** | 使用你自己的 API Key 或本機模型，讓問答、歸類與復盤總結更自然 |

**支援的提供商**：Ollama（本機）/ LM Studio（本機）/ OpenAI 相容 / DeepSeek / 通義千問 / 智譜 / Kimi / 豆包 / MiniMax / SiliconFlow / Gemini / Claude / OpenRouter / Groq / xAI Grok / Mistral / 自訂介面。

---

## 快速開始

1. 從 [Releases](https://github.com/wm94i/Work-Review/releases/latest) 下載對應平台安裝包
2. 依需求授予系統權限（macOS 需授予螢幕錄製與輔助使用權限；啟用桌寵聯動時一併授予輸入監控）
3. 讓應用程式在背景自然執行一段時間
4. 開啟 **概覽 / 時間線 / 日報** 回顧今天的工作

| 平台 | 安裝包 |
|------|--------|
| macOS (Apple Silicon / Intel) | `.dmg` |
| Windows | `.exe` / 便攜版 `.zip` |
| Linux x86_64 (X11 / Wayland) | `.deb` / `.rpm` / `.AppImage` |
| Linux ARM64 (aarch64) | `.deb` / `.rpm` / `.AppImage` |

<details>
<summary>macOS 權限與升級說明</summary>

- **權限**：截圖需「螢幕與系統音訊錄製（螢幕錄製）」，桌寵聯動需「輔助使用 + 輸入監控」。未授螢幕錄製權限時應用會靜默略過截圖，不反覆彈窗，仍正常統計應用時長。
- **首次提示「已損壞」**：執行 `sudo xattr -rd com.apple.quarantine "/Applications/Work Review.app"`。
- **手動覆蓋安裝**：先從頂部選單列圖示點擊「結束」（或 `⌘Q`）關閉背景程序，再拖入替換（應用內「更新並重啟」會自動處理）。
- **升級後權限失效**：可使用內建權限恢復指引；若仍提示無權限，在「系統設定 › 隱私權與安全性」對應列表中用 **`-`** 移除舊的 **Work Review** 項目後點 **`+`** 重新新增並重啟（詳見 [#143](https://github.com/wm94i/Work-Review/issues/143)）。

</details>

<details>
<summary>Windows 安裝與便攜模式說明</summary>

- **執行依賴**：依賴 Microsoft Edge WebView2 Runtime。
- **Windows 11 智慧型應用程式控制**：目前 Windows 套件未設定商業 Authenticode 簽章，系統可能封鎖啟動。請從官方發布頁下載；受管理裝置請遵循管理員政策（詳見 [#139](https://github.com/wm94i/Work-Review/issues/139)）。
- **便攜模式（`.zip`）**：壓縮包附帶空 `Data` 目錄；當 `Data` 與 EXE 同層存在時，資料庫、設定、截圖與更新設定均儲存在其中（不自動匯入舊資料，遷移需完全退出後手動複製至 `Data`；目錄無法讀寫會明確報錯而不靜默回退）。升級時保留 `Data` 僅替換 EXE 即可（`Data` 可能含 API Key，請勿公開分享）。

</details>

<details>
<summary>Linux 依賴、相容性與排障說明</summary>

**執行時期工具鏈依賴：**

```bash
# Debian / Ubuntu 基礎與 X11
sudo apt install xprintidle tesseract-ocr xdotool x11-utils scrot
# Wayland 視窗追蹤與截圖依桌面選用：gdbus (GNOME) / kdotool (KDE) / swaymsg / hyprctl；grim / gnome-screenshot / spectacle

# Fedora / RHEL / openSUSE
sudo dnf install xprintidle tesseract xdotool xorg-x11-utils gnome-screenshot procps-ng
sudo zypper install xprintidle tesseract-ocr xdotool xorg-x11-tools gnome-screenshot procps
```

**GLIBC 相容性邊界：**

AppImage 並非適用於任意 Linux 發行版的萬用套件。GLIBC 相容性門檻只檢查每個 Linux 發布套件內的主程式 ELF，不代表掃描套件內所有函式庫或外掛程式。目前允許的 GLIBC 版本上限為 2.35。每次建置的實際需求以發布工作流程中的 GLIBC 檢測輸出為準。

**Ubuntu 24.04 / 24.10 Wayland（GNOME 46–47）截圖閃屏/快門聲修復：**

```bash
bash scripts/deb/reinstall.sh            # deb 方案（推薦）
bash scripts/deb/reinstall.sh --dry-run  # 預覽操作
```

詳見 [scripts/ubuntu-wayland-README.md](scripts/ubuntu-wayland-README.md)。

**KDE Plasma / Wayland 啟動崩潰（`Gdk-Message: Error 71`）：**

這是 webkit2gtk/GTK 在 Wayland 下的上游缺陷（見 [tauri#10702](https://github.com/tauri-apps/tauri/issues/10702)）。新版本已預設注入規避參數；舊版本如遇閃退，優先使用以下命令啟動：

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./Work_Review
```

若仍無法啟動，再強制回退到 X11 後端作為最後兜底：

```bash
GDK_BACKEND=x11 ./Work_Review
```

</details>

---

## 擴展能力（Beta）

<details>
<summary>桌面化身</summary>

獨立桌寵視窗，隨目前工作狀態呈現待機 / 辦公 / 閱讀 / 會議 / 音樂 / 影片等回饋，支援多端互動聯動。

<p align="center">
  <img src="docs/桌宠.png" alt="桌面化身" width="220" />
</p>

</details>

<details>
<summary>Bot 聯動（Telegram / 飛書 / 釘釘 / 企業微信）</summary>

透過本機 API 與多裝置註冊，在 Telegram / 飛書 / 釘釘 / 企業微信中遠端查詢記錄與產生日報（支援 `/devices`、`/report`、`/generate` 等命令）。

- 飛書 / 釘釘 / 企業微信需先在「設定 → 接入管理」產生一次性綁定碼，並在對話中傳送 `/bind 綁定碼` 完成授權。
- 企業微信優先使用智慧機器人長連線（Bot ID + Secret，無需公網；同一機器人同時僅允許一條長連線）。
- 僅限個人及本人多裝置使用。

</details>

<details>
<summary>Localhost API</summary>

在設定中手動開啟 Localhost API 後，應用會在本機監聽 HTTP 介面（預設 `127.0.0.1:47831`），使用 Bearer Token 鑑權（自動產生於資料目錄的 `localhost_api_token.txt`）。

**認證方式**：除 `/health` 與飛書回呼外，請求需攜帶 `Authorization: Bearer <token>`（或 Query 參數 `?token=<token>`）。

| 方法 | 路徑 | 說明 |
|------|------|------|
| GET | `/health` | 健康檢查（免鑑權） |
| GET | `/v1/device` | 裝置資訊 |
| GET | `/v1/timeline/{date}` | 時間線（`YYYY-MM-DD`，支援 `?limit=&offset=&include_ocr=`；預設 500、上限 2000，需在 `config.json` 開啟 `localhost_api_include_ocr` 且傳 `include_ocr=true` 才回傳 OCR） |
| GET | `/v1/activities/{date}` | 活動列表（支援 `?limit=&include_ocr=`，上限與 OCR 規則同時間線） |
| GET | `/v1/stats/projects` | 專案工時（`?date_from=&date_to=`，隱私規則優先） |
| GET | `/v1/stats/today` | 今日統計 |
| GET | `/v1/stats/overview` | 綜合統計（`?mode=today\|date\|week\|range`） |
| GET | `/v1/stats/focus` | 專注度與上下文切換/打斷指標（`?mode=today\|date\|week\|range`） |
| GET | `/v1/stats/daily/{date}` | 指定日期統計 |
| GET | `/v1/reports` | 日報列表（`?limit=`） |
| GET | `/v1/reports/{date}` | 指定日期日報（`?locale=`） |
| GET | `/v1/reports/generate` | 產生日報（`?date=&locale=&force=true`） |
| POST | `/v1/reports/export-markdown` | 匯出日報 Markdown（body: `{ date, locale }`） |
| GET | `/v1/apps/recent` | 最近使用的應用 |
| GET | `/v1/apps/category-overview` | 應用分類概覽 |
| GET | `/v1/categories` | 應用分類列表 |
| GET | `/v1/categories/semantic` | 語義分類列表 |
| GET | `/v1/hourly-summaries/{date}` | 每小時彙總 |
| GET | `/v1/hourly-app-breakdown/{date}` | 每小時應用分佈 |
| GET | `/v1/period-review` | 週／月復盤（`?type=month&key=2026-11&locale=zh-TW&force=true`；週 key 如 `2026-W47`） |
| GET | `/v1/weekly-review` | 週報（`?date_from=&date_to=&limit=`） |
| GET | `/v1/storage/stats` | 儲存統計 |
| POST | `/v1/screenshots/capture` | 立即擷取目前活動介面並回傳 JPEG Base64（需已啟用截圖，不繞過隱私開關、不自動上傳） |

> 即時截圖回應包含 `capturedAt`、`width`、`height`、`mimeType`、`imageBase64` 及相對資料目錄的 `relativePath`。

```bash
curl -H "Authorization: Bearer $(cat ~/work-review/localhost_api_token.txt)" \
  http://127.0.0.1:47831/v1/timeline/2026-05-20
```

</details>

<details>
<summary>MCP Server</summary>

透過 stdio 協議將本機工作記錄接入 Claude Code / Cursor / VS Code Copilot 等 AI 編碼工具。預設不回傳 OCR 原文與截圖路徑（需在 `config.json` 明確設定 `mcp_include_ocr: true`），並嚴格執行目前隱私規則。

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

## 本地開發

```bash
npm install
npm run tauri:dev    # 開發模式
npm run tauri:build  # 打包建置
```

要求：Node.js 22+ / Rust stable / Tauri 2 CLI · 技術棧：Tauri 2 + Rust + Svelte 5 + SQLite

---

## 社群交流

<div align="center">
<table>
  <tr>
    <td align="center">
      <strong>微信交流群</strong><br /><br />
      <img src="docs/group/wechat-group.png" alt="微信群" width="220" />
    </td>
    <td align="center">
      <strong>微信公眾號</strong><br /><br />
      <img src="docs/group/official-account.png" alt="公眾號" width="220" />
    </td>
  </tr>
</table>
</div>

<p align="center">
  <small>若群二維碼過期，可關注右側公眾號取得最新入口，或直接加入 Telegram 群</small>
</p>

<p align="center">
  <a href="https://t.me/+stYJLlkZbDYwM2Rl"><img src="https://img.shields.io/badge/Telegram-加入群組-26A5E4?style=flat-square&logo=telegram&logoColor=white" alt="Telegram"></a>
</p>

## 致謝

- 感謝 [linux.do](https://linux.do/) 社區的交流與回饋支持
- 桌面化身 BongoCat 資源改編自 [ayangweb/BongoCat](https://github.com/ayangweb/BongoCat)（MIT License），詳見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

## License

[MIT](./LICENSE) © 2026 wm94i

---

## 歷史星標

<a href="https://www.star-history.com/?repos=wm94i%2FWork-Review&type=date&legend=top-left">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&theme=dark&legend=top-left" />
    <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&legend=top-left" />
    <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=wm94i/Work-Review&type=date&legend=top-left" width="720" />
  </picture>
</a>
