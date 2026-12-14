# Desktop Utils

[简体中文](#简体中文) · [English](#english)

---

## 简体中文

Desktop Utils 是一个常驻菜单栏的桌面小工具，提供八项功能：

- **系统信息** — 当前运行环境概览。
- **定时关机** — 关闭 / 单次 / 每天 / 仅工作日。
- **节假日管理** — 从 Excel 导入放假与调休安排，供「仅工作日」模式使用。
- **托盘与设置** — 关窗即隐藏，自启动、更新、语言、字号、演练模式。
- **软件更新** — 检查 GitHub Releases，比较版本并下载资产。
- **小说阅读器** — 离线 TXT 书库，分页阅读并记忆进度。
- **关机审计日志** — 隐藏记录，仅 `F12` 可打开。
- **中英双语** — 简体中文 / English / 跟随系统。

当前实现是 **Rust + egui/eframe**：编译产物为单个可执行文件，全部状态存进一个 SQLite 数据库。
本仓库就是 Desktop Utils 本身；它最早是 **Java 17 + Swing** 实现，完整源码保留在 git 历史中
（最后一次 Java 版本为 tag `1.0.5`），当前工作区是同一项目的 Rust 重写，版本号沿用 `1.0.5`。

主要验证平台为 **macOS 11+**。Windows / Linux 的关机命令与自启动分支保留了实现，但未编译验证。

## 功能

### 1. 系统信息

显示系统名称与版本、CPU 架构、当前用户、程序版本、数据目录，以及本机将执行的关机命令；
页面底部还有 SQLite / Rust / 托盘三枚状态标签。

### 2. 定时关机

| 模式 | 行为 |
| --- | --- |
| `Off` | 不自动关机 |
| `Once` | 在指定的日期和时间关机一次 |
| `Daily` | 每天在指定时间关机 |
| `Workday` | 只在工作日（非放假日）的指定时间关机 |

- 保存后由后台线程每秒 tick，到点执行系统关机；也可以随时「取消」回到 `Off`。
- 状态卡会显示是否已布置、下次触发时间、上次触发时间。
- **演练模式默认开启**：到点只写审计日志（`shutdown_dry_run`），不真的关机。
  确认配置无误后，在「定时关机」或「设置」页关掉演练开关才会真正执行。
- **90 秒宽限窗口**：只在触发时刻之后 90 秒内允许关机，避免程序晚启动后突然关机。
- **同一天只触发一次**：用 `last_fired_date` 兜底，防止重复执行。
- **错过的一次性任务自动取消**：若触发时间已过 90 秒，任务会回到 `Off` 并记一条 `once_missed`
  审计，避免下次开机就被关掉。

关机命令按平台分派：

- **macOS**：`osascript -e 'tell app "System Events" to shut down'`，失败回退 `shutdown -h now`。
- **Windows**：`shutdown /s /f /t 0`。
- **Linux**：`shutdown -h now`，失败回退 `systemctl poweroff`。

### 3. 节假日管理

- 从 `.xlsx` / `.xls` 的第一个工作表第一列导入日期：日期型单元格、Excel 序列号、
  `2026/1/1`、`2026年1月1日` 等文本都能识别。
- 导入时可勾选「作为调休上班日」，日期会以 `workday` 类型存库；默认是 `holiday`（放假日）。
- 列表按序号、日期、星期、类型展示，可单条删除。
- 「仅工作日」模式按日期类型判断：`workday` 即使落在周末也关机，`holiday` 即使在工作日也跳过。
- 缺少当年放假安排时会提醒重新导入；12 月 25 日之后若次年数据仍缺失也会提醒，每年只提醒一次。

### 4. 托盘与设置

- 关闭主窗口只是隐藏到菜单栏，不退出。
- 托盘菜单：**显示主窗口 / 小说阅读器 / 退出**；双击托盘图标也能显示主窗口。
- **开机自启**：macOS 写入 `~/Library/LaunchAgents/com.changcun.desktop_utils.plist`，
  每次启用都会重写，确保指向当前可执行文件。
- 设置页可调整：开机自启、启动时自动检查更新、更新源（`owner/repo`）、
  界面语言（跟随系统 / 简体中文 / English）、界面字号（12–18）、演练模式。
- 修改后点「保存」生效；语言切换会立即刷新界面文案。

### 5. 软件更新

- 「关于」页显示当前版本和「检查更新」按钮；启动时也会自动检查（可在设置中关闭）。
- 读取 GitHub Releases 最新版本，与 `CARGO_PKG_VERSION` 比较；有新版时展示版本号、发布说明、
  资产文件名与大小，并可点击下载。
- 下载保存到 `~/.desktop_utils/updates/<文件名>`，界面会显示保存路径；不会自动替换安装。
- 更新源默认 `Carnation-queen/desktop_utils`，可在设置页改成任意 `owner/repo`。
- 发布更新时，打一个 `v1.0.x` 形式的 tag，并把安装包作为 Release 资产上传即可。

### 6. 小说阅读器

- 在主窗口按 **Ctrl+Alt+Shift+F12** 打开独立的阅读器窗口，再次按下可隐藏。
- **书库**：一次可导入多个 `.txt`，自动识别 UTF-8 / UTF-16（含 BOM） / GB18030 / GBK / Big5，
  乱码时会在常见中文编码里挑损坏最少的一种；书名优先取正文前 30 行中的合适标题，否则用文件名。
- 书库显示书名、原始编码、字数、阅读进度和最近阅读时间，支持打开 / 重命名 / 删除。
- **阅读**：按固定字符数分页（`ReaderState.page_chars`，默认 800），支持上一页 / 下一页按钮，
  键盘 `Space` / `PageDown` / `→` 下一页，`PageUp` / `←` 上一页；`A−` / `A＋` 调整正文字号。
- **章节目录**：自动识别 `第X章/节/回/卷/篇`、`楔子`、`序章`、`引子`、`番外`、`后记` 等标题，
  生成可点击目录；导入时一次性算好章节标题与字符偏移。
- **进度记忆**：翻页、拖动进度条、关闭窗口时都会按字符偏移保存进度，重新打开精确回到原位置，
  换字号或编码也不会错位。
- `Esc` 关闭阅读器（输入框未聚焦时）并保存进度。

### 7. 关机审计日志

- **隐藏入口**：在主窗口按 `F12` 打开独立日志窗口，再按 `F12` 或 `Esc` 关闭；没有菜单或按钮入口。
- 日志写入 SQLite 的 `audit_log` 表，保留最近 30 天（每小时清理一次），每条记录含毫秒时间戳、
  级别、事件与详情。
- 记录的事件包括：程序启动 / 退出、调度器启动、配置保存 / 取消、真正执行关机、演练触发、
  关机失败、错过的一次性任务、节假日导入、小说导入、检查更新、下载更新。
- 窗口内提供「刷新」和「清空日志」。

### 8. 界面语言

- 三档：跟随系统 / 简体中文 / English。默认跟随系统（中文系统显示中文，其它显示英文）。
- 在「设置」页切换后点「保存」，界面文案立即刷新，无需重启。
- 文案存于 `i18n` 表；中文与英文 key 的一致性由单元测试保证。

## 界面

- 侧边栏导航 + 卡片式页面；浅色 / 深色两套色板跟随系统外观（`src/theme.rs`）。
- 中文字形从系统字体（PingFang、Hiragino Sans GB、STHeiti、Songti…）里选一个挂成兜底字体，
  不依赖打包字体文件；找不到可用字体时启动会打印警告。
- 所有页面都可以无头渲染成 PNG，用于检查对齐与对比度（见「开发」）。

## 从 Java 迁移到 Rust

Desktop Utils 的 Java 版（Java 17 + Swing + FlatLaf）完整保留在 git 历史中，最后一个版本是 tag `1.0.5`。
工作区的 Rust 版是同一项目的重写，不是另一个项目，也不是 fork。

| Java 版 | Rust 版 |
| --- | --- |
| `src/main/java/changcun/desktop_utils/**`（Swing） | `src/**`（egui / eframe） |
| `pom.xml`、Maven Shade | `Cargo.toml`、Cargo |
| `version.properties`、`pom.xml` 版本 | `Cargo.toml` 的 `version` / `CARGO_PKG_VERSION` |
| `config.properties` | `shutdown_config` 表 |
| `holidays.properties` | `holidays` 表 + `meta` 里的提醒标记 |
| `app.properties` | `app_settings` 表 |
| `novels/library.json` + `books/*.txt` | `novels` + `novel_chapters` 表（正文入库） |
| `logs/shutdown.log`（SLF4J + Logback） | `audit_log` 表（自写审计） |
| `i18n/messages*.properties` | `i18n` 表 |
| `AutoStartManager`（三平台） | `service/autostart.rs` |
| `HolidayStore`（Apache POI） | `service/holiday.rs`（calamine） |
| `UpdateChecker`（Gson） | `service/update.rs`（serde_json + ureq） |
| `ShutdownScheduler` | `service/scheduler.rs`（每秒线程 + 纯函数判断） |
| JUnit 5 | Rust `#[test]` |
| jpackage / Launch4j | `cargo build --release` + `.app` 打包 + `codesign` |

Rust 版相对 Java 版有意做了这些改变：

1. **演练模式默认开启**，避免首次运行就真关机。
2. **90 秒宽限窗口**，程序晚启动不会补触发关机。
3. **同一天只触发一次**，并用 `last_fired_date` 兜底。
4. **错过的一次性任务自动取消**并写审计。
5. **节假日区分放假日与调休上班日**，周末调休也能按工作日处理。
6. **阅读进度按字符偏移保存**，章节偏移预计算，换字号/编码不会错位。
7. **不再散落配置文件**：运行状态集中在一个 SQLite 库，旧 Java 数据文件不会自动导入，
   首次启动是一个全新的库（旧文件保持原样，不会被修改）。

### 版本历史（Java 实现）

- **v1.0.1**（2026-08-20）：跨平台自启动、调度器与托盘改进。
- **1.0.2**（2026-08-23）：补充单元测试，修正 Manifest 与源码编码。
- **1.0.3**（2026-09-03）：小说阅读器（书库、分页、进度保存）。
- **1.0.4**（2026-09-07）：关机审计日志（`F12` 隐藏窗口）。
- **1.0.5**（2026-09-08）：中英双语与界面语言切换优化。
- 之后：Rust 重写（当前工作区，版本号沿用 `1.0.5`）。

## 数据存储

所有内容都在 `~/.desktop_utils/desktop_utils.db`（SQLite，WAL 模式）。
可用环境变量 `DESKTOP_UTILS_HOME` 覆盖数据目录（测试或便携使用）。

| 表 | 内容 |
| --- | --- |
| `meta` | schema 版本、节假日提醒标记等零散状态 |
| `app_settings` | 自启动、自动检查更新、更新源、语言、字号、演练模式 |
| `shutdown_config` | 关机模式、一次性时刻、每天时间、上次触发日期 |
| `holidays` | 日期 + `kind`（`holiday` 放假日 / `workday` 调休上班日） |
| `audit_log` | 毫秒时间戳、级别、事件、详情，保留 30 天 |
| `novels` | 小说元信息、正文（统一 UTF-8）、原始编码、字数、阅读进度 |
| `novel_chapters` | 章节标题与字符偏移 |
| `i18n` | 中英文案 |

数据库之外只有两处文件：更新下载保存在 `~/.desktop_utils/updates/`，
开机自启的 LaunchAgent 在 `~/Library/LaunchAgents/`。

**备份**：退出程序后复制 `desktop_utils.db`；如果存在 `desktop_utils.db-wal` / `desktop_utils.db-shm`，
一并复制。删除数据库会回到全新状态。

## 快捷键

| 快捷键 | 作用 |
| --- | --- |
| `F12` | 打开 / 关闭关机审计日志窗口（主窗口内） |
| `Ctrl+Alt+Shift+F12` | 打开 / 隐藏小说阅读器（主窗口内） |
| `Esc` | 关闭日志窗口；关闭阅读器并保存进度 |
| `Space` / `PageDown` / `→` | 阅读器下一页 |
| `PageUp` / `←` | 阅读器上一页 |

## 快速开始

环境要求：

- macOS 11+（其它平台的分支未验证）
- Rust 1.85+（使用 edition 2024）

```bash
cargo build --release
./target/release/desktop_utils
```

只检查配置、不弹窗口也不触发关机：

```bash
./target/release/desktop_utils --check
```

`--check` 会初始化数据库并打印当前状态（数据库路径、版本、schema、模式、演练开关、语言、
节假日 / 小说 / 审计条数、下次关机时间、将要执行的关机命令），然后直接退出。
它不启动窗口、托盘和调度线程，也不写审计表。

> ⚠️ 首次运行演练模式为开启状态。确认定时、节假日和宽限行为符合预期后，再关闭演练开关。

## 打包为 `.app`

```bash
cargo build --release
mkdir -p dist/DesktopUtils.app/Contents/MacOS
cp target/release/desktop_utils dist/DesktopUtils.app/Contents/MacOS/
cp packaging/Info.plist dist/DesktopUtils.app/Contents/
codesign --force --deep --sign - dist/DesktopUtils.app   # ad-hoc 签名
open dist/DesktopUtils.app
```

`Info.plist` 中设置了 `LSUIElement`，启动后只出现在菜单栏，不占 Dock。

## 开发

```bash
cargo test                 # 37 个逻辑层测试，不需要 GUI
cargo clippy -- -D warnings
```

测试覆盖：调度判断（宽限窗口、调休、单次错过）、xlsx 日期解析与导入、编码识别、
章节偏移回指原文、分页不切坏多字节、设置与关机配置往返、审计写入顺序与毫秒时间戳、
i18n key 完整性、建表与 i18n 落库、数据库可重开。

无头渲染页面截图（`egui_kittest`，不打开真实窗口）：

```bash
DU_SHOTS=/tmp/du_shots cargo test render_all_tabs -- --nocapture
```

会输出五个主页面 × 浅/深两套主题，以及小说书库、阅读器、审计日志窗口的 PNG。

### 目录结构

```
src/
├── main.rs                 # 入口：解析 --check、初始化 DB、启动 eframe
├── app.rs                  # 应用状态、热键、托盘事件、标签页调度
├── db.rs                   # SQLite 打开 / 迁移 / 单行表默认值
├── model.rs                # 领域模型 + 版本比较
├── i18n.rs                 # 文案表（写入 i18n 表）、Messages::tr
├── theme.rs                # 浅色 / 深色色板
├── fonts.rs                # 系统中文兜底字体
├── icon.rs                 # 程序化生成的电源图标（无图片资源）
├── tray.rs                 # 菜单栏图标 + 事件转发线程
├── ui_shots.rs             # 无头截图（仅测试 + DU_SHOTS 时运行）
├── service/
│   ├── scheduler.rs        # 纯函数 decide_fire / next_run + 每秒线程
│   ├── shutdown.rs         # 平台关机命令 + 回退
│   ├── holiday.rs          # xlsx 导入、日期解析、提醒
│   ├── novel.rs            # 编码识别、章节切分、分页、CRUD
│   ├── audit.rs            # 审计写入 / 查询 / 清理
│   ├── autostart.rs        # LaunchAgent / Run 注册表 / .desktop
│   ├── update.rs           # GitHub Releases
│   └── settings.rs         # 设置与关机配置读写
└── ui/
    ├── main_window.rs      # 五个标签页
    ├── novel_window.rs     # 阅读器独立视口
    └── log_window.rs       # 隐藏的审计日志视口
```

## 验证状态

- ✅ `cargo build --release`、`cargo test`（37 个用例）、`cargo clippy -- -D warnings` 均通过。
- ✅ `--check`：真实建库（8 张表）、写入 i18n 文案、打印状态；不启动窗口 / 托盘 / 调度线程，不写审计。
- ✅ `egui_kittest` 无头渲染出全部页面截图（五个标签页 × 浅/深，加书库、阅读器、审计日志）。
- ⚠️ 真实 GUI 只做过存活冒烟（托盘初始化、调度线程、审计写入）；窗口观感、菜单栏图标、
  `osascript` 真机关机、LaunchAgent 生效未逐一验证。
- ⚠️ 非 macOS 的关机 / 自启动分支未编译验证。

## 已知限制

- GUI 使用 egui（立即模式）：单二进制、包体小，但不是原生控件外观。
  若要与系统原生菜单、工具栏完全一致，需要换 iced 或 objc2 + AppKit。
- 阅读器按固定字符数分页（默认 800），不随窗口宽度重排。
- 更新下载后只保存文件并显示路径，不自动替换安装。
- 非 macOS 的关机 / 自启动分支代码保留，但未编译验证。
- Java 版的旧数据文件不会自动导入 SQLite。

## 许可证

[MIT](LICENSE)

---

<a id="english"></a>

## English

Desktop Utils is a tray-resident desktop utility with eight core features:

- **System Info** — a snapshot of the current runtime environment.
- **Scheduled Shutdown** — off / once / daily / workday-only.
- **Holiday Management** — import Excel holiday and make-up workday data for Workday mode.
- **Tray & Settings** — close-to-tray, auto-start, updates, language, font size, dry-run.
- **Software Update** — check GitHub Releases, compare versions, download an asset.
- **Novel Reader** — an offline TXT library with paginated reading and progress memory.
- **Shutdown Audit Log** — a hidden record, reachable only via `F12`.
- **Bilingual UI** — Simplified Chinese / English / follow system.

The current implementation is **Rust + egui/eframe**: a single executable with all state in one
SQLite database. This repository *is* Desktop Utils. It started as a **Java 17 + Swing** application
(the full sources remain in git history; the last Java release is tag `1.0.5`), and the working tree
is a Rust rewrite of the same project, keeping version `1.0.5`.

The primary verified platform is **macOS 11+**. Windows / Linux shutdown and auto-start branches are
implemented but have not been compiled or tested.

## Features

### 1. System Info

Shows the OS name and version, CPU architecture, current user, app version, data directory, and the
shutdown command this machine will run. Three status pills at the bottom indicate SQLite / Rust / tray.

### 2. Scheduled Shutdown

| Mode | Behavior |
| --- | --- |
| `Off` | No automatic shutdown |
| `Once` | Shut down once at a specific date and time |
| `Daily` | Shut down every day at a specific time |
| `Workday` | Shut down at a specific time only on workdays (non-holidays) |

- A background thread ticks once per second and performs the shutdown when due; you can cancel at
  any time to return to `Off`.
- The status card shows whether a schedule is armed, the next run, and the last run.
- **Dry-run is enabled by default**: when due, the app only writes an audit entry (`shutdown_dry_run`)
  instead of shutting down. Turn it off on the Schedule or Settings page once you trust the setup.
- **90-second grace window**: shutdown is only allowed within 90 seconds after the trigger time, so a
  late start does not shut the machine down unexpectedly.
- **At most one fire per day**, guarded by `last_fired_date`.
- **Missed one-shot tasks are auto-cancelled**: if the trigger is more than 90 seconds in the past,
  the task returns to `Off` and an `once_missed` audit entry is written, so the next boot is not
  immediately followed by a shutdown.

Platform-specific commands:

- **macOS**: `osascript -e 'tell app "System Events" to shut down'`, falling back to `shutdown -h now`.
- **Windows**: `shutdown /s /f /t 0`.
- **Linux**: `shutdown -h now`, falling back to `systemctl poweroff`.

### 3. Holiday Management

- Imports dates from the first column of the first sheet of an `.xlsx` / `.xls` file. Typed date cells,
  Excel serial numbers, and text such as `2026/1/1` or `2026年1月1日` are all parsed.
- An import checkbox marks the dates as **make-up workdays** (`workday`); the default kind is
  `holiday` (day off).
- The table lists index, date, weekday, and kind, and rows can be deleted individually.
- Workday mode uses the kinds: a `workday` entry shuts down even on a weekend, while a `holiday` entry
  is skipped even on a weekday.
- If the current year has no data, the app reminds you to import it; after December 25 it also reminds
  you about next year when that data is missing. Each reminder is shown once per year.

### 4. Tray & Settings

- Closing the main window hides it to the menu bar instead of exiting.
- Tray menu: **Show Main Window / Novel Reader / Exit**. Double-clicking the tray icon also shows the
  main window.
- **Auto-start on login**: on macOS the app writes
  `~/Library/LaunchAgents/com.changcun.desktop_utils.plist`, rewritten on every enable so it always
  points at the current executable.
- The Settings page covers: auto-start, check-for-updates at startup, update source (`owner/repo`),
  UI language (follow system / Simplified Chinese / English), UI font size (12–18), and dry-run.
- Click **Save** to apply; switching the language refreshes all strings immediately.

### 5. Software Update

- The About page shows the current version and a **Check for updates** button. A check also runs at
  startup unless disabled in Settings.
- It reads the latest GitHub Release, compares it with `CARGO_PKG_VERSION`, and on a newer version
  shows the version, release notes, asset name and size, with a download button.
- Downloads are saved to `~/.desktop_utils/updates/<file name>` and the path is shown in the UI;
  the app does not replace the installation automatically.
- The default update source is `Carnation-queen/desktop_utils`; any `owner/repo` can be configured.
- To publish an update, tag a release as `v1.0.x` and attach the installer as a release asset.

### 6. Novel Reader

- Press **Ctrl+Alt+Shift+F12** in the main window to open a standalone reader; press it again to hide.
- **Library**: import multiple `.txt` files at once. Encoding is detected as UTF-8 / UTF-16 (with BOM) /
  GB18030 / GBK / Big5, with a fallback that picks the Chinese encoding producing the fewest broken
  characters. The title is taken from a suitable line in the first 30 lines, otherwise from the file name.
- The library shows title, original encoding, character count, progress, and last-read time, and
  supports open / rename / delete.
- **Reading**: fixed-character pagination (`ReaderState.page_chars`, default 800) with previous/next
  buttons; `Space` / `PageDown` / `→` go to the next page, `PageUp` / `←` to the previous one;
  `A−` / `A＋` adjust the body font size.
- **Contents**: headings such as `第X章/节/回/卷/篇`, `楔子`, `序章`, `引子`, `番外`, `后记` are detected
  into a clickable table of contents. Chapter titles and character offsets are computed once at import.
- **Progress memory**: saved as a character offset on every page turn, slider move, and window close,
  so reopening resumes exactly where you left off; changing font size or encoding does not break it.
- `Esc` closes the reader (when no text field has focus) and saves progress.

### 7. Shutdown Audit Log

- **Hidden entry**: press `F12` in the main window to open a standalone log window; `F12` or `Esc`
  closes it. There is no menu or button entry.
- Entries are stored in the `audit_log` table and kept for 30 days (pruned hourly). Each entry has a
  millisecond timestamp, level, event, and detail.
- Recorded events include: app start / exit, scheduler start, config set / cancel, actual shutdown,
  dry-run fire, shutdown failure, missed one-shot, holiday import, novel import, update check, and
  update download.
- The window provides **Refresh** and **Clear**.

### 8. Interface Language

- Three options: follow system / Simplified Chinese / English. The default follows the OS (a Chinese
  OS shows Chinese, anything else shows English).
- Switch it in Settings and click **Save**; all strings refresh immediately, no restart required.
- Strings live in the `i18n` table; a unit test keeps the Chinese and English key sets in sync.

## UI

- Sidebar navigation with card-based pages; light and dark palettes follow the system appearance
  (`src/theme.rs`).
- CJK glyphs come from a system font (PingFang, Hiragino Sans GB, STHeiti, Songti, …) installed as a
  fallback; no font files are bundled. A warning is printed at startup if none is found.
- Every page can be rendered headlessly to PNG for alignment and contrast checks (see Development).

## Migration from Java

The Java version (Java 17 + Swing + FlatLaf) is fully preserved in git history, with tag `1.0.5` as the
last Java release. The Rust code in the working tree is a rewrite of the same project — not a separate
project and not a fork.

| Java version | Rust version |
| --- | --- |
| `src/main/java/changcun/desktop_utils/**` (Swing) | `src/**` (egui / eframe) |
| `pom.xml`, Maven Shade | `Cargo.toml`, Cargo |
| `version.properties`, `pom.xml` version | `Cargo.toml` `version` / `CARGO_PKG_VERSION` |
| `config.properties` | `shutdown_config` table |
| `holidays.properties` | `holidays` table + reminder flags in `meta` |
| `app.properties` | `app_settings` table |
| `novels/library.json` + `books/*.txt` | `novels` + `novel_chapters` tables (text in DB) |
| `logs/shutdown.log` (SLF4J + Logback) | `audit_log` table (custom audit) |
| `i18n/messages*.properties` | `i18n` table |
| `AutoStartManager` (three platforms) | `service/autostart.rs` |
| `HolidayStore` (Apache POI) | `service/holiday.rs` (calamine) |
| `UpdateChecker` (Gson) | `service/update.rs` (serde_json + ureq) |
| `ShutdownScheduler` | `service/scheduler.rs` (per-second thread + pure decision function) |
| JUnit 5 | Rust `#[test]` |
| jpackage / Launch4j | `cargo build --release` + `.app` bundle + `codesign` |

Deliberate changes in the Rust version:

1. **Dry-run on by default**, so the first run never shuts the machine down.
2. **90-second grace window**, so a late start does not fire a stale schedule.
3. **At most one fire per day**, with `last_fired_date` as a guard.
4. **Missed one-shot tasks are auto-cancelled** and audited.
5. **Holidays distinguish days off from make-up workdays**, so weekend make-up workdays still shut down.
6. **Progress is stored as a character offset** and chapter offsets are precomputed, so font/encoding
   changes cannot shift the position.
7. **No scattered config files**: runtime state lives in one SQLite database. Old Java data files are
   not imported automatically — the first launch starts with a fresh database (existing files are left
   untouched).

### Version history (Java implementation)

- **v1.0.1** (2026-08-20): cross-platform auto-start, scheduler and tray improvements.
- **1.0.2** (2026-08-23): unit tests, manifest and source-encoding fixes.
- **1.0.3** (2026-09-03): novel reader (library, pagination, progress saving).
- **1.0.4** (2026-09-07): shutdown audit log (`F12` hidden window).
- **1.0.5** (2026-09-08): bilingual UI and language-switch improvements.
- Afterwards: the Rust rewrite (current working tree, still versioned `1.0.5`).

## Data Storage

Everything lives in `~/.desktop_utils/desktop_utils.db` (SQLite, WAL mode). Set
`DESKTOP_UTILS_HOME` to override the data directory (for tests or a portable setup).

| Table | Contents |
| --- | --- |
| `meta` | Schema version, holiday reminder flags, misc state |
| `app_settings` | Auto-start, auto update check, update source, language, font size, dry-run |
| `shutdown_config` | Mode, one-shot instant, daily time, last fired date |
| `holidays` | Date + `kind` (`holiday` day off / `workday` make-up workday) |
| `audit_log` | Millisecond timestamp, level, event, detail; 30-day retention |
| `novels` | Metadata, text (UTF-8), original encoding, character count, progress |
| `novel_chapters` | Chapter titles and character offsets |
| `i18n` | Chinese and English strings |

Only two things live outside the database: update downloads in `~/.desktop_utils/updates/`, and the
auto-start LaunchAgent in `~/Library/LaunchAgents/`.

**Backup**: quit the app, then copy `desktop_utils.db` (and `desktop_utils.db-wal` /
`desktop_utils.db-shm` if present). Deleting the database resets the app.

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `F12` | Toggle the shutdown audit log window (in the main window) |
| `Ctrl+Alt+Shift+F12` | Toggle the novel reader (in the main window) |
| `Esc` | Close the log window; close the reader and save progress |
| `Space` / `PageDown` / `→` | Next page in the reader |
| `PageUp` / `←` | Previous page in the reader |

## Getting Started

Requirements:

- macOS 11+ (other platform branches are untested)
- Rust 1.85+ (edition 2024)

```bash
cargo build --release
./target/release/desktop_utils
```

Check configuration without opening a window or triggering a shutdown:

```bash
./target/release/desktop_utils --check
```

`--check` initializes the database and prints the current state (database path, version, schema, mode,
dry-run, language, holiday / novel / audit counts, next shutdown, and the shutdown command), then exits.
It does not start the window, tray, or scheduler thread, and does not write audit entries.

> ⚠️ Dry-run is on for the first run. Only turn it off after confirming the schedule, holidays, and
> grace-window behavior.

## Packaging as `.app`

```bash
cargo build --release
mkdir -p dist/DesktopUtils.app/Contents/MacOS
cp target/release/desktop_utils dist/DesktopUtils.app/Contents/MacOS/
cp packaging/Info.plist dist/DesktopUtils.app/Contents/
codesign --force --deep --sign - dist/DesktopUtils.app   # ad-hoc signature
open dist/DesktopUtils.app
```

`Info.plist` sets `LSUIElement`, so the app lives in the menu bar and does not appear in the Dock.

## Development

```bash
cargo test                 # 37 logic-level tests, no GUI needed
cargo clippy -- -D warnings
```

Coverage: scheduling decisions (grace window, make-up days, missed one-shot), xlsx date parsing and
import, encoding detection, chapter offsets pointing back into the source text, pagination not
splitting multi-byte characters, settings / shutdown config round trips, audit ordering and millisecond
timestamps, i18n key completeness, table creation and i18n seeding, and reopening the database.

Headless page rendering (`egui_kittest`, no real window):

```bash
DU_SHOTS=/tmp/du_shots cargo test render_all_tabs -- --nocapture
```

This writes the five main pages in light/dark themes plus the novel library, reader, and audit log PNGs.

### Project Structure

```
src/
├── main.rs                 # Entry: --check parsing, DB init, eframe startup
├── app.rs                  # App state, hotkeys, tray events, tab dispatch
├── db.rs                   # SQLite open / migration / single-row defaults
├── model.rs                # Domain models + version comparison
├── i18n.rs                 # Message table (seeded into i18n), Messages::tr
├── theme.rs                # Light / dark palettes
├── fonts.rs                # System CJK fallback fonts
├── icon.rs                 # Procedurally generated power icon (no image assets)
├── tray.rs                 # Menu bar icon + event forwarding thread
├── ui_shots.rs             # Headless screenshots (tests + DU_SHOTS only)
├── service/
│   ├── scheduler.rs        # Pure decide_fire / next_run + per-second thread
│   ├── shutdown.rs         # Platform shutdown command + fallbacks
│   ├── holiday.rs          # xlsx import, date parsing, reminders
│   ├── novel.rs            # Encoding detection, chapter split, pagination, CRUD
│   ├── audit.rs            # Audit write / query / prune
│   ├── autostart.rs        # LaunchAgent / Run registry / .desktop
│   ├── update.rs           # GitHub Releases
│   └── settings.rs         # Settings and shutdown config persistence
└── ui/
    ├── main_window.rs      # Five tabs
    ├── novel_window.rs     # Reader viewport
    └── log_window.rs       # Hidden audit log viewport
```

## Verification

- ✅ `cargo build --release`, `cargo test` (37 cases), and `cargo clippy -- -D warnings` all pass.
- ✅ `--check`: creates a real database (8 tables), seeds i18n strings, prints the state, and does not
  start the window / tray / scheduler or write audit entries.
- ✅ `egui_kittest` renders every page headlessly (five tabs × light/dark, plus library, reader, audit log).
- ⚠️ The real GUI has only had a liveness smoke test (tray init, scheduler thread, audit writes). Window
  appearance, menu bar icon, a real `osascript` shutdown, and LaunchAgent behavior have not each been
  verified.
- ⚠️ Non-macOS shutdown / auto-start branches have not been compiled or tested.

## Known Limitations

- The GUI uses egui (immediate mode): a small single binary, but not native controls. Matching the
  native menu and toolbar appearance would require iced or objc2 + AppKit.
- The reader paginates by a fixed character count (default 800) and does not reflow with window width.
- Update downloads are saved and their path is shown; installation is not replaced automatically.
- Non-macOS shutdown / auto-start branches are kept but not compiled or tested.
- Old Java data files are not imported into SQLite.

## License

[MIT](LICENSE)
