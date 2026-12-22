<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { api, type BookSourceSummary, type SearchBook, type SwitchCandidate } from "../api";

interface RankedCandidate extends SwitchCandidate {
  key: string;
  rank: number;
  order: number;
}

const props = withDefaults(
  defineProps<{
    open: boolean;
    bookName: string;
    author?: string;
    currentSourceId?: number | null;
    currentBookUrl?: string;
    switchingKey?: string | null;
  }>(),
  { author: "", currentSourceId: null, currentBookUrl: "", switchingKey: null }
);

const emit = defineEmits<{
  (e: "close"): void;
  (e: "select", candidate: SwitchCandidate): void;
}>();

const scope = ref<"100" | "200" | "all">("100");
const searching = ref(false);
const done = ref(0);
const total = ref(0);
const failedCount = ref(0);
const candidates = ref<RankedCandidate[]>([]);
const searchError = ref("");
const showAll = ref(false);
const searchedKeyword = ref("");
const searchedAuthorHint = ref("");
let searchSeq = 0;

const progressPct = computed(() =>
  total.value > 0 ? Math.round((done.value / total.value) * 100) : 0
);
const matchedCount = computed(() => candidates.value.filter((c) => c.rank < 4).length);
const mismatchCount = computed(() => candidates.value.filter((c) => c.rank >= 4).length);
const visibleCandidates = computed(() => {
  const list = showAll.value ? candidates.value : candidates.value.filter((c) => c.rank < 4);
  return [...list].sort((a, b) => a.rank - b.rank || a.order - b.order);
});

function normalize(s: string): string {
  return s
    .toLowerCase()
    .replace(/[\s《》〈〉【】\[\]()（）「」『』·.。,，、:：;；!！?？'"“”‘’\-—_~～]/g, "");
}

function rankBook(book: SearchBook, qTitle: string, qAuthor: string): { rank: number; matched: boolean } {
  const bn = normalize(book.name);
  const ba = normalize(book.author);
  if (qTitle) {
    if (bn === qTitle) return { rank: 0, matched: true };
    if (bn.startsWith(qTitle)) return { rank: 1, matched: true };
    if (bn.includes(qTitle) || (bn && qTitle.includes(bn))) return { rank: 2, matched: true };
  }
  if (qAuthor && ba && (ba === qAuthor || ba.includes(qAuthor) || qAuthor.includes(ba))) {
    return { rank: 3, matched: true };
  }
  return { rank: 4, matched: false };
}

function errorText(err: unknown): string {
  return typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
}

function stopWorkers() {
  searchSeq++;
  searching.value = false;
}

async function startSearch() {
  const kw = props.bookName.trim() || props.author.trim();
  if (!kw) {
    searchError.value = "当前书籍缺少书名和作者，无法自动搜索可换书源";
    candidates.value = [];
    total.value = 0;
    done.value = 0;
    return;
  }
  stopWorkers();
  const seq = ++searchSeq;
  searchedKeyword.value = kw;
  searchedAuthorHint.value = normalize(props.author.trim());
  searching.value = true;
  done.value = 0;
  total.value = 0;
  failedCount.value = 0;
  candidates.value = [];
  searchError.value = "";
  showAll.value = false;

  let list: BookSourceSummary[] = [];
  try {
    const all = await api.listBookSources();
    list = all.filter((s) => s.enabled && s.sourceType === 0);
  } catch (err) {
    if (seq === searchSeq) {
      searching.value = false;
      searchError.value = `读取书源失败：${errorText(err)}`;
    }
    return;
  }
  if (seq !== searchSeq) return;
  if (list.length === 0) {
    searching.value = false;
    searchError.value = "还没有启用的文本类书源，请先到「书源管理」导入并启用书源";
    return;
  }
  const limit = scope.value === "all" ? list.length : Math.min(list.length, Number(scope.value));
  list = list.slice(0, limit);
  total.value = list.length;
  let cursor = 0;
  let order = 0;
  const seen = new Set<string>();
  const qTitle = normalize(props.bookName.trim());
  const qAuthor = normalize(props.author.trim());

  const worker = async () => {
    while (seq === searchSeq) {
      const i = cursor++;
      if (i >= list.length) return;
      const s = list[i];
      try {
        const books = await api.searchBook(s.id, kw);
        if (seq !== searchSeq) return;
        for (const b of books) {
          const key = `${s.id}|${b.bookUrl}`;
          if (seen.has(key)) continue;
          seen.add(key);
          const { rank } = rankBook(b, qTitle, qAuthor);
          candidates.value.push({ key, sourceId: s.id, sourceName: s.name, book: b, rank, order: order++ });
        }
      } catch {
        if (seq !== searchSeq) return;
        failedCount.value += 1;
      } finally {
        if (seq === searchSeq) done.value += 1;
      }
    }
  };

  await Promise.all(Array.from({ length: Math.min(8, list.length) }, () => worker()));
  if (seq === searchSeq) {
    searching.value = false;
  }
}

function stopSearch() {
  stopWorkers();
}

function retry() {
  startSearch();
}

function close() {
  if (props.switchingKey) return;
  emit("close");
}

function choose(c: RankedCandidate) {
  if (props.switchingKey) return;
  if (c.sourceId === props.currentSourceId && c.book.bookUrl === props.currentBookUrl) return;
  emit("select", { sourceId: c.sourceId, sourceName: c.sourceName, book: c.book });
}

function onKeydown(e: KeyboardEvent) {
  if (!props.open) return;
  if (e.key === "Escape") {
    e.preventDefault();
    close();
  }
}

watch(
  () => props.open,
  (isOpen) => {
    if (isOpen) {
      showAll.value = false;
      startSearch();
    } else {
      stopWorkers();
      candidates.value = [];
      searchError.value = "";
      done.value = 0;
      total.value = 0;
    }
  }
);

watch(scope, () => {
  if (props.open && !props.switchingKey) startSearch();
});

onMounted(() => window.addEventListener("keydown", onKeydown));
onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown);
  stopWorkers();
});
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="modal-mask" @click.self="close">
      <div class="modal switch-modal" role="dialog" aria-modal="true">
        <div class="switch-head">
          <div>
            <h3 style="margin-bottom: 4px">更换书源</h3>
            <p style="margin: 0">
              为《{{ bookName || "未命名" }}》<span v-if="author">（{{ author }}）</span>同时搜索已启用的文本书源，挑选可用的一源后即可切换。
            </p>
          </div>
          <button class="switch-close" title="关闭" :disabled="!!switchingKey" @click="close">×</button>
        </div>

        <div class="switch-toolbar">
          <label class="scope-label">
            搜索范围
            <select v-model="scope" class="scope-select" :disabled="searching || !!switchingKey">
              <option value="100">前 100 个文本源（较快）</option>
              <option value="200">前 200 个文本源</option>
              <option value="all">全部文本源（较慢）</option>
            </select>
          </label>
          <div class="toolbar-actions">
            <button v-if="searching" class="btn btn-sm" @click="stopSearch">停止搜索</button>
            <button v-else class="btn btn-sm" :disabled="!!switchingKey" @click="retry">重新搜索</button>
          </div>
        </div>

        <div class="switch-progress">
          <div class="progress-line">
            <span v-if="searchError">{{ searchError }}</span>
            <span v-else-if="searching">
              正在搜索「{{ searchedKeyword }}」… {{ done }} / {{ total }} 个书源已响应，匹配 {{ matchedCount }} 条
            </span>
            <span v-else>
              搜索完成：{{ done }} / {{ total }} 个书源已响应，匹配 {{ matchedCount }} 条{{ failedCount > 0 ? `，失败 ${failedCount} 个` : "" }}
            </span>
            <span v-if="total > 0" class="faint">{{ progressPct }}%</span>
          </div>
          <div v-if="total > 0" class="progress-track">
            <div class="progress-fill" :style="{ width: progressPct + '%' }" />
          </div>
        </div>

        <div class="switch-list">
          <div v-if="searchError" class="switch-empty">
            <p>{{ searchError }}</p>
          </div>
          <div v-else-if="visibleCandidates.length === 0 && searching" class="switch-empty">
            <p>正在等待书源返回结果…符合条件的书源会实时出现在这里，可随时点击切换。</p>
          </div>
          <div v-else-if="visibleCandidates.length === 0" class="switch-empty">
            <p>
              没有找到匹配「{{ searchedKeyword }}」的可用书源。
              <template v-if="mismatchCount > 0">
                但有 {{ mismatchCount }} 条书名/作者不一致的结果，可勾选下方「显示不同名结果」查看。
              </template>
              <template v-else>
                可以尝试「前 200 个文本源」或「全部文本源」，或者到书源管理确认书源是否可用。
              </template>
            </p>
          </div>
          <div
            v-for="c in visibleCandidates"
            :key="c.key"
            class="switch-item"
            :class="{
              'is-current': c.sourceId === currentSourceId && c.book.bookUrl === currentBookUrl,
              'is-mismatch': c.rank >= 4,
            }"
          >
            <div class="item-main">
              <div class="item-title-row">
                <span class="item-source">{{ c.sourceName }}</span>
                <span v-if="c.rank === 0" class="tag ok">同名</span>
                <span v-else-if="c.rank === 1" class="tag ok">相近</span>
                <span v-else-if="c.rank === 2 || c.rank === 3" class="tag accent">可能相关</span>
                <span v-else class="tag">不同名</span>
                <span
                  v-if="c.sourceId === currentSourceId && c.book.bookUrl === currentBookUrl"
                  class="tag accent"
                >当前书源</span>
              </div>
              <div class="item-book">
                <span class="item-name">{{ c.book.name || "（未解析出书名）" }}</span>
                <span class="muted">{{ c.book.author || "佚名" }}</span>
              </div>
              <div v-if="c.book.kind || c.book.lastChapter || c.book.wordCount" class="item-tags">
                <span v-if="c.book.kind" class="tag accent">{{ c.book.kind.split("、").slice(0, 2).join(" · ") }}</span>
                <span v-if="c.book.lastChapter" class="tag">最新：{{ c.book.lastChapter }}</span>
                <span v-if="c.book.wordCount" class="tag">{{ c.book.wordCount }}</span>
              </div>
              <p v-if="c.book.intro" class="item-intro">{{ c.book.intro }}</p>
            </div>
            <div class="item-action">
              <button
                class="btn btn-primary btn-sm"
                :disabled="
                  !!switchingKey ||
                  (c.sourceId === currentSourceId && c.book.bookUrl === currentBookUrl)
                "
                @click="choose(c)"
              >
                <template v-if="switchingKey === c.key">切换中…</template>
                <template v-else-if="c.sourceId === currentSourceId && c.book.bookUrl === currentBookUrl">当前书源</template>
                <template v-else>切换到此源</template>
              </button>
            </div>
          </div>
        </div>

        <div class="switch-foot">
          <label v-if="mismatchCount > 0" class="show-all">
            <input v-model="showAll" type="checkbox" :disabled="!!switchingKey" />
            显示不同名/不同作者的结果（{{ mismatchCount }} 条）
          </label>
          <span v-else class="faint" style="font-size: 12.5px">
            已过滤书名和作者都不一致的结果，避免切到别的书。
          </span>
          <button class="btn" :disabled="!!switchingKey" @click="close">关闭</button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.switch-modal {
  width: 760px;
  max-width: calc(100vw - 48px);
  max-height: calc(100vh - 70px);
  padding: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.switch-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 14px;
  padding: 20px 22px 14px;
  border-bottom: 1px solid var(--border);
}

.switch-close {
  flex-shrink: 0;
  width: 30px;
  height: 30px;
  border: none;
  border-radius: 8px;
  background: transparent;
  color: var(--text-2);
  font-size: 22px;
  line-height: 1;
  cursor: pointer;
}

.switch-close:hover:not(:disabled) {
  background: var(--bg-elev-2);
  color: var(--text);
}

.switch-close:disabled {
  opacity: 0.4;
  cursor: default;
}

.switch-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 22px 0;
}

.scope-label {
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

.toolbar-actions {
  display: flex;
  gap: 8px;
}

.btn-sm {
  height: 30px;
  padding: 0 12px;
  font-size: 12.5px;
  border-radius: 8px;
  white-space: nowrap;
}

.switch-progress {
  padding: 12px 22px 10px;
}

.progress-line {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  font-size: 12.5px;
  color: var(--text-2);
  margin-bottom: 8px;
}

.progress-track {
  height: 5px;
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

.switch-list {
  flex: 1;
  min-height: 160px;
  overflow-y: auto;
  border-top: 1px solid var(--border);
  border-bottom: 1px solid var(--border);
  background: var(--bg);
}

.switch-empty {
  padding: 42px 26px;
  text-align: center;
  color: var(--text-2);
  font-size: 13px;
  line-height: 1.8;
}

.switch-empty p {
  margin: 0;
}

.switch-item {
  display: flex;
  gap: 14px;
  padding: 14px 22px;
  border-bottom: 1px solid var(--border);
}

.switch-item:last-child {
  border-bottom: none;
}

.switch-item.is-current {
  background: var(--accent-soft);
}

.switch-item.is-mismatch {
  opacity: 0.78;
}

.item-main {
  flex: 1;
  min-width: 0;
}

.item-title-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.item-source {
  font-size: 13px;
  font-weight: 650;
  color: var(--text);
}

.item-book {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 10px;
  margin-top: 5px;
  font-size: 13.5px;
}

.item-name {
  font-weight: 600;
  color: var(--text);
}

.item-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 6px;
}

.item-tags .tag {
  max-width: 320px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.item-intro {
  margin: 6px 0 0;
  font-size: 12px;
  line-height: 1.6;
  color: var(--text-3);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.item-action {
  flex-shrink: 0;
  display: flex;
  align-items: center;
}

.switch-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 12px 22px;
  background: var(--bg-elev);
}

.show-all {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 12.5px;
  color: var(--text-2);
  cursor: pointer;
}
</style>