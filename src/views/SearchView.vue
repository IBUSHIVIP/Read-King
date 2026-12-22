<script setup lang="ts">
import { onMounted, ref } from "vue";
import { api } from "../api";
import { toast } from "../composables/toast";

const keyword = ref("");
const totalSources = ref(0);
const enabledSources = ref(0);

async function loadSources() {
  try {
    const list = await api.listBookSources();
    totalSources.value = list.length;
    enabledSources.value = list.filter((s) => s.enabled).length;
  } catch {
    // 统计失败不影响页面展示
  }
}

function submit() {
  if (!keyword.value.trim()) {
    toast("请先输入书名或作者");
    return;
  }
  toast("搜索功能将在书源规则引擎完成后开放");
}

onMounted(loadSources);
</script>

<template>
  <section class="page">
    <header class="page-head">
      <div>
        <h1 class="page-title">搜索</h1>
        <p class="page-sub">多书源并行搜索，按书名与作者合并结果</p>
      </div>
    </header>

    <div class="card search-card">
      <form class="search-bar" @submit.prevent="submit">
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
        <button class="btn btn-primary search-btn" type="submit">搜索</button>
      </form>

      <div class="search-meta">
        <span class="tag">已启用书源 {{ enabledSources }} 个</span>
        <span class="tag">书源总数 {{ totalSources }} 个</span>
        <span class="tag accent">规则引擎开发中</span>
      </div>
    </div>

    <div class="card" style="margin-top: 16px">
      <div class="empty">
        <div class="empty-art">
          <svg viewBox="0 0 24 24" width="44" height="44" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>
        </div>
        <h3 class="empty-title">搜索结果会显示在这里</h3>
        <p class="empty-desc">
          当前版本已完成界面与数据层骨架。书源规则引擎完成后，这里将支持多书源并发搜索、结果合并去重与一键加入书架。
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

.search-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 14px;
}
</style>