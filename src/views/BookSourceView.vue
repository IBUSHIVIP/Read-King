<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, type BookSourceSummary } from "../api";
import { toast } from "../composables/toast";

type FilterTab = "all" | "enabled" | "disabled";

const sources = ref<BookSourceSummary[]>([]);
const loading = ref(true);
const keyword = ref("");
const tab = ref<FilterTab>("all");
const showImportModal = ref(false);

const typeNames: Record<number, string> = {
  0: "文本",
  1: "音频",
  2: "图片",
  3: "其他",
};

const enabledCount = computed(() => sources.value.filter((s) => s.enabled).length);
const disabledCount = computed(() => sources.value.length - enabledCount.value);

const filtered = computed(() => {
  const kw = keyword.value.trim().toLowerCase();
  return sources.value.filter((s) => {
    if (tab.value === "enabled" && !s.enabled) return false;
    if (tab.value === "disabled" && s.enabled) return false;
    if (!kw) return true;
    return (
      s.name.toLowerCase().includes(kw) ||
      s.url.toLowerCase().includes(kw) ||
      s.groupName.toLowerCase().includes(kw)
    );
  });
});

const tabs = computed(() => [
  { key: "all" as FilterTab, label: "全部", count: sources.value.length },
  { key: "enabled" as FilterTab, label: "已启用", count: enabledCount.value },
  { key: "disabled" as FilterTab, label: "已停用", count: disabledCount.value },
]);

async function loadSources() {
  loading.value = true;
  try {
    sources.value = await api.listBookSources();
  } catch (err) {
    toast(`读取书源失败：${err}`, "warning");
  } finally {
    loading.value = false;
  }
}

function formatTime(ms: number) {
  if (!ms) return "—";
  return new Date(ms).toLocaleDateString("zh-CN");
}

onMounted(loadSources);
</script>

<template>
  <section class="page">
    <header class="page-head">
      <div>
        <h1 class="page-title">书源管理</h1>
        <p class="page-sub">管理 Legado 格式书源 · 书源导入入口已预留</p>
      </div>
      <div class="page-actions">
        <button class="btn" @click="loadSources">刷新</button>
        <button class="btn btn-primary" @click="showImportModal = true">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 3v12" />
            <path d="m7 10 5 5 5-5" />
            <path d="M4 19h16" />
          </svg>
          导入书源
        </button>
      </div>
    </header>

    <div class="stat-row">
      <div class="card stat">
        <div class="stat-num">{{ sources.length }}</div>
        <div class="stat-label">书源总数</div>
      </div>
      <div class="card stat">
        <div class="stat-num accent">{{ enabledCount }}</div>
        <div class="stat-label">已启用</div>
      </div>
      <div class="card stat">
        <div class="stat-num">{{ disabledCount }}</div>
        <div class="stat-label">已停用</div>
      </div>
    </div>

    <div class="card">
      <div class="toolbar">
        <input
          v-model="keyword"
          class="input toolbar-search"
          type="text"
          placeholder="搜索书源名称、地址或分组"
        />
        <div class="segmented">
          <button
            v-for="t in tabs"
            :key="t.key"
            class="segmented-item"
            :class="{ 'is-active': tab === t.key }"
            @click="tab = t.key"
          >
            {{ t.label }}
            <span class="segmented-count">{{ t.count }}</span>
          </button>
        </div>
      </div>

      <div v-if="loading" class="empty">
        <p class="empty-desc">正在读取书源…</p>
      </div>

      <div v-else-if="sources.length === 0" class="empty">
        <div class="empty-art">
          <svg viewBox="0 0 24 24" width="44" height="44" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <ellipse cx="12" cy="5" rx="8" ry="3" />
            <path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5" />
            <path d="M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3" />
          </svg>
        </div>
        <h3 class="empty-title">还没有书源</h3>
        <p class="empty-desc">
          书源导入功能已预留入口，计划在软件主体功能完成后再行开发。届时可导入 Legado 书源 JSON（如 662.json）。
        </p>
      </div>

      <div v-else class="table-wrap">
        <table class="table">
          <thead>
            <tr>
              <th>名称</th>
              <th>分组</th>
              <th>类型</th>
              <th>状态</th>
              <th>更新时间</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="s in filtered" :key="s.id">
              <td>
                <div class="source-name">{{ s.name }}</div>
                <div class="faint selectable">{{ s.url }}</div>
              </td>
              <td class="muted">{{ s.groupName || "未分组" }}</td>
              <td class="muted">{{ typeNames[s.sourceType] ?? "其他" }}</td>
              <td>
                <span class="tag" :class="s.enabled ? 'ok' : ''">
                  {{ s.enabled ? "已启用" : "已停用" }}
                </span>
              </td>
              <td class="muted">{{ formatTime(s.updatedAt) }}</td>
            </tr>
            <tr v-if="filtered.length === 0">
              <td colspan="5" class="muted" style="text-align: center; padding: 28px">
                没有符合条件的书源
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>

    <transition name="fade">
      <div v-if="showImportModal" class="modal-mask" @click.self="showImportModal = false">
        <div class="modal" role="dialog" aria-modal="true" aria-labelledby="import-modal-title">
          <h3 id="import-modal-title">书源导入 · 入口已预留</h3>
          <p>
            导入功能计划在<strong>软件主体功能开发完成之后</strong>再实现。当前版本仅保留入口，点击后的导入流程尚未开放。
          </p>
          <p>
            后续将支持导入 Legado 书源 JSON 文件（例如项目目录下的 <code class="code-inline">662.json</code>），并自动完成解析、去重与分组统计。
          </p>
          <div class="modal-foot">
            <button class="btn btn-primary" @click="showImportModal = false">知道了</button>
          </div>
        </div>
      </div>
    </transition>
  </section>
</template>

<style scoped>
.toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 14px 16px;
  border-bottom: 1px solid var(--border);
}

.toolbar-search {
  width: 280px;
  height: 34px;
}

.segmented {
  display: inline-flex;
  background: var(--bg-elev-2);
  border-radius: 10px;
  padding: 3px;
  gap: 2px;
}

.segmented-item {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 12px;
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

.segmented-count {
  font-size: 11px;
  color: var(--text-3);
}

.source-name {
  font-weight: 600;
  margin-bottom: 2px;
}

.code-inline {
  padding: 1px 6px;
  border-radius: 5px;
  background: var(--bg-elev-2);
  font-family: Consolas, "Cascadia Code", monospace;
  font-size: 12.5px;
  color: var(--accent);
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.16s ease;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>