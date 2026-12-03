<p align="center">
  <img src="src-tauri/icons/icon.png" width="100" alt="Work Review">
</p>

<h1 align="center">Work Review</h1>

<p align="center">
  <strong>本地優先的個人工作回顧工具：自動記錄上下文，幫你復盤和產生日報。</strong>
</p>

<p align="center">
  自動整理你使用過的應用、訪問過的網站、窗口標題和可選截圖，把零散工作痕跡變成可回看、可統計、可追問的時間線。
</p>

<p align="center">
  工作記錄預設儲存在本機。啟用雲端模型、聯網工具、外部 MCP 或遠端儲存 / 同步後，相關內容會依設定傳送至對應服務；AI 功能完全可選。
</p>

<p align="center">
  <strong>🔒 僅供個人使用 —— 本機記錄，外部服務由你設定。</strong>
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

## 它解決什麼問題

Work Review 面向個人工作復盤，適合用來回答這些問題：

- 我今天到底做了什麼？
- 這幾天主要在推進什麼？
- 某個任務大概花了多少時間？
- 我當時看過哪個頁面、哪個窗口、哪些上下文？
- 今天的日報怎麼快速整理出來？

它的重點不是「監督」，而是幫助你**回憶、整理和復盤**自己的工作過程。

---

## 核心能力

- **自動記錄工作上下文** — 記錄前台應用、瀏覽器頁面、窗口標題、使用時長、可選截圖和 OCR 文本，減少手動補記
- **統一時間線和統計** — 概覽、時間線、工作助手、日報共用同一份本地記錄，既能看趨勢，也能追到具體上下文
- **本地記錄問答** — 用基礎模板或你配置的模型回答「今天做了什麼」「某個任務花了多久」「最近在推進什麼」等問題
- **日報與週期復盤** — 產生日／週／月報告，支援 Markdown 與 Obsidian 區塊增量匯出及段落管理
- **助手擴充** — 查看執行與審批軌跡、維護個人技能、設定唯讀自動任務，並逐次確認外部 MCP 工具呼叫
- **隱私優先，本地可控** — 數據默認保存在本地 SQLite；AI 可不啟用，模型調用使用你自己的 API Key，不經第三方中轉
- **桌面化身 Beta** — 用桌面化身反饋工作狀態，並逐步擴展到主動提醒和上下文輔助
- **三套介面風格與淺深主題** — 在「專業清爽（A）」「柔和層次（B）」「緊湊資料（C）」之間即時切換，淺色／深色雙主題下呈現清晰區分的配色層次、圓角、陰影與資訊密度
- **多語言界面** — 支援简体中文、English、繁體中文、العربية（阿拉伯文，RTL 佈局）

---

## 界面預覽

以下截圖由本地運行中的桌面應用自動截取，使用對應語言界面和代表性的本地數據，覆蓋主要工作流和配置界面。

### 核心工作流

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

<p align="center"><strong>時間線詳情</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/时间线详情.png" alt="時間線詳情" width="720" />
</p>

<p align="center"><strong>日報</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/日报.png" alt="日報" width="720" />
</p>

<p align="center"><strong>工作助手</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/助手.png" alt="工作助手" width="720" />
</p>

<p align="center"><strong>接入管理</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/接入管理.png" alt="接入管理和 MCP Server 設置" width="720" />
</p>

<details>
<summary>更多截圖：小時總結、設置與關於頁</summary>

<p align="center"><strong>小時總結</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/小时总结.png" alt="小時總結" width="720" />
</p>

<p align="center"><strong>通用設置</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-通用.png" alt="通用設置" width="720" />
</p>

<p align="center"><strong>外觀設置</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-外观.png" alt="外觀設置" width="720" />
</p>

<p align="center"><strong>AI 模型</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-AI模型.png" alt="AI 模型設置" width="720" />
</p>

<p align="center"><strong>桌面化身</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-桌面化身.png" alt="桌面化身設置" width="720" />
</p>

<p align="center"><strong>隱私設置</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-隐私.png" alt="隱私設置" width="720" />
</p>

<p align="center"><strong>存儲設置</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/设置-存储.png" alt="存儲設置" width="720" />
</p>

<p align="center"><strong>關於</strong></p>
<p align="center">
  <img src="docs/Introduction_tw/关于.png" alt="關於 Work Review" width="720" />
</p>

</details>

---

## 隱私與邊界

Work Review 從設計上面向個人使用，不適用於：員工監控 · 團隊考勤 · 績效考核 · 隱形追蹤

你可以按需控制記錄範圍：

- 按應用設置為「正常 / 脫敏 / 忽略」，脫敏模式自動跳過截圖和 OCR
- 敏感關鍵詞自動過濾 · 域名黑名單 · 啟用未知網址脫敏時嚴格保留未知狀態（不以同標題歷史替代）
- 鎖屏自動暫停 · 手動暫停/恢復 · macOS 未授螢幕錄製權限時靜默略過截圖，不再反覆觸發系統彈出視窗
- AI 僅在你主動配置模型後啟用，默認關閉

---

## 功能概覽

### 自動記錄

- 前台應用（含跨平台原生應用圖示）、窗口標題、瀏覽器 URL（支援 Chrome / Edge / Arc / Safari / Firefox / Zen 等主流瀏覽器）、使用時長和分類記錄
- 可選截圖與 OCR，支援多屏策略
- 鍵鼠活動 + 螢幕變化空閒檢測，減少掛機誤記
- 低記憶體常駐運行：歷史快取有界、縮圖按需載入、空閒 OCR 程序定時回收，隱藏主視窗時略過重型 DOM 重繪
- 時間線回看任意時段的頁面、窗口和上下文

### 智慧整理

- 工作助手基於本地記錄問答，支援基礎模板、AI 增強，以及配置模型後顯示動態開場提示
- 概覽頁答案優先：一句話洞察總結、KPI 卡帶較上週同日對比、「今日節奏」主視覺卡（分類構成條 + 按天投入柱狀圖）
- 常駐網站按網域聚合，支援依相對時長縮放的比例進度條與語義分類著色，展示瀏覽器來源、頁面數和時長，支援在卡片內展開全部網站並編輯語義分類（展開態支援搜尋與未分類篩選）
- 支援時長統計、分類篩選、趨勢對比、自然語言時間範圍，並可按今日、本週、指定日期、日期範圍查看小時活躍度
- 依應用程式、視窗標題、網域與路徑規則歸集專案工時，並提供專注、上下文切換與打斷指標
- 碎片活動聚合為連續工作 Session
- 內建分類知識庫（約 140 個域名 + 70 個應用）+ AI 自動學習歸類，並回溯修正歷史

### 日報與復盤

- 結構化日報，含 TL;DR 洞察條、參照系 KPI、資料對照面板
- 支援日／週／月週期復盤、Markdown／Obsidian 區塊增量匯出，以及可選日報閱讀與編輯字型
- 匯出下拉選單（Markdown / 區間合併匯出 / 複製全文）+ 生成設定抽屜（預設 / 系統提示覆蓋 / 段落管理）
- 生成中骨架屏 + 昨日日報醒目橫幅
- 歷史回看、自動匯出、段落級釘選/隱藏/恢復，AI 編排順序可快取復用
- AI 增強下的附加提示詞和自定義模型
- 網站語義分類：修改域名分類後自動回填歷史
- 多段工作時間：如上午 + 下午，休息時間不計入

### 助手擴充

在「工作助手 → 助手擴充」管理：

- **執行記錄**：查看狀態、工具審批、資料邊界與上下文壓縮事件；輸入與錯誤摘要會清除常見憑證
- **個人技能**：建立或編輯本機 `skills/<name>/SKILL.md`，於工作復盤模式按需載入重用步驟
- **自動任務**：支援每日、間隔或手動觸發，需要應用程式持續執行；唯讀執行，預設使用本機統計或本機模型，雲端模型需針對單一任務明確啟用
- **工具連線（MCP）**：連接 HTTP MCP 服務，每次工具呼叫均需確認；公網使用 HTTPS，回環端點需明確允許，一般聊天、Bot 與背景任務不使用

在「設定 → 儲存」可匯出 CSV / JSON、備份與還原。升級前請備份完整資料目錄；1.2.0 自動遷移資料庫至 Schema 4。應用程式內備份不包含個人技能、自動任務與 MCP 設定，請另行安全備份 `skills/`、`agent_routines.json`、`mcp_clients.json`；還原會保留目標機器上的這些檔案。

### 介面、系統列與更新體驗

- **三套介面風格**：**專業清爽（A）**（平直零陰影效率工具感）、**柔和層次（B）**（大圓角、柔和光暈與懸浮層次）、**緊湊資料（C）**（窄側欄與全頁高密度緊湊排版），均支援淺色／深色／跟隨系統主題與可選自訂背景圖
- **連續捲動設定頁**：左側分組導覽跟隨定位，向下捲動且存在未儲存改動時底部浮現毛玻璃儲存／放棄列，支援 `⌘S`／`Ctrl+S` 快捷儲存
- **選單列／系統列快捷操作**：頂部唯讀顯示錄製狀態與今日時長，錄製／暫停雙態圖示與懸停提示自動同步；支援直達時間線／今日日報／設定、定時暫停（15／30／60 分鐘，到點自動恢復）與一鍵切換截圖開關
- **非侵入式靜默更新**：啟動後靜默檢查更新，發現新版本時點亮側欄角標並彈出可操作輕提示；更新彈窗支援版本對比、下載進度、失敗重試、直接重啟、可選預發布通道與失效代理直連兜底

---

## AI 模式

Work Review 的核心始終是**本地記錄**。AI 的作用是讓記錄更容易閱讀和復盤，而不是使用前提。

| 模式 | 說明 |
|------|------|
| **基礎模板** | 零配置，輸出穩定的結構化結果 |
| **AI 增強** | 調用你自行配置的模型服務，讓問答和總結更自然 |

支持的提供商：Ollama (本地) / LM Studio (本地) / OpenAI 兼容 / DeepSeek / 通義千問 / 智譜 / Kimi / 豆包 / MiniMax / SiliconFlow / Gemini / Claude / OpenRouter / Groq / xAI Grok / Mistral / 自訂介面

---

## 快速開始

1. 從 [Releases](https://github.com/wm94i/Work-Review/releases/latest) 下載對應平台安裝包
2. macOS 需授予螢幕錄製、輔助使用權限（啟用桌寵聯動時一併授予輸入監控）
3. 保持後台運行一段時間
4. 回到概覽 / 時間線 / 日報查看當天記錄

| 平台 | 安裝包 |
|------|--------|
| macOS (Apple Silicon / Intel) | `.dmg` |
| Windows | `.exe` / 便攜版 `.zip` |
| Linux x86_64 (X11 / Wayland) | `.deb` / `.rpm` / `.AppImage` |
| Linux ARM64 (aarch64) | `.deb` / `.rpm` / `.AppImage` |

**macOS：** 截圖需「螢幕與系統音訊錄製（螢幕錄製）」權限，桌寵聯動需「輔助使用 + 輸入監控」。未授予螢幕錄製權限時應用會靜默略過截圖，不再反覆觸發系統彈出視窗，同時繼續正常記錄應用使用時長。首次提示「已損壞」時：`sudo xattr -rd com.apple.quarantine "/Applications/Work Review.app"`。手動下載 `.dmg` 拖入替換前，請先從頂部選單列圖示點擊「結束」（或按 `⌘Q`）徹底關閉背景常駐程序（關閉主視窗預設會隱藏到系統列；應用程式內「更新並重啟」則會自動替換）。`v1.2.2` 起內建三項權限恢復指引（涵蓋螢幕錄製、輔助使用與輸入監控，升級後自動清理一次舊 ad-hoc TCC 殘留、返回焦點自動刷新並支援一鍵重啟）；升級後若仍持續提示無權限（即使開關仍顯示開啟），請前往「系統設定 › 隱私權與安全性 › 螢幕與系統音訊錄製（螢幕錄製）/ 輔助使用」（若有開啟桌寵聯動，請一併檢查「輸入監控」），選取所有舊的 **Work Review** 項目並點擊下方 **`-`** 號移除，再點擊 **`+`** 或拖入 `/Applications/Work Review.app` 重新勾選並重新啟動應用即可恢復（原因見 [#143](https://github.com/wm94i/Work-Review/issues/143)）。

**Windows：** 依賴 Microsoft Edge WebView2 Runtime。

**Windows 便攜模式（`v1.1.4-rc.2` 起提供，#182）：**
- 便攜 ZIP 包含空 `Data` 目錄。EXE 同級存在 `Data` 時，資料庫、設定、截圖及更新設定固定存放於其中，優先於本機自訂目錄，不新增設定開關；沒有該目錄時沿用原有行為。
- 不自動匯入舊資料。既有使用者請先備份、完全退出程式，再將完整資料目錄複製至 `Data`；移動時一起攜帶 EXE 和 `Data`。目錄無法讀寫時會明確報錯，不會默默回退。
- 更新請下載便攜 ZIP，退出後替換 EXE 並保留原 `Data`，不要執行安裝版更新程式。便攜模式不能切換至外部資料目錄；退出並備份、移走 `Data` 後可恢復本機原有目錄。
- WebView2 快取、自動啟動註冊及使用者選擇的外部匯出路徑仍由系統管理；`Data` 可能含 API Key，請勿公開分享。

**[v1.2.2 正式版](https://github.com/wm94i/Work-Review/releases/tag/v1.2.2) 提供 Windows 安裝包與便攜 ZIP，包含三套介面風格視覺重構、原色精修圖示與系統列快捷操作、常駐網站比例排行最佳化、常駐記憶體最佳化、跨平台原生圖示與瀏覽器網址隱私修復、新版靜默更新與 macOS 權限恢復指引；詳見 [繁體中文發布說明](./docs/release-notes/v1.2.2-tw.md) 或[完整變更記錄](./CHANGELOG.md#122---2026-12-03)。**

> **Windows 11 智慧型應用程式控制**：目前 Windows 套件未設定商業 Authenticode 簽章，系統可能封鎖啟動。請從官方發布頁下載；受管理裝置請遵循管理員政策。詳見 [#139](https://github.com/wm94i/Work-Review/issues/139)。

**Linux：** 截圖和窗口追蹤依賴當前會話類型與工具鏈。<details><summary>依賴說明</summary>

```bash
# 基礎
sudo apt install xprintidle tesseract-ocr
# X11
sudo apt install xdotool x11-utils scrot
# Wayland: gdbus (GNOME) / kdotool (KDE) / swaymsg (Sway) / hyprctl (Hyprland)
# 截圖: grim / gnome-screenshot / spectacle

# RPM-based distributions
sudo dnf install xprintidle tesseract xdotool xorg-x11-utils gnome-screenshot procps-ng
sudo zypper install xprintidle tesseract-ocr xdotool xorg-x11-tools gnome-screenshot procps
```

</details>

AppImage 並非適用於任意 Linux 發行版的萬用套件。GLIBC 相容性門檻只檢查每個 Linux 發布套件內的主程式 ELF，不代表掃描套件內所有函式庫或外掛程式。目前允許的 GLIBC 版本上限為 2.35。每次建置的實際需求以發布工作流程中的 GLIBC 檢測輸出為準。

Ubuntu 24.04 / 24.10 Wayland (GNOME 46–47) 用戶如遇截圖閃屏/快門聲問題，可使用一鍵安裝腳本自動修復：

```bash
bash scripts/deb/reinstall.sh      # deb 方案（推薦）
bash scripts/deb/reinstall.sh --dry-run  # 預覽操作
```

詳見 [scripts/ubuntu-wayland-README.md](scripts/ubuntu-wayland-README.md)。

**KDE Plasma / Wayland 啟動崩潰（Fedora、Arch、openSUSE 等）：** 若應用啟動後立即退出並報 `Gdk-Message: Error 71 (Protocol error) dispatching to Wayland display.`，這是 webkit2gtk/GTK 在 Wayland 下的上游缺陷（見 [tauri#10702](https://github.com/tauri-apps/tauri/issues/10702)），在 KDE Plasma + NVIDIA 上最常見。新版本已在啟動時自動注入 `WEBKIT_DISABLE_DMABUF_RENDERER=1`。舊版本若仍崩潰，優先手動用同一個 workaround 啟動：

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 ./Work_Review
```

如果仍無法啟動，再強制走 X11 後端作為最後兜底。部分 Wayland 桌面下 X11 兜底可能會出現渲染異常：

```bash
GDK_BACKEND=x11 ./Work_Review
```

---

## 擴展能力（Beta）

<details>
<summary>桌面化身</summary>

用獨立桌寵窗口反饋待機/辦公/閱讀/會議/音樂/視頻等狀態。

<img src="docs/桌宠.png" alt="桌面化身" width="220" />

當前仍在持續完善中，會繼續改進交互聯動、狀態表達和預設細節。

</details>

<details>
<summary>Bot 聯動（Telegram / 飛書 / 釘釘 / 企業微信）</summary>

通過本地 API + 多設備註冊，從 Telegram / 飛書 / 釘釘 / 企業微信遠端查詢記錄與生成日報。支持命令：`/devices`、`/report`、`/generate` 等。企業微信優先使用智能機器人長連線（Bot ID + Secret，無需公網）；同一機器人同時只能保持一條長連線。僅限個人和本人多設備聯動使用。

</details>

<details>
<summary>Localhost API</summary>

開啟 Localhost API 後，應用會在本地開放 HTTP API（預設 `127.0.0.1:47831`），鑑權方式為 Bearer Token（首次啟動自動產生，儲存在資料目錄的 `localhost_api_token.txt`）。

### 認證

所有請求（`/health` 與飛書回呼除外）需攜帶 Token：

```
Authorization: Bearer <token>
```

或透過 Query 參數：`?token=<token>`

### 接口列表

| 方法 | 路徑 | 說明 |
|------|------|------|
| GET | `/health` | 健康檢查（免鑑權） |
| GET | `/v1/device` | 設備資訊 |
| GET | `/v1/timeline/{date}` | 時間線（`date` 格式 `YYYY-MM-DD`，支援 `?limit=&offset=&include_ocr=`；預設 500 筆、上限 2000 筆；需在 config.json 開啟 `localhost_api_include_ocr` 且請求帶 `include_ocr=true` 才回傳 OCR 文字） |
| GET | `/v1/activities/{date}` | 活動列表（支援 `?limit=&include_ocr=`；筆數上限與 OCR 規則同時間線） |
| GET | `/v1/stats/projects` | 專案工時（`?date_from=&date_to=`，隱私規則優先） |
| GET | `/v1/stats/today` | 今日統計 |
| GET | `/v1/stats/overview` | 綜合統計（`?mode=today|date|week|range`） |
| GET | `/v1/stats/focus` | 專注度與上下文切換/打斷指標（`?mode=today|date|week|range`） |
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
| POST | `/v1/screenshots/capture` | 立即擷取目前活動介面並回傳 JPEG Base64（需已啟用截圖） |

截圖回應包含 `capturedAt`、`width`、`height`、`mimeType`、`imageBase64` 和相對於資料目錄的 `relativePath`。此介面會略過定時截圖間隔，但不會略過截圖隱私開關，也不會自動上傳圖像。

### 範例

```bash
# 取得今日時間線
curl -H "Authorization: Bearer $(cat ~/work-review/localhost_api_token.txt)" \
  http://127.0.0.1:47831/v1/timeline/2026-05-20

# 產生日報
curl -H "Authorization: Bearer $(cat ~/work-review/localhost_api_token.txt)" \
  "http://127.0.0.1:47831/v1/reports/generate?date=2026-05-20"
```

</details>

<details>
<summary>MCP Server</summary>

通過 stdio 協議將工作記錄接入 AI 編碼工具（Claude Code / Cursor / VS Code Copilot 等）。MCP 預設不回傳 OCR 原文與截圖路徑（需在 `config.json` 中明確設定 `mcp_include_ocr: true`）並依目前隱私規則去識別化；飛書 / 釘釘 / 企業微信 Bot 需先在「設定 → 接入管理」產生一次性綁定碼並在對話中傳送 `/bind 綁定碼` 完成授權。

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

## 開發

```bash
npm install
npm run tauri:dev    # 開發
npm run tauri:build  # 構建
```

要求：Node.js 22+ / Rust stable / Tauri 2 CLI · 技術棧：Tauri 2 + Rust + Svelte 5 + SQLite

---

## 社群交流

<p align="center"><strong>微信群</strong></p>

<p align="center">
  <img src="docs/group/wechat-group.png" alt="微信群" width="220" />
</p>

<p align="center"><small>如果二維碼失效，關注下方公眾號獲取最新進群方式，或者進 TG 群吐槽</small></p>

---

<p align="center"><strong>公眾號</strong></p>

<p align="center">
  <img src="docs/group/official-account.png" alt="公眾號" width="220" />
</p>

---

<p align="center">
  <a href="https://t.me/+stYJLlkZbDYwM2Rl"><img src="https://img.shields.io/badge/Telegram-加入群組-26A5E4?style=flat-square&logo=telegram&logoColor=white" alt="Telegram"></a>
</p>

## 致謝

- 感謝 [linux.do](https://linux.do/) 社區的交流與討論支持
- 桌面化身 BongoCat 資源改編自 [ayangweb/BongoCat](https://github.com/ayangweb/BongoCat) (MIT License)，詳見 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)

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
