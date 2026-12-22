<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api, type BookSummary } from "../api";
import { toast } from "../composables/toast";

const books = ref<BookSummary[]>([]);
const loading = ref(true);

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

function openImportLocal() {
  toast("本地书导入功能将在后续版本开放");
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
        <button class="btn btn-primary" @click="openImportLocal">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
            <path d="M12 5v14M5 12h14" />
          </svg>
          导入本地书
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
          搜索与书源功能完成后，在「搜索」页找到想看的书，加入书架即可在这里开始阅读。
        </p>
      </div>

      <div v-else class="book-grid">
        <article v-for="book in books" :key="book.id" class="book-card">
          <div class="book-cover">
            <img v-if="book.coverUrl" :src="book.coverUrl" :alt="book.name" />
            <span v-else>{{ book.name.slice(0, 1) }}</span>
          </div>
          <div class="book-meta">
            <div class="book-name">{{ book.name }}</div>
            <div class="faint">{{ book.author || "佚名" }}</div>
          </div>
        </article>
      </div>
    </div>
  </section>
</template>

<style scoped>
.book-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: 20px;
  padding: 24px;
}

.book-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.book-cover {
  aspect-ratio: 3 / 4;
  border-radius: 10px;
  background: var(--bg-elev-2);
  display: grid;
  place-items: center;
  overflow: hidden;
  font-size: 28px;
  font-weight: 700;
  color: var(--accent);
}

.book-cover img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.book-name {
  font-size: 13.5px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>