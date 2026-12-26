<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api } from "../api";
import { toast } from "../composables/toast";
import { appStore } from "../store";
import { setTheme, themeMode, type ThemeMode } from "../theme";
import { updateStore } from "../updates";

const autostart = ref(false);
const autostartLoading = ref(true);
const autostartSaving = ref(false);

async function loadAutostart() {
  autostartLoading.value = true;
  try {
    autostart.value = await api.getAutostart();
  } catch (err) {
    console.warn("读取开机自启动设置失败", err);
  } finally {
    autostartLoading.value = false;
  }
}

async function toggleAutostart() {
  if (autostartLoading.value || autostartSaving.value) return;
  autostartSaving.value = true;
  try {
    const next = !autostart.value;
    autostart.value = await api.setAutostart(next);
    toast(next ? "已开启开机自动启动" : "已关闭开机自动启动", "success", 3000);
  } catch (err) {
    toast(`设置开机自启动失败：${String(err)}`, "warning", 5000);
  } finally {
    autostartSaving.value = false;
  }
}

onMounted(loadAutostart);

function shortSha(sha?: string | null) {
  if (!sha || sha === "unknown") return "未知";
  return sha.slice(0, 7);
}

function formatTime(value?: string | null) {
  if (!value) return "—";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString("zh-CN", { hour12: false });
}

function formatMb(bytes?: number | null) {
  if (!bytes || bytes <= 0) return "—";
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

function updatePercent() {
  const p = updateStore.progress;
  if (p.percent > 0) return p.percent;
  if (p.total > 0) return Math.min(100, Math.round((p.downloaded / p.total) * 100));
  return 0;
}

const themeOptions: { value: ThemeMode; label: string }[] = [
  { value: "system", label: "跟随系统" },
  { value: "light", label: "浅色" },
  { value: "dark", label: "深色" },
];

type Status = "done" | "next" | "deferred" | "todo";

const roadmap: { name: string; status: Status; note: string }[] = [
  { name: "工程骨架与数据层（SQLite）", status: "done", note: "已完成" },
  { name: "界面框架：书架 / 搜索 / 发现 / 书源 / 设置", status: "done", note: "已完成" },
  { name: "Legado 书源规则引擎（HTML / XPath / JSON / JS / 正则）", status: "done", note: "已完成" },
  { name: "书源导入与管理（662.json 导入即可用）", status: "done", note: "已完成" },
  { name: "多书源并发搜索 / 书籍详情 / 目录 / 正文", status: "done", note: "已完成" },
  { name: "阅读器与书架（排版、字号、目录、阅读进度、详情页/阅读页换源）", status: "done", note: "已完成" },
  { name: "应用内更新 / 圆角矩形 UI / SVG 图标 / 窗口标题栏主题", status: "done", note: "已完成" },
  { name: "发现页探索 / 书源编辑与分步调试", status: "todo", note: "待开发" },
  { name: "兼容性增强：加密正文、JS DOM 桥接、XPath 高级语法", status: "todo", note: "待开发" },
  { name: "本地书 TXT / EPUB", status: "todo", note: "待开发" },
  { name: "替换净化 / 缓存 / 备份同步 / RSS", status: "todo", note: "待开发" },
];

const statusMeta: Record<Status, { label: string; cls: string }> = {
  done: { label: "已完成", cls: "ok" },
  next: { label: "下一步", cls: "accent" },
  deferred: { label: "暂缓", cls: "warn" },
  todo: { label: "待开发", cls: "" },
};
</script>

<template>
  <section class="page">
    <header class="page-head">
      <div>
        <h1 class="page-title">设置</h1>
        <p class="page-sub">外观、数据存储与开发进度</p>
      </div>
    </header>

    <div class="stack">
      <div class="card settings-card">
        <div class="section-title">外观</div>
        <div class="setting-row">
          <div>
            <div class="setting-name">主题</div>
            <div class="faint">界面与窗口标题栏同步切换明暗外观，设置会保存到本地数据库</div>
          </div>
          <div class="segmented">
            <button
              v-for="opt in themeOptions"
              :key="opt.value"
              class="segmented-item"
              :class="{ 'is-active': themeMode === opt.value }"
              @click="setTheme(opt.value)"
            >
              {{ opt.label }}
            </button>
          </div>
        </div>
      </div>

      <div class="card settings-card update-card">
        <div class="section-title">软件更新</div>
        <div class="setting-row">
          <div>
            <div class="setting-name">应用内更新</div>
            <div class="faint">
              当前 v{{ appStore.info?.version ?? "0.2.0" }} · 构建
              {{ shortSha(appStore.info?.buildCommit) }}。发现新版本后可一键下载安装包并自动覆盖原安装目录，无需手动到 GitHub 下载。
            </div>
          </div>
          <button
            class="btn btn-primary"
            :disabled="updateStore.checking || updateStore.installing"
            @click="updateStore.check(false)"
          >
            {{ updateStore.checking ? "检查中…" : "检查更新" }}
          </button>
        </div>

        <div v-if="updateStore.info?.available" class="update-panel">
          <div class="update-head">
            <div class="update-title">
              发现新版本
              <span class="tag accent">可更新</span>
            </div>
            <span class="faint">
              最新 v{{ updateStore.info.latestVersion }} · 构建 {{ shortSha(updateStore.info.latestCommit) }}
            </span>
          </div>
          <p class="update-notes">
            {{ updateStore.info.notes || "GitHub 上已有新的构建版本，建议下载并安装更新。" }}
          </p>
          <div class="update-meta faint">
            发布时间：{{ formatTime(updateStore.info.publishedAt) }} · 更新包：{{ formatMb(updateStore.info.size) }}
          </div>

          <div v-if="updateStore.installing" class="update-progress">
            <div class="progress-track">
              <div class="progress-fill" :style="{ width: `${updatePercent()}%` }" />
            </div>
            <div class="progress-text faint">
              <span>正在下载更新… {{ updatePercent() }}%</span>
              <span>{{ formatMb(updateStore.progress.downloaded) }} / {{ formatMb(updateStore.progress.total || updateStore.info.size) }}</span>
            </div>
          </div>
          <div v-else class="update-actions">
            <button class="btn btn-primary" @click="updateStore.install()">立即下载并安装</button>
            <span class="faint">下载完成后自动校验并静默覆盖当前安装目录，随后自动重启</span>
          </div>
        </div>
        <div
          v-else-if="updateStore.checked && updateStore.info && !updateStore.error"
          class="update-panel update-ok"
        >
          <span class="tag ok">已是最新</span>
          <span class="faint">当前 v{{ appStore.info?.version ?? "0.2.0" }} · 构建 {{ shortSha(updateStore.info.currentCommit) }} 已是最新版本。</span>
        </div>
        <div v-if="updateStore.error" class="update-error">{{ updateStore.error }}</div>
        <div class="faint update-tip">
          更新包来自 GitHub Release 的官方安装包，并会校验 SHA-256；安装时只覆盖当前软件所在的安装目录（见下方「程序位置」），不会修改其他副本或快捷方式。书架、书源、阅读进度与缓存均保存在安装目录下的 data 文件夹中，更新不会影响数据。
        </div>
      </div>

      <div class="card settings-card">
        <div class="section-title">启动</div>
        <div class="setting-row">
          <div>
            <div class="setting-name">开机自动启动</div>
            <div class="faint">登录 Windows 后自动启动 Read King；安装时也可以选择，安装后可随时在这里开启或关闭</div>
          </div>
          <button
            class="switch"
            :class="{ 'is-on': autostart }"
            :disabled="autostartLoading || autostartSaving"
            :aria-pressed="autostart"
            title="开机自动启动"
            @click="toggleAutostart"
          >
            <span class="switch-dot" />
          </button>
        </div>
      </div>

      <div class="card settings-card">
        <div class="section-title">数据与存储</div>
        <dl class="kv">
          <dt>应用版本</dt>
          <dd>v{{ appStore.info?.version ?? "0.2.0" }}</dd>
          <dt>程序位置</dt>
          <dd class="selectable">{{ appStore.info?.exePath || "—" }}</dd>
          <dt>数据目录（安装目录内）</dt>
          <dd class="selectable">{{ appStore.info?.dataDir || "—" }}</dd>
          <dt>数据库文件</dt>
          <dd class="selectable">{{ appStore.info?.dbPath || "—" }}</dd>
          <dt>数据库结构版本</dt>
          <dd>v{{ appStore.info?.schemaVersion ?? "—" }}</dd>
        </dl>
      </div>

      <div class="card settings-card">
        <div class="section-title">开发进度</div>
        <ul class="roadmap">
          <li v-for="item in roadmap" :key="item.name" class="roadmap-item">
            <span class="roadmap-dot" :class="item.status" />
            <span class="grow">{{ item.name }}</span>
            <span class="tag" :class="statusMeta[item.status].cls">
              {{ statusMeta[item.status].label }}
            </span>
          </li>
        </ul>
      </div>
    </div>
  </section>
</template>

<style scoped>
.settings-card {
  padding: 20px 22px;
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 18px;
}

.setting-name {
  font-size: 13.5px;
  font-weight: 600;
  margin-bottom: 3px;
}

.switch {
  position: relative;
  display: inline-block;
  vertical-align: middle;
  width: 34px;
  height: 20px;
  border-radius: 999px;
  border: none;
  padding: 0;
  background: var(--bg-elev-2);
  box-shadow: inset 0 0 0 1px var(--border);
  cursor: pointer;
  transition: background 0.16s ease;
  flex-shrink: 0;
}

.switch:disabled {
  opacity: 0.55;
  cursor: default;
}

.switch-dot {
  position: absolute;
  top: 3px;
  left: 3px;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: var(--text-3);
  transition: transform 0.16s ease, background 0.16s ease;
}

.switch.is-on {
  background: var(--accent);
  box-shadow: none;
}

.switch.is-on .switch-dot {
  transform: translateX(14px);
  background: #fff;
}

.segmented {
  display: inline-flex;
  background: var(--bg-elev-2);
  border-radius: 10px;
  padding: 3px;
  gap: 2px;
  flex-shrink: 0;
}

.segmented-item {
  height: 30px;
  padding: 0 14px;
  border: none;
  border-radius: 8px;
  background: transparent;
  color: var(--text-2);
  font-size: 12.5px;
  font-family: inherit;
  cursor: pointer;
}

.segmented-item.is-active {
  background: var(--bg-elev);
  color: var(--text);
  font-weight: 600;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.08);
}

.update-card {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.update-card .section-title {
  margin-bottom: 0;
}

.update-card .setting-row {
  align-items: flex-start;
}

.update-panel {
  background: var(--bg-elev-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.update-ok {
  flex-direction: row;
  align-items: center;
  gap: 10px;
  padding: 12px 16px;
}

.update-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.update-title {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-weight: 650;
  font-size: 14px;
}

.update-notes {
  margin: 0;
  font-size: 13px;
  line-height: 1.7;
  color: var(--text-2);
}

.update-meta {
  font-size: 12px;
}

.update-actions {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  margin-top: 2px;
}

.update-progress {
  display: flex;
  flex-direction: column;
  gap: 7px;
  margin-top: 2px;
}

.progress-track {
  height: 10px;
  border-radius: 999px;
  background: var(--bg-elev);
  border: 1px solid var(--border);
  overflow: hidden;
  padding: 1px;
}

.progress-fill {
  height: 100%;
  border-radius: 999px;
  background: linear-gradient(90deg, var(--accent), var(--side-accent));
  transition: width 0.18s ease;
}

.progress-text {
  display: flex;
  justify-content: space-between;
  gap: 12px;
}

.update-error {
  padding: 10px 14px;
  border-radius: var(--radius-sm);
  background: var(--warn-soft);
  color: var(--warn);
  font-size: 12.5px;
  line-height: 1.6;
}

.update-tip {
  line-height: 1.6;
}

.roadmap {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
}

.roadmap-item {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 10px 0;
  border-bottom: 1px dashed var(--border);
  font-size: 13.5px;
}

.roadmap-item:last-child {
  border-bottom: none;
}

.roadmap-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--border);
  flex-shrink: 0;
}

.roadmap-dot.done {
  background: var(--ok);
}
.roadmap-dot.next {
  background: var(--accent);
}
.roadmap-dot.deferred {
  background: var(--warn);
}
</style>