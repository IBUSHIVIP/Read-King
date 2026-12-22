<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { api, type BookSourceSummary, type SearchBook } from "../api";
import { toast } from "../composables/toast";

interface Group {
  sourceId: number;
  sourceName: string;
  books: SearchBook[];
}

interface Failure {
  sourceId: number;
  sourceName: string;
  error: string;
}

const router = useRouter();
const keyword = ref("");
const totalSources = ref(0);
const enabledSources = ref(0);
const textSources = ref<BookSourceSummary[]>([]);
const scope = ref<"100" | "200" | "all">("100");
const searching = ref(false);
const done = ref(0);
const total = ref(0);
const failedCount = ref(0);
const groups = ref<Group[]>([]);
const failures = ref<Failure[]>([]);
const showFailures = ref(false);
const adding = ref<string | null>(null);
const searchedKeyword = ref("");
let searchSeq = 0;

const totalBooks = computed(() => groups.value.reduce((n, g) => n + g.books.length, 0));
const progressPct = computed(() =>
  total.value > 0 ? Math.round((done.value / total.value) * 100) : 0,
);

async function loadSources() {
  try {
    const list = await api.listBookSources();
    totalSources.value = list.length;
    const enabled = list.filter((s) => s.enabled);
    enabledSources.value = enabled.length;
    textSources.value = enabled.filter((s) => s.sourceType === 0);
  } catch (err) {
    toast(`读取书源失败：${err}`, "warning");
  }
}

function errorText(err: unknown): string {
  return typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
}

async function runSearch() {
  const kw = keyword.value.trim();
  if (!kw) {
    toast("请先输入书名或作者");
    return;
  }
  await loadSources();
  if (textSources.value.length === 0) {
    toast("还没有启用的文本类书源，请先到「书源管理」导入并启用书源", "warning", 4000);
    return;
  }
  const all = textSources.value;
  const limit = scope.value === "all" ? all.length : Math.min(all.length, Number(scope.value));
  const list = all.slice(0, limit);
  const seq = ++searchSeq;
  searching.value = true;
  done.value = 0;
  total.value = list.length;
  failedCount.value = 0;
  groups.value = [];
  failures.value = [];
  showFailures.value = false;
  searchedKeyword.value = kw;
  let cursor = 0;

  const worker = async () => {
    while (seq === searchSeq) {
      const i = cursor++;
      if (i >= list.length) return;
      const s = list[i];
      try {
        const books = await api.searchBook(s.id, kw);
        if (seq !== searchSeq) return;
        if (books.length > 0) {
          groups.value.push({ sourceId: s.id, sourceName: s.name, books });
          groups.value.sort((a, b) => b.books.length - a.books.length);
        }
      } catch (err) {
        if (seq !== searchSeq) return;
        failedCount.value += 1;
        failures.value.push({ sourceId: s.id, sourceName: s.name, error: errorText(err) });
      } finally {
        if (seq === searchSeq) done.value += 1;
      }
    }
  };

  const workers = Array.from({ length: Math.min(8, list.length) }, () => worker());
  await Promise.all(workers);
  if (seq === searchSeq) {
    searching.value = false;
    toast(
      groups.value.length > 0
        ? `搜索完成：${groups.value.length} 个书源有结果，共 ${totalBooks.value} 条`
        : "搜索完成，但没有找到结果，可展开底部查看失败原因",
      groups.value.length > 0 ? "success" : "warning",
      4000,
    );
  }
}

function stopSearch() {
  searchSeq++;
  searching.value = false;
}

function openBook(b: SearchBook, g: Group) {
  router.push({
    path: "/book",
    query: {
      sourceId: String(g.sourceId),
      sourceName: g.sourceName,
      bookUrl: b.bookUrl,
      name: b.name,
      author: b.author,
      cover: b.coverUrl,
    },
  });
}

async function addShelf(b: SearchBook, g: Group) {
  const key = `${g.sourceId}|${b.bookUrl}`;
  if (adding.value) return;
  adding.value = key;
  try {
    await api.addToShelf(g.sourceId, b.bookUrl, b.name, b.author);
    toast(`《${b.name}》已加入书架`, "success");
  } catch (err) {
    toast(`加入书架失败：${errorText(err)}`, "warning", 5500);
  } finally {
    adding.value = null;
  }
}

onMounted(loadSources);
</script>

<template>
  <section class="page">
    <header class="page-head">
      <div>
        <h1 class="page-title">搜索</h1>
        <p class="page-sub">多书源并行搜索，书名、作者与最新章节来自各书源的实时结果</p>
      </div>
    </header>

    <div class="card search-card">
      <form class="search-bar" @submit.prevent="runSearch">
        <div class="search-input-wrap">
          <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round">
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>
          <input
            v-model="keyword"
            class="input search-input"
            type="text"
            placeholder="输入书名或作者，回车搜索"
          />
        </div>
        <button class="btn btn-primary search-btn" type="submit" :disabled="searching">
          {{ searching ? "搜索中…" : "搜索" }}
        </button>
        <button v-if="searching" class="btn" type="button" @click="stopSearch">停止</button>
      </form>

      <div class="search-meta">
        <span class="tag">已启用书源 {{ enabledSources }} 个</span>
        <span class="tag">其中文本类 {{ textSources.length }} 个</span>
        <span class="tag">书源总数 {{ totalSources }} 个</span>
        <label class="scope-label">
          搜索范围
          <select v-model="scope" class="scope-select">
            <option value="100">前 100 个文本源（较快）</option>
            <option value="200">前 200 个文本源</option>
            <option value="all">全部文本源（较慢）</option>
          </select>
        </label>
      </div>
    </div>

    <div v-if="total > 0" class="card progress-card">
      <div class="progress-head">
        <span v-if="searching">
          正在搜索「{{ searchedKeyword }}」… {{ done }} / {{ total }}，已有 {{ groups.length }} 个书源返回 {{ totalBooks }} 条结果
        </span>
        <span v-else>
          「{{ searchedKeyword }}」搜索完成：{{ done }} / {{ total }} 个书源已响应，{{ groups.length }} 个有结果，共 {{ totalBooks }} 条，失败 {{ failedCount }} 个
        </span>
        <span class="faint">{{ progressPct }}%</span>
      </div>
      <div class="progress-track">
        <div class="progress-fill" :style="{ width: progressPct + '%' }" />
      </div>
    </div>

    <div v-if="groups.length > 0" class="result-list">
      <div v-for="g in groups" :key="g.sourceId" class="card group-card">
        <div class="group-head">
          <div class="group-name">{{ g.sourceName }}</div>
          <span class="tag ok">{{ g.books.length }} 条</span>
        </div>
        <div class="group-books">
          <article v-for="b in g.books" :key="b.bookUrl + b.name" class="result-item">
            <div class="result-cover">
              <span>{{ b.name.slice(0, 1) }}</span>
              <img
                v-if="b.coverUrl"
                :src="b.coverUrl"
                :alt="b.name"
                referrerpolicy="no-referrer"
                loading="lazy"
                @error="(e) => ((e.target as HTMLImageElement).style.display = 'none')"
              />
            </div>
            <div class="result-body">
              <div class="result-title-row">
                <span class="result-name">{{ b.name }}</span>
                <span class="muted result-author">{{ b.author || "佚名" }}</span>
              </div>
              <div v-if="b.kind || b.lastChapter || b.wordCount" class="result-tags">
                <span v-if="b.kind" class="tag accent">{{ b.kind.split("、").slice(0, 3).join(" · ") }}</span>
                <span v-if="b.lastChapter" class="tag">最新：{{ b.lastChapter }}</span>
                <span v-if="b.wordCount" class="tag">{{ b.wordCount }}</span>
              </div>
              <p v-if="b.intro" class="result-intro">{{ b.intro }}</p>
            </div>
            <div class="result-actions">
              <button
                class="btn btn-primary btn-sm"
                @click="openBook(b, g)"
              >
                查看详情
              </button>
              <button
                class="btn btn-sm"
                :disabled="adding === `${g.sourceId}|${b.bookUrl}`"
                @click="addShelf(b, g)"
              >
                {{ adding === `${g.sourceId}|${b.bookUrl}` ? "加入中…" : "加入书架" }}
              </button>
            </div>
          </article>
        </div>
      </div>
    </div>

    <div v-if="!searching && total > 0 && groups.length === 0" class="card" style="margin-top: 16px">
      <div class="empty">
        <div class="empty-art">
          <svg viewBox="0 0 24 24" width="44" height="44" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>
        </div>
        <h3 class="empty-title">没有找到「{{ searchedKeyword }}」</h3>
        <p class="empty-desc">
          可能这些书源里没有这本书，也可能是部分书源已失效。可以展开下方列表查看失败原因，或换一个关键词再试。
        </p>
      </div>
    </div>

    <div v-if="failures.length > 0" class="card failures-card">
      <button class="failures-toggle" @click="showFailures = !showFailures">
        <span>搜索失败 / 无响应的书源：{{ failures.length }} 个</span>
        <span class="faint">{{ showFailures ? "收起" : "展开查看" }}</span>
      </button>
      <div v-if="showFailures" class="failure-list">
        <div v-for="f in failures" :key="f.sourceId" class="failure-item">
          <span class="failure-name">{{ f.sourceName }}</span>
          <span class="failure-msg">{{ f.error }}</span>
        </div>
      </div>
    </div>

    <div v-if="total === 0" class="card" style="margin-top: 16px">
      <div class="empty">
        <div class="empty-art">
          <svg viewBox="0 0 24 24" width="44" height="44" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>
        </div>
        <h3 class="empty-title">输入书名开始搜索</h3>
        <p class="empty-desc">
          导入 Legado 书源并启用后，这里会并行向各书源发起搜索。结果按书源分组展示，可直接查看详情或一键加入书架。
        </p>
      </div>
    </div>
  </section>
</template>

<style scoped>
.search-card {
  padding: 22px 22px 18px;
}

.search-bar {
  display: flex;
  gap: 10px;
}

.search-input-wrap {
  position: relative;
  flex: 1;
  display: flex;
  align-items: center;
  color: var(--text-3);
}

.search-input-wrap svg {
  position: absolute;
  left: 13px;
  pointer-events: none;
}

.search-input {
  width: 100%;
  height: 42px;
  padding-left: 40px;
  font-size: 14px;
}

.search-btn {
  height: 42px;
  padding: 0 26px;
}

.search-bar > .btn:not(.search-btn) {
  height: 42px;
}

.search-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 14px;
}

.scope-label {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
  color: var(--text-2);
}

.scope-select {
  height: 28px;
  border-radius: 8px;
  border: 1px solid var(--border);
  background: var(--bg);
  color: var(--text);
  font-size: 12.5px;
  font-family: inherit;
  padding: 0 8px;
  outline: none;
}

.progress-card {
  margin-top: 16px;
  padding: 14px 18px;
}

.progress-head {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  font-size: 13px;
  color: var(--text-2);
  margin-bottom: 10px;
}

.progress-track {
  height: 6px;
  border-radius: 999px;
  background: var(--bg-elev-2);
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 0.2s ease;
}

.result-list {
  display: flex;
  flex-direction: column;
  gap: 14px;
  margin-top: 16px;
}

.group-card {
  overflow: hidden;
}

.group-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 12px 18px;
  background: var(--bg-elev-2);
  border-bottom: 1px solid var(--border);
}

.group-name {
  font-size: 13.5px;
  font-weight: 650;
}

.group-books {
  display: flex;
  flex-direction: column;
}

.result-item {
  display: flex;
  gap: 14px;
  padding: 14px 18px;
  border-bottom: 1px solid var(--border);
}

.result-item:last-child {
  border-bottom: none;
}

.result-cover {
  position: relative;
  width: 56px;
  height: 78px;
  flex-shrink: 0;
  border-radius: 8px;
  overflow: hidden;
  background: var(--bg-elev-2);
  display: grid;
  place-items: center;
  color: var(--accent);
  font-weight: 700;
  font-size: 20px;
}

.result-cover img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.result-body {
  flex: 1;
  min-width: 0;
}

.result-title-row {
  display: flex;
  align-items: baseline;
  gap: 10px;
  min-width: 0;
}

.result-name {
  font-size: 14.5px;
  font-weight: 650;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.result-author {
  font-size: 12.5px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.result-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 7px;
}

.result-tags .tag {
  max-width: 300px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.result-intro {
  margin: 7px 0 0;
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--text-2);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.result-actions {
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 8px;
}

.btn-sm {
  height: 30px;
  padding: 0 12px;
  font-size: 12.5px;
  border-radius: 8px;
  white-space: nowrap;
}

.failures-card {
  margin-top: 16px;
  overflow: hidden;
}

.failures-toggle {
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 13px 18px;
  border: none;
  background: transparent;
  color: var(--text-2);
  font-size: 13px;
  font-family: inherit;
  cursor: pointer;
}

.failures-toggle:hover {
  background: var(--bg-elev-2);
}

.failure-list {
  border-top: 1px solid var(--border);
  max-height: 280px;
  overflow-y: auto;
  padding: 6px 18px 12px;
}

.failure-item {
  display: flex;
  gap: 12px;
  padding: 6px 0;
  font-size: 12.5px;
  border-bottom: 1px dashed var(--border);
}

.failure-item:last-child {
  border-bottom: none;
}

.failure-name {
  flex-shrink: 0;
  max-width: 200px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-2);
}

.failure-msg {
  color: var(--text-3);
  word-break: break-all;
}
</style>