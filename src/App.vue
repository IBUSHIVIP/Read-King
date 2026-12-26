<script setup lang="ts">
import { onMounted } from "vue";
import { RouterLink, RouterView } from "vue-router";
import ToastHost from "./components/ToastHost.vue";
import { api } from "./api";
import { toast } from "./composables/toast";
import { appStore } from "./store";
import { initTheme } from "./theme";
import { updateStore } from "./updates";

onMounted(async () => {
  await appStore.init();
  await initTheme();
  try {
    const result = await api.takeUpdateResult();
    if (result?.status === "failed") {
      toast(
        `上次应用内更新未完成：${result.message || "请重新尝试更新"}`,
        "warning",
        8000
      );
    } else if (result?.status === "success") {
      toast(result.message || "已更新到最新版本", "success", 3500);
    }
  } catch (err) {
    console.warn("读取更新结果失败", err);
  }
  // 启动后静默检查是否有新构建，有更新时在「设置」导航上显示提示
  void updateStore.check(true);
});

const navItems = [
  { to: "/bookshelf", label: "书架", icon: "book" },
  { to: "/search", label: "搜索", icon: "search" },
  { to: "/explore", label: "发现", icon: "compass" },
  { to: "/sources", label: "书源管理", icon: "database" },
  { to: "/settings", label: "设置", icon: "settings" },
] as const;
</script>

<template>
  <div class="app-shell">
    <aside class="sidebar">
      <div class="brand">
        <div class="brand-mark">
          <img src="/readking.svg" alt="Read King" draggable="false" />
        </div>
        <div class="brand-text">
          <div class="brand-name">Read King</div>
          <div class="brand-sub">本地小说阅读器</div>
        </div>
      </div>

      <nav class="nav">
        <RouterLink
          v-for="item in navItems"
          :key="item.to"
          :to="item.to"
          class="nav-item"
          active-class="is-active"
        >
          <svg v-if="item.icon === 'book'" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <path d="M2 4h6a4 4 0 0 1 4 4v13a3 3 0 0 0-3-3H2z" />
            <path d="M22 4h-6a4 4 0 0 0-4 4v13a3 3 0 0 1 3-3h7z" />
          </svg>
          <svg v-else-if="item.icon === 'search'" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>
          <svg v-else-if="item.icon === 'compass'" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="9" />
            <path d="m15.5 8.5-2 5-5 2 2-5z" />
          </svg>
          <svg v-else-if="item.icon === 'database'" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <ellipse cx="12" cy="5" rx="8" ry="3" />
            <path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5" />
            <path d="M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3" />
          </svg>
          <svg v-else viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="3" />
            <path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.87-.34 1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09a1.7 1.7 0 0 0-1.11-1.55 1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.7 1.7 0 0 0 .34-1.87 1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09a1.7 1.7 0 0 0 1.55-1.11 1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.7 1.7 0 0 0 1.87.34h.01a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.55 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.7 1.7 0 0 0-.34 1.87v.01a1.7 1.7 0 0 0 1.55 1H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.55 1z" />
          </svg>
          <span class="nav-label">{{ item.label }}</span>
          <span
            v-if="item.to === '/settings' && updateStore.info?.available"
            class="nav-update-badge"
            title="有新版本可用"
          >新</span>
        </RouterLink>
      </nav>

      <div class="sidebar-foot">
        <span class="dot" />
        <span>v{{ appStore.info?.version ?? "0.1.1" }} · 预览版</span>
      </div>
    </aside>

    <main class="content">
      <RouterView v-slot="{ Component }">
        <keep-alive include="SearchView">
          <component :is="Component" />
        </keep-alive>
      </RouterView>
    </main>

    <ToastHost />
  </div>
</template>