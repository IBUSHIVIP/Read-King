<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { api } from "../api";
import { toast } from "../composables/toast";

interface ViewBook {
  id: number | null;
  name: string;
  author: string;
  coverUrl: string;
  intro: string;
  kind: string;
  latestChapter: string;
  sourceId: number | null;
  sourceName: string;
  readChapterIndex: number;
  readPosition: number;
}

interface ViewChapter {
  idx: number;
  title: string;
  url: string;
  isVolume: boolean;
}

const route = useRoute();
const router = useRouter();

const loading = ref(true);
const error = ref("");
const book = ref<ViewBook | null>(null);
const chapters = ref<ViewChapter[]>([]);
const adding = ref(false);
const refreshing = ref(false);

const inShelf = computed(() => book.value?.id != null && book.value.id > 0);
const realChapters = computed(() => chapters.value.filter((c) => !c.isVolume));
const startIndex = computed(() => {
  const list = realChapters.value;
  if (list.length === 0) return 0;
  const b = book.value;
  if (b) {
    const target = list.find((c) => c.idx === b.readChapterIndex);
    if (target) return target.idx;
  }
  return list[0].idx;
});

function errorText(err: unknown): string {
  return typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
}

function chapterLabel(c: ViewChapter) {
  return c.isVolume ? c.title : `${c.idx + 1}. ${c.title}`;
}

async function load() {
  loading.value = true;
  error.value = "";
  try {
    const q = route.query;
    if (q.id) {
      const id = Number(q.id);
      const detail = await api.getBookDetail(id);
      if (!detail) throw new Error("书籍不存在或已从书架上移除");
      book.value = {
        id: detail.id,
        name: detail.name,
        author: detail.author,
        coverUrl: detail.coverUrl,
        intro: detail.intro,
        kind: detail.kind,
        latestChapter: detail.latestChapter,
        sourceId: detail.sourceId,
        sourceName: detail.sourceName,
        readChapterIndex: detail.readChapterIndex,
        readPosition: detail.readPosition,
      };
      const list = await api.listChapters(id);
      chapters.value = list.map((c) => ({
        idx: c.idx,
        title: c.title,
        url: c.url,
        isVolume: c.isVolume,
      }));
    } else {
      const sourceId = Number(q.sourceId);
      const bookUrl = String(q.bookUrl || "");
      if (!sourceId || !bookUrl) throw new Error("缺少书源或书籍地址");
      const remote = await api.fetchBookDetail(sourceId, bookUrl);
      book.value = {
        id: null,
        name: remote.info.name || String(q.name || ""),
        author: remote.info.author || String(q.author || ""),
        coverUrl: remote.info.coverUrl || String(q.cover || ""),
        intro: remote.info.intro,
        kind: remote.info.kind,
        latestChapter: remote.info.latestChapter,
        sourceId,
        sourceName: String(q.sourceName || ""),
        readChapterIndex: 0,
        readPosition: 0,
      };
      chapters.value = remote.chapters.map((c, i) => ({
        idx: i,
        title: c.title,
        url: c.url,
        isVolume: c.isVolume,
      }));
      if (!remote.info.name && !q.name) {
        toast("书源详情规则没有解析出书名，可能该规则已失效", "warning", 4500);
      }
    }
  } catch (err) {
    error.value = errorText(err);
  } finally {
    loading.value = false;
  }
}

async function addToShelf() {
  const b = book.value;
  const sourceId = b?.sourceId;
  const bookUrl = String(route.query.bookUrl || "");
  if (!b || !sourceId || !bookUrl) return;
  adding.value = true;
  try {
    const id = await api.addToShelf(sourceId, bookUrl, b.name, b.author);
    toast(`《${b.name}》已加入书架`, "success");
    let next: ViewBook = { ...b, id };
    const detail = await api.getBookDetail(id);
    if (detail) {
      next = {
        id,
        name: detail.name || b.name,
        author: detail.author || b.author,
        coverUrl: detail.coverUrl || b.coverUrl,
        intro: detail.intro || b.intro,
        kind: detail.kind || b.kind,
        latestChapter: detail.latestChapter || b.latestChapter,
        sourceId,
        sourceName: detail.sourceName || b.sourceName,
        readChapterIndex: detail.readChapterIndex,
        readPosition: detail.readPosition,
      };
    }
    book.value = next;
    const list = await api.listChapters(id);
    chapters.value = list.map((c) => ({
      idx: c.idx,
      title: c.title,
      url: c.url,
      isVolume: c.isVolume,
    }));
  } catch (err) {
    toast(`加入书架失败：${errorText(err)}`, "warning", 6000);
  } finally {
    adding.value = false;
  }
}

async function refreshToc() {
  const b = book.value;
  const id = b?.id;
  if (!b || !id) return;
  refreshing.value = true;
  try {
    const detail = await api.refreshBook(id);
    book.value = {
      id,
      name: detail.name || b.name,
      author: detail.author || b.author,
      coverUrl: detail.coverUrl || b.coverUrl,
      intro: detail.intro || b.intro,
      kind: detail.kind || b.kind,
      latestChapter: detail.latestChapter || b.latestChapter,
      sourceId: detail.sourceId,
      sourceName: detail.sourceName || b.sourceName,
      readChapterIndex: detail.readChapterIndex,
      readPosition: detail.readPosition,
    };
    const list = await api.listChapters(id);
    chapters.value = list.map((c) => ({
      idx: c.idx,
      title: c.title,
      url: c.url,
      isVolume: c.isVolume,
    }));
    toast(`目录已刷新，共 ${list.length} 章`, "success");
  } catch (err) {
    toast(`刷新失败：${errorText(err)}`, "warning", 6000);
  } finally {
    refreshing.value = false;
  }
}

function startReading() {
  if (!book.value?.id) {
    toast("请先加入书架，再开始阅读", "info");
    return;
  }
  router.push({ path: `/reader/${book.value.id}`, query: { chapter: String(startIndex.value) } });
}

function openChapter(c: ViewChapter) {
  if (c.isVolume) return;
  if (!book.value?.id) {
    toast("请先点击「加入书架」，再选择章节开始阅读", "info");
    return;
  }
  router.push({ path: `/reader/${book.value.id}`, query: { chapter: String(c.idx) } });
}

function goBack() {
  if (window.history.length > 1) router.back();
  else router.push("/bookshelf");
}

onMounted(load);
watch(
  () => route.fullPath,
  () => {
    if (route.name === "book") load();
  },
);
</script>

<template>
  <section class="page">
    <header class="page-head">
      <div>
        <h1 class="page-title">书籍详情</h1>
        <p class="page-sub">
          {{ inShelf ? "已加入书架 · 阅读进度会自动保存" : "来自书源的实时详情，加入书架后即可开始阅读" }}
        </p>
      </div>
      <div class="page-actions">
        <button class="btn" @click="goBack">返回</button>
        <button v-if="inShelf" class="btn" :disabled="refreshing" @click="refreshToc">
          {{ refreshing ? "刷新中…" : "刷新目录" }}
        </button>
        <button v-if="!inShelf && book" class="btn btn-primary" :disabled="adding" @click="addToShelf">
          {{ adding ? "正在解析详情与目录…" : "加入书架" }}
        </button>
        <button v-if="inShelf" class="btn btn-primary" @click="startReading">开始阅读</button>
      </div>
    </header>

    <div v-if="loading" class="card">
      <div class="empty">
        <p class="empty-desc">正在从书源获取书籍详情与目录，请稍候…</p>
      </div>
    </div>

    <div v-else-if="error" class="card">
      <div class="empty">
        <h3 class="empty-title">加载失败</h3>
        <p class="empty-desc">{{ error }}</p>
        <div class="row" style="margin-top: 16px">
          <button class="btn btn-primary" @click="load">重试</button>
          <button class="btn" @click="goBack">返回</button>
        </div>
      </div>
    </div>

    <template v-else-if="book">
      <div class="card info-card">
        <div class="cover">
          <span>{{ (book.name || "书").slice(0, 1) }}</span>
          <img
            v-if="book.coverUrl"
            :src="book.coverUrl"
            :alt="book.name"
            referrerpolicy="no-referrer"
            @error="(e) => ((e.target as HTMLImageElement).style.display = 'none')"
          />
        </div>
        <div class="info-main">
          <h2 class="book-title">{{ book.name || "（书源未解析出书名）" }}</h2>
          <div class="info-line">
            <span class="muted">{{ book.author || "佚名" }}</span>
            <span v-if="book.sourceName" class="tag">书源：{{ book.sourceName }}</span>
            <span v-if="book.kind" class="tag accent">{{ book.kind }}</span>
          </div>
          <div v-if="book.latestChapter" class="info-line">
            <span class="tag ok">最新：{{ book.latestChapter }}</span>
          </div>
          <p class="intro">{{ book.intro || "（暂无简介）" }}</p>
          <div v-if="inShelf && realChapters.length > 0" class="read-hint faint">
            已读至第 {{ book.readChapterIndex + 1 }} 章 · 共 {{ realChapters.length }} 章
          </div>
        </div>
      </div>

      <div class="card chapters-card">
        <div class="chapters-head">
          <div class="section-title" style="margin: 0">目录</div>
          <span class="faint">共 {{ chapters.length }} 项{{ realChapters.length !== chapters.length ? `（含 ${chapters.length - realChapters.length} 个分卷）` : "" }}</span>
        </div>
        <div v-if="chapters.length === 0" class="empty" style="padding: 40px 20px">
          <p class="empty-desc">目录为空，书源的目录规则可能已失效。</p>
        </div>
        <div v-else class="chapter-grid">
          <button
            v-for="c in chapters"
            :key="c.idx"
            class="chapter-item"
            :class="{ 'is-volume': c.isVolume, 'is-current': inShelf && c.idx === book.readChapterIndex }"
            :disabled="c.isVolume"
            @click="openChapter(c)"
          >
            {{ chapterLabel(c) }}
          </button>
        </div>
      </div>
    </template>
  </section>
</template>

<style scoped>
.info-card {
  display: flex;
  gap: 22px;
  padding: 22px;
}

.cover {
  position: relative;
  width: 140px;
  height: 192px;
  flex-shrink: 0;
  border-radius: 12px;
  overflow: hidden;
  background: var(--bg-elev-2);
  display: grid;
  place-items: center;
  font-size: 44px;
  font-weight: 700;
  color: var(--accent);
}

.cover img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.info-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.book-title {
  margin: 0;
  font-size: 21px;
  font-weight: 650;
  line-height: 1.35;
}

.info-line {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  font-size: 13.5px;
}

.intro {
  margin: 4px 0 0;
  font-size: 13.5px;
  line-height: 1.8;
  color: var(--text-2);
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 168px;
  overflow-y: auto;
  user-select: text;
}

.read-hint {
  margin-top: auto;
}

.chapters-card {
  margin-top: 16px;
  overflow: hidden;
}

.chapters-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 14px 18px;
  border-bottom: 1px solid var(--border);
}

.chapter-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
  gap: 2px 10px;
  padding: 10px 12px 16px;
  max-height: 440px;
  overflow-y: auto;
}

.chapter-item {
  text-align: left;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 13px;
  font-family: inherit;
  line-height: 1.5;
  padding: 8px 10px;
  border-radius: 8px;
  cursor: pointer;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.chapter-item:hover {
  background: var(--accent-soft);
  color: var(--accent);
}

.chapter-item.is-volume {
  grid-column: 1 / -1;
  font-weight: 650;
  color: var(--text-2);
  cursor: default;
  padding-top: 14px;
  border-bottom: 1px dashed var(--border);
  border-radius: 0;
}

.chapter-item.is-volume:hover {
  background: transparent;
  color: var(--text-2);
}

.chapter-item.is-current {
  color: var(--accent);
  font-weight: 600;
}
</style>