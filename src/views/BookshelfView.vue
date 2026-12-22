<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useRouter } from "vue-router";
import { api, type BookSummary } from "../api";
import { toast } from "../composables/toast";
import ConfirmDialog from "../components/ConfirmDialog.vue";

const router = useRouter();
const books = ref<BookSummary[]>([]);
const loading = ref(true);
const busyId = ref<number | null>(null);
const pendingDelete = ref<BookSummary | null>(null);
const deleting = ref(false);

async function refresh() {
  loading.value = true;
  try {
    books.value = await api.listBooks();
  } catch (err) {
    toast(`读取书架失败：${err}`, "warning");
  } finally {
    loading.value = false;
  }
}

function openBook(b: BookSummary) {
  router.push({ path: `/reader/${b.id}` });
}

function openDetail(b: BookSummary) {
  router.push({ path: "/book", query: { id: String(b.id) } });
}

async function refreshBook(b: BookSummary) {
  if (busyId.value) return;
  busyId.value = b.id;
  try {
    await api.refreshBook(b.id);
    toast(`《${b.name}》目录已更新`, "success");
    await refresh();
  } catch (err) {
    toast(`刷新失败：${err}`, "warning", 5500);
  } finally {
    busyId.value = null;
  }
}

function removeBook(b: BookSummary) {
  if (busyId.value || deleting.value) return;
  pendingDelete.value = b;
}

async function confirmDelete() {
  const b = pendingDelete.value;
  if (!b || deleting.value) return;
  deleting.value = true;
  busyId.value = b.id;
  try {
    await api.deleteBook(b.id);
    pendingDelete.value = null;
    toast(`已删除《${b.name}》`, "success");
    await refresh();
  } catch (err) {
    toast(`删除失败：${err}`, "warning");
  } finally {
    deleting.value = false;
    busyId.value = null;
  }
}

onMounted(refresh);
</script>

<template>
  <section class="page">
    <header class="page-head">
      <div>
        <h1 class="page-title">书架</h1>
        <p class="page-sub">共 {{ books.length }} 本 · 阅读进度自动保存在本机</p>
      </div>
      <div class="page-actions">
        <button class="btn" @click="refresh">刷新</button>
        <button class="btn btn-primary" @click="router.push('/search')">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round">
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>
          去搜索找书
        </button>
      </div>
    </header>

    <div class="card">
      <div v-if="loading" class="empty">
        <p class="empty-desc">正在读取书架…</p>
      </div>

      <div v-else-if="books.length === 0" class="empty">
        <div class="empty-art">
          <svg viewBox="0 0 24 24" width="44" height="44" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <path d="M2 4h6a4 4 0 0 1 4 4v13a3 3 0 0 0-3-3H2z" />
            <path d="M22 4h-6a4 4 0 0 0-4 4v13a3 3 0 0 1 3-3h7z" />
          </svg>
        </div>
        <h3 class="empty-title">书架还空着</h3>
        <p class="empty-desc">
          到「搜索」页输入书名，找到想看的书后点击「加入书架」，就可以在这里开始阅读了。
        </p>
        <div style="margin-top: 18px">
          <button class="btn btn-primary" @click="router.push('/search')">去搜索</button>
        </div>
      </div>

      <div v-else class="book-grid">
        <article v-for="book in books" :key="book.id" class="book-card" @click="openBook(book)">
          <div class="book-cover">
            <span>{{ book.name.slice(0, 1) }}</span>
            <img
              v-if="book.coverUrl"
              :src="book.coverUrl"
              :alt="book.name"
              referrerpolicy="no-referrer"
              loading="lazy"
              @error="(e) => ((e.target as HTMLImageElement).style.display = 'none')"
            />
          </div>
          <div class="book-meta">
            <div class="book-name" :title="book.name">{{ book.name }}</div>
            <div class="faint author-line">{{ book.author || "佚名" }}</div>
            <div v-if="book.latestChapter" class="faint chapter-line" :title="book.latestChapter">
              最新：{{ book.latestChapter }}
            </div>
            <div class="faint progress-line">
              {{ book.readChapterIndex > 0 ? `已读至第 ${book.readChapterIndex + 1} 章` : "尚未开始阅读" }}
            </div>
          </div>
          <div class="book-actions" @click.stop>
            <button
              class="btn btn-sm"
              :disabled="busyId === book.id"
              @click="refreshBook(book)"
            >
              {{ busyId === book.id ? "处理中…" : "刷新" }}
            </button>
            <button class="btn btn-sm" @click="openDetail(book)">详情</button>
            <button
              class="btn btn-sm danger"
              :disabled="busyId === book.id"
              @click="removeBook(book)"
            >
              删除
            </button>
          </div>
        </article>
      </div>
    </div>

    <ConfirmDialog
      :open="pendingDelete !== null"
      title="删除书籍"
      :message="pendingDelete ? `确定要从书架删除《${pendingDelete.name}》吗？` : ''"
      confirm-text="删除"
      cancel-text="取消"
      danger
      :busy="deleting"
      @confirm="confirmDelete"
      @cancel="pendingDelete = null"
    >
      <p v-if="pendingDelete" class="faint" style="font-size: 12.5px">
        将同时清除这本书在本机的目录缓存和阅读进度，此操作无法撤销。
      </p>
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.book-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
  gap: 22px 20px;
  padding: 24px;
}

.book-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  cursor: pointer;
  border-radius: 12px;
  padding: 6px;
  margin: -6px;
  transition: background 0.15s ease;
}

.book-card:hover {
  background: var(--bg-elev-2);
}

.book-cover {
  position: relative;
  aspect-ratio: 3 / 4;
  border-radius: 10px;
  background: var(--bg-elev-2);
  display: grid;
  place-items: center;
  overflow: hidden;
  font-size: 30px;
  font-weight: 700;
  color: var(--accent);
  box-shadow: 0 6px 18px rgba(15, 110, 95, 0.12);
}

.book-cover img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.book-meta {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.book-name {
  font-size: 13.5px;
  font-weight: 650;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.author-line,
.chapter-line {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.progress-line {
  color: var(--accent);
}

.book-actions {
  display: flex;
  gap: 6px;
  opacity: 0;
  transition: opacity 0.15s ease;
}

.book-card:hover .book-actions,
.book-card:focus-within .book-actions {
  opacity: 1;
}

.btn-sm {
  height: 26px;
  padding: 0 8px;
  font-size: 12px;
  border-radius: 7px;
  flex: 1;
  min-width: 0;
}

.btn.danger:hover {
  color: #c0392b;
  background: rgba(192, 57, 43, 0.1);
}

.btn:disabled {
  opacity: 0.55;
  cursor: default;
}
</style>