# Read King

**Read King** 是一款基于 **Tauri v2 + Rust + Vue 3 + TypeScript** 的 PC 端小说阅读器，目标功能与 Android「阅读 3.0」（Legado）保持一致，兼容 Legado 书源 JSON 格式。

> 当前版本：**v0.1.0 开发预览版（M1 工程骨架）**

## 界面预览

| 书架 | 书源管理 |
|---|---|
| ![书架](docs/screenshots/01-bookshelf.png) | ![书源管理](docs/screenshots/02-book-sources.png) |

| 导入书源入口（仅预留） | 设置（深色主题） |
|---|---|
| ![导入入口](docs/screenshots/03-import-entry.png) | ![设置](docs/screenshots/04-settings-dark.png) |

---

## 一、当前已实现（M1）

| 模块 | 状态 | 说明 |
|---|---|---|
| 工程骨架 | ✅ | Tauri v2 + Vue 3 + Vite + TypeScript，应用图标、窗口配置、NSIS 安装包配置 |
| 数据库层 | ✅ | SQLite（`rusqlite` bundled），首次启动自动建库建表，`PRAGMA user_version` 版本管理 |
| 数据表 | ✅ | `settings` / `book_sources` / `books` / `chapters` / `bookmarks` / `read_records` / `replace_rules` / `rss_sources` |
| IPC 命令 | ✅ | `app_info`、`list_book_sources`、`list_books`、`get_setting`、`set_setting` |
| 页面框架 | ✅ | 书架 / 搜索 / 发现 / 书源管理 / 设置（侧边栏路由） |
| 主题切换 | ✅ | 跟随系统 / 浅色 / 深色，保存到 `settings` 表 |
| 书源导入 | ⏸ **仅入口** | 「书源管理 → 导入书源」按钮已预留，点击提示功能待开发；按计划在软件主体功能完成后再实现 |

## 二、尚未实现（按路线图推进）

- **M2 规则解析引擎（下一步）**：请求层（Header / Cookie / 编码探测 / POST options）、规则链解析（`@css:` / `@json:` / `@xpath:` / `@regex:` / `@js:`、`&&`/`||`/`@@`、`{{}}` 模板、`##正则##替换`）、JS 运行时 + `java.*` 兼容层
- **M3 书源导入与管理**：导入/导出 Legado 书源 JSON（如项目根目录的 `662.json`）、书源编辑、分步调试、批量有效性检测
- **M4 书源链路业务**：多源并发搜索与结果合并、发现页、书籍详情、目录、正文、章节缓存
- **M5 阅读器与书架**：书架管理、阅读排版、主题背景、翻页方式、阅读进度、书签
- **M6 本地书**：TXT（编码探测 + 目录规则）、EPUB
- **M7 进阶**：替换净化、整本缓存、备份恢复、WebDAV 同步、TTS、RSS
- **M8 发布**：安装包、便携版、自动更新、日志

## 三、目录结构

```text
ReadKing/
├─ .github/workflows/release.yml # GitHub Actions：推送后自动打包并发布 Release
├─ index.html
├─ package.json
├─ vite.config.ts
├─ src/                          # 前端（Vue 3 + TypeScript）
│  ├─ main.ts
│  ├─ App.vue                    # 应用外壳：侧边栏 + 路由出口 + Toast
│  ├─ router.ts                  # 5 个页面路由（hash 模式）
│  ├─ api.ts                     # 对 Rust 命令的类型化封装
│  ├─ store.ts                   # 全局应用信息
│  ├─ theme.ts                   # 主题切换（持久化到数据库 settings 表）
│  ├─ styles.css                 # 全局样式与明暗主题变量
│  ├─ composables/toast.ts       # 轻提示
│  ├─ components/ToastHost.vue
│  └─ views/
│     ├─ BookshelfView.vue       # 书架（空状态）
│     ├─ SearchView.vue          # 搜索（界面骨架）
│     ├─ ExploreView.vue         # 发现（界面骨架）
│     ├─ BookSourceView.vue      # 书源管理 + 导入书源入口
│     └─ SettingsView.vue        # 设置：主题 / 数据路径 / 开发进度
└─ src-tauri/                    # 后端（Rust）
   ├─ Cargo.toml
   ├─ tauri.conf.json
   ├─ capabilities/default.json
   ├─ icons/                     # 应用图标（由 app-icon.png 生成）
   └─ src/
      ├─ main.rs
      ├─ lib.rs                  # 应用入口：初始化数据库、注册命令
      ├─ db.rs                   # 数据表结构、迁移、查询方法、单元测试
      └─ commands.rs             # Tauri IPC 命令
```

## 四、数据存储位置

- Windows：`%APPDATA%\com.readking.desktop\readking.db`（应用内「设置 → 数据与存储」可直接查看实际路径）
- 数据库为 WAL 模式，首次启动自动创建全部数据表

## 五、开发环境要求

- Node.js 22+ / npm
- Rust stable（`x86_64-pc-windows-msvc`）
- Visual Studio 2022 Build Tools（C++ 生成工具 + Windows SDK）
- WebView2 Runtime（Windows 10/11 一般已自带）

## 六、日常开发

```powershell
cd ReadKing
npm install
npm run tauri dev        # 启动开发模式（热更新）
npm run build            # 仅做前端类型检查 + 打包
cargo test --manifest-path src-tauri/Cargo.toml   # 运行 Rust 单元测试
```

## 七、发版与自动打包（GitHub Actions）

本地开发**不需要**执行 `npm run tauri build` 打包。打包与发布由 GitHub Actions 在云端完成（配置文件：`.github/workflows/release.yml`），产物直接显示在仓库的 **Releases** 页面。

### 1. 日常推送（自动更新「最新构建」）

```powershell
cd ReadKing
git add -A
git commit -m "说明本次改动"
git push
```

推送到 `main` 分支后，Actions 自动在 `windows-latest` 上执行 `npm ci` → `npm run tauri build`，并把安装包与免安装可执行文件上传到 Releases 中的「**Read King 最新构建**」预发布条目（标签 `latest`），每次推送覆盖更新。

> 注：GitHub 会把 Release 附件文件名中的空格显示为 `.`，因此页面上的附件名为 `Read.King_0.1.0_x64-setup.exe` 与 `Read.King.exe`，下载后重命名不影响使用。

### 2. 正式发版（vX.Y.Z）

1. **同步版本号**（三处保持一致）：
   - `package.json` → `version`
   - `src-tauri/Cargo.toml` → `version`
   - `src-tauri/tauri.conf.json` → `version`
2. **提交并打标签推送**：

   ```powershell
   git commit -am "release: v0.2.0"
   git tag v0.2.0
   git push
   git push origin v0.2.0
   ```

3. Actions 自动构建并生成正式 Release（名称为「Read King v0.2.0」，非预发布），附件为安装包与免安装可执行文件（`Read.King_0.2.0_x64-setup.exe`、`Read.King.exe`）
4. 在 GitHub 仓库的 **Actions** 页面查看构建日志，在 **Releases** 页面查看和下载产物

### 3. 本地可选验证（提交前建议执行）

- `npm run build`：`vue-tsc --noEmit` 无报错、Vite 打包成功
- `cargo test --manifest-path src-tauri/Cargo.toml`：4 项单元测试全部通过
- 本地如自行执行过 `npm run tauri build`，产物会落在 `src-tauri/target/release/`（已被 `.gitignore` 忽略，不会提交）

## 八、常见问题

- **`npm run tauri build` 打包最后一步提示下载超时（`timeout: global`）**：Tauri 首次打包需要从 GitHub 下载 NSIS 及插件，网络慢时可能超时。直接重试即可；如果反复超时，可手动把 `nsis-3.13.zip`、`nsis_tauri_utils.zip` 解压到 `%LOCALAPPDATA%\tauri\` 对应目录（`nsis-3.13\`、`NSIS-plugins\nsis_tauri_utils-0.6.1\`）。
- **`cargo` 不在 PATH**：Rust 默认装在 `%USERPROFILE%\.cargo\bin`，重开终端或手动把该目录加入 PATH。
- **换机器构建需要**：Rust（MSVC 工具链）、VS 2022 Build Tools（C++ 生成工具 + Windows SDK）、Node.js 22+、WebView2 Runtime。

## 九、说明

- 软件不内置任何书源与书籍内容，书源由用户自行导入。
- 项目目录下的 `..\662.json`（662 条 Legado 书源）将作为后续规则引擎与书源导入功能的回归测试集。