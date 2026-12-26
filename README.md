# Read King

**Read King** 是一款基于 **Tauri v2 + Rust + Vue 3 + TypeScript** 的 PC 端小说阅读器，目标功能与 Android「阅读 3.0」（Legado）保持一致，**兼容 Legado 书源 JSON 格式：导入现有书源即可直接搜索、查看详情、读目录、读正文，无需改写书源规则**。

> 当前版本：**v0.1.1 开发预览版**

## 界面预览

| 书架 | 多书源搜索 |
|---|---|
| ![书架](docs/screenshots/01-bookshelf.png) | ![搜索](docs/screenshots/02-search.png) |

| 书籍详情 | 阅读器 |
|---|---|
| ![详情](docs/screenshots/03-detail.png) | ![阅读器](docs/screenshots/04-reader.png) |

| 书源管理（Legado 书源导入） | 设置（深色主题） |
|---|---|
| ![书源管理](docs/screenshots/05-book-sources.png) | ![设置](docs/screenshots/06-settings-dark.png) |

---

## 一、功能概览

| 模块 | 状态 | 说明 |
|---|---|---|
| 工程骨架 | ✅ | Tauri v2 + Vue 3 + Vite + TypeScript，全新 SVG 应用图标（标题栏 / 任务栏 / 侧边栏 / 安装包统一使用），窗口配置、NSIS 安装包配置 |
| 数据库层 | ✅ | SQLite（`rusqlite` bundled），首次启动自动建库建表，`PRAGMA user_version` 版本管理 |
| 书源导入 | ✅ | 「书源管理 → 导入书源」选择 Legado 书源 JSON（如 `662.json`）即可导入；按「名称 + 地址」去重合并，重复导入为更新；支持启用 / 停用 / 删除、按名称地址分组筛选 |
| 书源规则引擎 | ✅ | Rust 实现的 Legado 规则解释器：HTML/CSS 选择器、JSONPath、`@js:`/`<js>`（内置 boa JS 引擎 + `java.*` 桥接）、`{{}}` 模板、`##正则##替换`、URL 选项（method / body / headers / charset）、`&&`/`||`/`%%`/`@@` 组合、`nextTocUrl` / `nextContentUrl` 翻页 |
| 多书源搜索 | ✅ | 8 并发向后端各书源发起搜索，实时进度、可停止；结果按书源分组展示（封面、书名、作者、分类、最新章、字数、简介）；可折叠查看失败原因 |
| 书籍详情 | ✅ | 实时从书源获取书籍信息与目录（自动识别分卷、自动翻页目录），支持直接「加入书架」；**支持一键换源**：详情页（含加载失败时）点击「换源」，自动并行搜索已启用文本源并筛选同名/同作者候选，切换后书架书籍保留阅读进度、清空旧源缓存 |
| 阅读器 | ✅ | 章节正文抓取与本地缓存、按段落排版、字号调节（A-/A+，14–32px，记忆到本地）、目录抽屉、上一章 / 下一章、键盘方向键翻页、阅读进度自动保存；工具栏支持**边读边换源**，切换后自动定位到当前阅读章节 |
| 书架 | ✅ | 封面卡片、最新章、「已读至第 N 章」、刷新目录、查看详情、删除（弹窗确认） |
| 主题 | ✅ | 浅色（清新薄荷绿）/ 深色 / 跟随系统，侧边栏、正文卡片与**原生窗口标题栏**（软件名称所在的一行）同步适配；侧栏与内容区、卡片、按钮、输入框、弹窗均采用统一圆角矩形设计 |
| 主题切换 | ✅ | 跟随系统 / 浅色 / 深色，保存到 `settings` 表，切换时同步更新 Windows 标题栏明暗主题 |
| 应用内更新 | ✅ | 设置 → 软件更新 → 检查更新：读取 Release 中的 `latest.json` 并比较构建提交号与版本号；发现新版本后一键下载免安装 exe、校验大小与 SHA-256、原子替换当前运行的程序并重启。替换失败会保留旧版本并在下次启动时提示原因；设置页显示当前版本号、构建号与程序位置，更新只替换当前运行的这个 exe，不改动其他副本 |
| 发现页 | ⏸ 占位 | 页面框架已就绪，探索 / 发现书单待后续版本接入 |
| 其他 | 🚧 规划中 | 书源编辑与调试、本地书 TXT/EPUB、替换净化、备份同步、RSS 等 |

## 二、Legado 书源兼容说明（如实告知）

**已支持**（覆盖 662 条书源中的绝大多数 HTML / JSON 书源）：

- 规则前缀：默认 HTML（Jsoup 风格，如 `tag.a@href`、`class.xxx@text`、`id.list@css:li@tag:a`）、`@json:`、`@css:`；规则前导 `+`、前导 `@`
- 选择器语法：`.n` 索引（含负数）、`!n` 排除、`:eq(n)` / `:lt(n)` / `:gt(n)`、属性选择器、`@attr` / `@text` / `@textNodes` / `@ownText` / `@html` / `@all` / `@outerHtml`
- XPath 子集：`@xpath:` / `//` / `/` / `///`（容错）、`*` 与标签、`[@attr="v"]` / `[@attr!="v"]` / `[contains(@attr,"v")]` / `[text()="v"]` / `[n]` / `[last()]` / `[tag]`、`following-sibling::` / `preceding-sibling::` / `child::` / `descendant::` / `self::` / `parent::`，结尾 `/text()` / `//text()` / `/@attr` / `/html()` / `/allText()` / `@html` 后缀
- JSONPath 子集：`$.a.b`、`$..key`、`[*]`、索引、并集、切片、过滤 `[?(@.a==1)]`
- JS：`@js:`、`<js>…</js>`、`{{表达式}}` 模板；`java.*` 常用 API：`ajax` / `connect` / `getString` / `get` / `put` / `base64Decode` / `base64Encode` / `md5Encode` / `md5Encode16` / `urlEncode` / `timeFormat` / `log` / `htmlFormat` / `getStringList`
- 规则组合：`&&`（换行拼接）、`||`（首个非空）、`%%`（交错）、`@@`（先替换后解析）、`##正则##替换`（含仅删除写法）、`{{key}}` / `{{page}}` 搜索地址模板
- 请求：GET / POST、`地址,{json选项}`（method、body、headers、charset）、多种字符集自动探测（含 GBK）、Cookie 会话、超时控制
- 目录 / 正文：`nextTocUrl` 多页目录（最多 30 页去重）、`nextContentUrl` 多页正文拼接（最多 5 页）、`replaceRegex` 正文替换

**暂未支持**（如果书源能搜索但详情 / 目录 / 正文失败，通常就是命中了以下限制）：

- **XPath 高级语法**：仅支持常用子集（见上方列表），`following::` / `ancestor::`、`position()`、复杂布尔表达式（`and` / `or`）等未覆盖
- **JS DOM 级脚本**：`java.getElements` / `setContent`、`org.jsoup.*`、`Packages.*`、`android.*` 原生桥（少量书源，如轻菠萝包的目录依赖此类脚本）
- **加密正文**：`createSymmetricCrypto`（DESede/AES）、`aesBase64DecodeToString`
- **登录类书源**：`loginUrl` 未接入
- **发现页**：`exploreUrl` 规则尚未接入（发现页为占位）

> 另外，`662.json` 中有大量第三方站点已下线、域名不可达或需要验证码，与软件本身无关。实测用「斗罗大陆」搜索前 100 个文本源：约 20 个书源正常返回（共 400+ 条结果），其中「松鹤阅读」等源可完整走通 **搜索 → 详情 → 712 章目录 → 正文 → 加入书架 → 下一章 → 阅读进度保存** 全链路；失败的书源可在搜索页底部「失败列表」查看具体原因。

## 三、目录结构

```text
ReadKing/
├─ .github/workflows/release.yml # GitHub Actions：推送后自动打包并发布 Release
├─ index.html
├─ package.json
├─ vite.config.ts
├─ src/                          # 前端（Vue 3 + TypeScript）
│  ├─ main.ts
│  ├─ App.vue                    # 应用外壳：侧边栏 + 路由出口（搜索页 keep-alive）+ Toast
│  ├─ router.ts                  # 页面路由：书架 / 搜索 / 发现 / 书源 / 设置 / 详情 / 阅读
│  ├─ api.ts                     # 对 Rust 命令的类型化封装
│  ├─ store.ts                   # 全局应用信息
│  ├─ theme.ts                   # 主题切换（持久化 + 同步 Windows 标题栏主题）
│  ├─ updates.ts                 # 应用内更新状态、下载进度与检查更新
│  ├─ styles.css                 # 全局样式、圆角矩形组件与明暗主题变量
│  ├─ composables/toast.ts       # 轻提示
│  ├─ components/ToastHost.vue
│  └─ views/
│     ├─ BookshelfView.vue       # 书架
│     ├─ SearchView.vue          # 多书源并发搜索
│     ├─ BookDetailView.vue      # 书籍详情（实时详情 / 书架详情）
│     ├─ ReaderView.vue          # 阅读器
│     ├─ ExploreView.vue         # 发现（占位）
│     ├─ BookSourceView.vue      # 书源管理：导入 / 启停 / 删除 / 筛选
│     └─ SettingsView.vue        # 设置：主题 / 软件更新 / 数据路径 / 开发进度
└─ src-tauri/                    # 后端（Rust）
   ├─ Cargo.toml
   ├─ tauri.conf.json
   ├─ capabilities/default.json
   ├─ build.rs                    # 把当前 Git 提交号编译进程序（供应用内更新比对）
   ├─ icons/                     # 应用图标（由 public/readking.svg 生成）
   └─ src/
      ├─ main.rs
      ├─ lib.rs                  # 应用入口：初始化数据库、注册命令
      ├─ db.rs                   # 数据表结构、迁移、查询方法、单元测试
      ├─ source.rs               # Legado 书源 JSON 解析（RuleSearch / RuleBookInfo / RuleToc / RuleContent）
      ├─ commands.rs             # Tauri IPC 命令（书源、搜索、详情、书架、目录、正文、进度、设置、应用内更新、窗口主题）
      └─ engine/
         ├─ mod.rs               # 书源链路：search / book_info / toc / chapter_content
         ├─ http.rs              # 请求层：阻断式 reqwest + Cookie + 编码探测 + URL 选项
         ├─ js.rs                # boa_engine JS 运行时 + java.* 兼容层
         └─ rule.rs              # Legado 规则解释器（HTML/JSON/正则/模板）
```

## 四、数据存储位置

- Windows：`%APPDATA%\com.readking.desktop\readking.db`（应用内「设置 → 数据与存储」可直接查看实际路径）
- 数据库为 WAL 模式，首次启动自动创建全部数据表
- 章节正文按需抓取成功后缓存到本地 `chapters` 表，二次阅读无需再次联网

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
cargo test --manifest-path src-tauri/Cargo.toml --lib   # 运行 Rust 单元测试（22 passed, 3 个联网探针 ignored）
```

可选的联网冒烟测试（需要外网，结果依赖第三方书源站点可达性）：

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --lib -- --ignored live_probe_662 --nocapture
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

推送到 `main` 分支后，Actions 自动在 `windows-latest` 上执行 `npm ci` → `npm run tauri build`，把安装包与免安装可执行文件上传到 Releases 中的「**Read King 最新构建**」预发布条目（标签 `latest`），并生成 `latest.json`（版本、提交号、exe 下载地址、大小与 SHA-256）。软件内「设置 → 软件更新」会读取该清单进行应用内更新，每次推送覆盖更新。

> 注：GitHub 会把 Release 附件文件名中的空格显示为 `.`，因此页面上的附件名为 `Read.King_0.1.1_x64-setup.exe` 与 `Read.King.exe`，下载后重命名不影响使用。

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
- `cargo test --manifest-path src-tauri/Cargo.toml --lib`：22 项单元测试全部通过（另有 3 项联网探针默认 ignored）
- 如需本地生成与线上一致的 release 可执行文件用于冒烟：`npm run tauri build -- --no-bundle`（会先构建前端，再以 `custom-protocol` 特性编译并内嵌页面；产物为 `src-tauri/target/release/Read King.exe`）。注意不要只跑 `cargo build --release`，那样不会启用 `custom-protocol`，运行时仍会尝试连接开发服务器而显示 `localhost 拒绝连接`。产物目录已被 `.gitignore` 忽略，不会提交。

## 八、常见问题

- **应用内更新后，桌面上的 exe 看起来还是旧版本？**
  - 软件内更新只会替换**当前正在运行的那个 exe 文件**，不会改动桌面或其它目录中另外存放的副本、快捷方式；如果从其它副本启动，那个副本仍是旧版。可在「设置 → 数据与存储 → 程序位置」确认当前运行的到底是哪一份文件。
  - v0.1.1 起界面侧栏与「设置 → 软件更新」都会显示版本号（如 `v0.1.1`）和构建短哈希，Windows 文件属性的文件版本也会随版本号变化；v0.1.0 时期版本号一直未变，容易被误认为没有更新。
  - 旧版 helper 在文件被短暂占用时可能静默跳过替换；v0.1.1 已改为原子替换并重试，失败会保留旧版并在下次启动时弹出失败原因。首次从 v0.1.0 升级到 v0.1.1 仍需手动下载一次，此后即可使用修复后的应用内更新。
- **`npm run tauri build` 打包最后一步提示下载超时（`timeout: global`）**：Tauri 首次打包需要从 GitHub 下载 NSIS 及插件，网络慢时可能超时。直接重试即可；如果反复超时，可手动把 `nsis-3.13.zip`、`nsis_tauri_utils.zip` 解压到 `%LOCALAPPDATA%\tauri\` 对应目录（`nsis-3.13\`、`NSIS-plugins\nsis_tauri_utils-0.6.1\`）。
- **`cargo` 不在 PATH**：Rust 默认装在 `%USERPROFILE%\.cargo\bin`，重开终端或手动把该目录加入 PATH。
- **换机器构建需要**：Rust（MSVC 工具链）、VS 2022 Build Tools（C++ 生成工具 + Windows SDK）、Node.js 22+、WebView2 Runtime。
- **导入书源后搜索只有部分书源有结果**：属正常现象——第三方站点大量失效，且少数书源使用了尚未支持的加密 / DOM 脚本等规则；可在搜索页底部展开失败列表查看具体原因。

## 九、说明

- 软件不内置任何书源与书籍内容，书源与书籍内容均来自用户自行导入的书源。
- 项目目录下的 `..\662.json`（662 条 Legado 书源，按名称+地址去重后 656 条）是书源导入与规则引擎的回归测试集。