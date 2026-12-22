<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { api, type BookDetailRow, type ChapterSummary } from "../api";
import { toast } from "../composables/toast";

const FONT_KEY = "readking:reader-font";

const route = useRoute();
const router = useRouter();

const detail = ref<BookDetailRow | null>(null);
const chapters = ref<ChapterSummary[]>([]);
const currentIdx = ref(-1);
const content = ref("");
const loadingBook = ref(true);
const loadingContent = ref(false);
const error = ref("");
const bookError = ref("");
const showToc = ref(false);
const fontSize = ref(clampFont(Number(localStorage.getItem(FONT_KEY)) || 19));
const cache = new Map<number, string>();
const pageEl = ref<HTMLElement | null>(null);
let loadSeq = 0;

const bookId = computed(() => Number(route.params.bookId));
const realChapters = computed(() => chapters.value.filter((c) => !c.isVolume));
const currentPos = computed(() =>
  realChapters.value.findIndex((c) => c.idx === currentIdx.value),
);
const prevChapter = computed(() =>
  currentPos.value > 0 ? realChapters.value[currentPos.value - 1] : null,
);
const nextChapter = computed(() =>
  currentPos.value >= 0 && currentPos.value < realChapters.value.length - 1
    ? realChapters.value[currentPos.value + 1]
    : null,
);
const currentChapter = computed(
  () => chapters.value.find((c) => c.idx === currentIdx.value) ?? null,
);
const paragraphs = computed(() =>
  content.value
    .split(/\n+/)
    .map((s) => s.trim())
    .filter(Boolean),
);

function clampFont(n: number) {
  if (!Number.isFinite(n)) return 19;
  return Math.min(32, Math.max(14, Math.round(n)));
}

function errorText(err: unknown): string {
  return typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
}

function scrollTop() {
  const box = pageEl.value?.closest(".content");
  box?.scrollTo({ top: 0 });
}

function setFont(delta: number) {
  fontSize.value = clampFont(fontSize.value + delta);
  localStorage.setItem(FONT_KEY, String(fontSize.value));
}

function saveProgress(idx: number) {
  if (detail.value) detail.value.readChapterIndex = idx;
  api.updateReadProgress(bookId.value, idx, 0).catch(() => {
    // 进度保存失败不打断阅读
  });
}

async function goChapter(idx: number, syncUrl = true) {
  const seq = ++loadSeq;
  currentIdx.value = idx;
  error.value = "";
  if (syncUrl && Number(route.query.chapter) !== idx) {
    router.replace({ query: { ...route.query, chapter: String(idx) } }).catch(() => {});
  }
  scrollTop();
  const cached = cache.get(idx);
  if (cached !== undefined) {
    content.value = cached;
    loadingContent.value = false;
    saveProgress(idx);
    return;
  }
  loadingContent.value = true;
  content.value = "";
  try {
    const row = await api.getChapterContent(bookId.value, idx);
    if (seq !== loadSeq) return;
    const text = row.content ?? "";
    cache.set(idx, text);
    content.value = text;
    saveProgress(idx);
  } catch (err) {
    if (seq === loadSeq) error.value = errorText(err);
  } finally {
    if (seq === loadSeq) loadingContent.value = false;
  }
}

async function loadBook() {
  loadingBook.value = true;
  bookError.value = "";
  error.value = "";
  cache.clear();
  try {
    const id = bookId.value;
    const d = await api.getBookDetail(id);
    if (!d) throw new Error("书籍不存在，可能已从书架移除");
    detail.value = d;
    const list = await api.listChapters(id);
    chapters.value = list;
    const real = list.filter((c) => !c.isVolume);
    if (real.length === 0) {
      throw new Error("这本书的目录为空，请回到详情页点击「刷新目录」后再试");
    }
    const qIdx = Number(route.query.chapter);
    let target = real.find((c) => c.idx === qIdx)?.idx;
    if (target === undefined) target = real.find((c) => c.idx === d.readChapterIndex)?.idx;
    if (target === undefined) target = real[0].idx;
    await goChapter(target, false);
  } catch (err) {
    bookError.value = errorText(err);
  } finally {
    loadingBook.value = false;
  }
}

function goPrev() {
  const target = prevChapter.value;
  if (!target) {
    toast("已经是第一章了");
    return;
  }
  goChapter(target.idx);
}

function goNext() {
  const target = nextChapter.value;
  if (!target) {
    toast("已经是最后一章了");
    return;
  }
  goChapter(target.idx);
}

function jumpTo(c: ChapterSummary) {
  showToc.value = false;
  if (c.idx !== currentIdx.value) goChapter(c.idx);
}

function backToBook() {
  router.push({ path: "/book", query: { id: String(bookId.value) } });
}

function onKey(e: KeyboardEvent) {
  const target = e.target as HTMLElement | null;
  if (target && ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName)) return;
  if (e.key === "ArrowLeft" || e.key === "PageUp") {
    e.preventDefault();
    goPrev();
  } else if (e.key === "ArrowRight" || e.key === "PageDown") {
    e.preventDefault();
    goNext();
  } else if (e.key === "Escape") {
    showToc.value = false;
  }
}

watch(
  () => route.query.chapter,
  (val) => {
    if (route.name !== "reader") return;
    const idx = Number(val);
    if (Number.isNaN(idx) || idx === currentIdx.value) return;
    if (!chapters.value.some((c) => c.idx === idx && !c.isVolume)) return;
    goChapter(idx, false);
  },
);

watch(
  () => route.params.bookId,
  () => {
    if (route.name === "reader") loadBook();
  },
);

onMounted(() => {
  window.addEventListener("keydown", onKey);
  loadBook();
});

onUnmounted(() => {
  window.removeEventListener("keydown", onKey);
  loadSeq++;
});
</script>

<template>
  <section ref="pageEl" class="page reader-page">
    <div class="card reader-toolbar">
      <div class="tb-left">
        <button class="btn btn-ghost btn-sm" @click="backToBook">← 详情</button>
        <button class="btn btn-sm" @click="showToc = true">目录</button>
      </div>
      <div class="tb-title">
        <span class="tb-book">{{ detail?.name || "阅读" }}</span>
        <span v-if="currentChapter" class="faint tb-chapter">{{ currentChapter.title }}</span>
      </div>
      <div class="tb-right">
        <button class="btn btn-sm" title="减小字号" @click="setFont(-1)">A-</button>
        <span class="faint">{{ fontSize }}px</span>
        <button class="btn btn-sm" title="增大字号" @click="setFont(1)">A+</button>
      </div>
    </div>

    <div v-if="loadingBook" class="card" style="margin-top: 16px">
      <div class="empty">
        <p class="empty-desc">正在打开书籍…</p>
      </div>
    </div>

    <div v-else-if="bookError" class="card" style="margin-top: 16px">
      <div class="empty">
        <h3 class="empty-title">无法打开这本书</h3>
        <p class="empty-desc">{{ bookError }}</p>
        <div class="row" style="margin-top: 16px">
          <button class="btn btn-primary" @click="loadBook">重试</button>
          <button class="btn" @click="backToBook">返回详情</button>
        </div>
      </div>
    </div>

    <article v-else class="card reader-article" :style="{ fontSize: fontSize + 'px' }">
      <h1 class="chapter-title">{{ currentChapter?.title || "" }}</h1>

      <div v-if="error" class="content-error">
        <p>{{ error }}</p>
        <button class="btn btn-primary btn-sm" @click="goChapter(currentIdx, false)">重试加载</button>
      </div>

      <div v-else-if="loadingContent" class="content-loading">
        <p>正在加载本章正文…</p>
      </div>

      <div v-else class="chapter-content">
        <p v-for="(p, i) in paragraphs" :key="i">{{ p }}</p>
        <p v-if="paragraphs.length === 0" class="faint">本章正文为空</p>
      </div>

      <div class="chapter-nav">
        <button class="btn" :disabled="!prevChapter" @click="goPrev">上一章</button>
        <span class="faint nav-pos">{{ currentPos >= 0 ? currentPos + 1 : 0 }} / {{ realChapters.length }}</span>
        <button class="btn" :disabled="!nextChapter" @click="goNext">下一章</button>
      </div>
    </article>

    <transition name="fade">
      <div v-if="showToc" class="toc-mask" @click.self="showToc = false">
        <aside class="toc-panel">
          <div class="toc-head">
            <span class="section-title" style="margin: 0">目录 · {{ realChapters.length }} 章</span>
            <button class="btn btn-ghost btn-sm" @click="showToc = false">关闭</button>
          </div>
          <div class="toc-list">
            <button
              v-for="c in realChapters"
              :key="c.idx"
              class="toc-item"
              :class="{ 'is-current': c.idx === currentIdx }"
              @click="jumpTo(c)"
            >
              {{ c.title }}
            </button>
          </div>
        </aside>
      </div>
    </transition>
  </section>
</template>

<style scoped>
.reader-page {
  max-width: 860px;
}

.reader-toolbar {
  position: sticky;
  top: -30px;
  z-index: 20;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 8px 12px;
  margin-bottom: 14px;
}

.tb-left,
.tb-right {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.tb-title {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: baseline;
  justify-content: center;
  gap: 10px;
  overflow: hidden;
}

.tb-book {
  font-size: 13.5px;
  font-weight: 650;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.tb-chapter {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 260px;
}

.btn-sm {
  height: 30px;
  padding: 0 11px;
  font-size: 12.5px;
  border-radius: 8px;
  white-space: nowrap;
}

.reader-article {
  padding: 34px 46px 30px;
  min-height: 60vh;
}

.chapter-title {
  margin: 0 0 26px;
  text-align: center;
  font-size: 1.45em;
  font-weight: 650;
  line-height: 1.5;
}

.chapter-content {
  line-height: 1.95;
  letter-spacing: 0.2px;
  color: var(--text);
  user-select: text;
  overflow-wrap: break-word;
}

.chapter-content p {
  margin: 0 0 0.85em;
  text-indent: 2em;
}

.content-loading,
.content-error {
  padding: 70px 20px;
  text-align: center;
  color: var(--text-2);
  font-size: 14px;
}

.content-error p {
  margin: 0 0 16px;
  color: var(--warn);
  white-space: pre-wrap;
  word-break: break-word;
}

.chapter-nav {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  margin-top: 34px;
  padding-top: 20px;
  border-top: 1px solid var(--border);
}

.chapter-nav .btn {
  min-width: 104px;
}

.chapter-nav .btn:disabled {
  opacity: 0.45;
  cursor: default;
}

.btn:disabled {
  opacity: 0.55;
  cursor: default;
}

.nav-pos {
  white-space: nowrap;
}

.toc-mask {
  position: fixed;
  inset: 0;
  background: rgba(20, 14, 8, 0.36);
  z-index: 800;
  display: flex;
  justify-content: flex-end;
}

.toc-panel {
  width: 360px;
  max-width: 86vw;
  height: 100%;
  background: var(--bg-elev);
  border-left: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  box-shadow: -12px 0 40px rgba(0, 0, 0, 0.18);
}

.toc-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 16px 16px 12px;
  border-bottom: 1px solid var(--border);
}

.toc-list {
  flex: 1;
  overflow-y: auto;
  padding: 8px;
}

.toc-item {
  display: block;
  width: 100%;
  text-align: left;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 13.5px;
  font-family: inherit;
  line-height: 1.5;
  padding: 9px 10px;
  border-radius: 8px;
  cursor: pointer;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.toc-item:hover {
  background: var(--accent-soft);
  color: var(--accent);
}

.toc-item.is-current {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 650;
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