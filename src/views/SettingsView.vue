<script setup lang="ts">
import { appStore } from "../store";
import { setTheme, themeMode, type ThemeMode } from "../theme";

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
            <div class="faint">选择界面的明暗外观，设置会保存到本地数据库</div>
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

      <div class="card settings-card">
        <div class="section-title">数据与存储</div>
        <dl class="kv">
          <dt>应用版本</dt>
          <dd>v{{ appStore.info?.version ?? "0.1.0" }}</dd>
          <dt>数据目录</dt>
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