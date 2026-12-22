<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { api, type BookSourceSummary } from "../api";
import { toast } from "../composables/toast";
import ConfirmDialog from "../components/ConfirmDialog.vue";

type FilterTab = "all" | "enabled" | "disabled";

const sources = ref<BookSourceSummary[]>([]);
const loading = ref(true);
const importing = ref(false);
const keyword = ref("");
const tab = ref<FilterTab>("all");
const fileInput = ref<HTMLInputElement | null>(null);
const pendingDelete = ref<BookSourceSummary | null>(null);
const deleting = ref(false);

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

function pickFile() {
  fileInput.value?.click();
}

async function onFileChange(e: Event) {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  importing.value = true;
  try {
    const text = await file.text();
    const res = await api.importBookSources(text);
    toast(
      `导入完成：共 ${res.total} 条，新增 ${res.imported}，更新 ${res.updated}，跳过 ${res.skipped}`,
      "success",
      5000,
    );
    keyword.value = "";
    tab.value = "all";
    await loadSources();
  } catch (err) {
    toast(`导入失败：${err}`, "warning", 6000);
  } finally {
    importing.value = false;
  }
}

async function toggleSource(s: BookSourceSummary) {
  const next = !s.enabled;
  try {
    await api.setBookSourceEnabled(s.id, next);
    s.enabled = next;
  } catch (err) {
    toast(`操作失败：${err}`, "warning");
  }
}

function removeSource(s: BookSourceSummary) {
  if (deleting.value) return;
  pendingDelete.value = s;
}

async function confirmDelete() {
  const s = pendingDelete.value;
  if (!s || deleting.value) return;
  deleting.value = true;
  try {
    await api.deleteBookSource(s.id);
    pendingDelete.value = null;
    toast(`已删除书源「${s.name}」`, "success");
    await loadSources();
  } catch (err) {
    toast(`删除失败：${err}`, "warning");
  } finally {
    deleting.value = false;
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
        <p class="page-sub">管理 Legado 格式书源 · 导入现有书源 JSON 即可直接使用，无需改写规则</p>
      </div>
      <div class="page-actions">
        <button class="btn" @click="loadSources">刷新</button>
        <button class="btn btn-primary" :disabled="importing" @click="pickFile">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
            <path d="M12 3v12" />
            <path d="m7 10 5 5 5-5" />
            <path d="M4 19h16" />
          </svg>
          {{ importing ? "正在导入…" : "导入书源" }}
        </button>
        <input
          ref="fileInput"
          class="file-hidden"
          type="file"
          accept=".json,application/json,text/plain"
          @change="onFileChange"
        />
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
          点击右上角「导入书源」，选择 Legado 书源 JSON 文件（例如 <code class="code-inline">662.json</code>）。
          导入完成后，在「搜索」页即可直接使用这些书源。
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
              <th style="width: 120px">操作</th>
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
                <button
                  class="switch"
                  :class="{ 'is-on': s.enabled }"
                  :title="s.enabled ? '点击停用' : '点击启用'"
                  @click="toggleSource(s)"
                >
                  <span class="switch-dot" />
                </button>
                <span class="status-text" :class="{ on: s.enabled }">{{ s.enabled ? "已启用" : "已停用" }}</span>
              </td>
              <td class="muted">{{ formatTime(s.updatedAt) }}</td>
              <td>
                <button
                  class="btn btn-ghost btn-sm danger"
                  @click="removeSource(s)"
                >
                  删除
                </button>
              </td>
            </tr>
            <tr v-if="filtered.length === 0">
              <td colspan="6" class="muted" style="text-align: center; padding: 28px">
                没有符合条件的书源
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>

    <ConfirmDialog
      :open="pendingDelete !== null"
      title="删除书源"
      :message="pendingDelete ? `确定要删除书源「${pendingDelete.name}」吗？` : ''"
      confirm-text="删除"
      cancel-text="取消"
      danger
      :busy="deleting"
      @confirm="confirmDelete"
      @cancel="pendingDelete = null"
    >
      <p class="faint" style="font-size: 12.5px">删除后该源将不再参与搜索和加载，需要时可重新导入书源文件。</p>
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.file-hidden {
  display: none;
}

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

.btn-sm {
  height: 28px;
  padding: 0 10px;
  font-size: 12.5px;
  border-radius: 8px;
}

.btn.danger:hover {
  color: #c0392b;
  background: rgba(192, 57, 43, 0.1);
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

.status-text {
  margin-left: 8px;
  font-size: 12.5px;
  color: var(--text-3);
  white-space: nowrap;
}

.status-text.on {
  color: var(--accent);
}

.table td {
  white-space: nowrap;
}

.table td:first-child {
  white-space: normal;
  max-width: 360px;
}
</style>