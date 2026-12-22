import { createRouter, createWebHashHistory } from "vue-router";
import BookshelfView from "./views/BookshelfView.vue";
import SearchView from "./views/SearchView.vue";
import ExploreView from "./views/ExploreView.vue";
import BookSourceView from "./views/BookSourceView.vue";
import SettingsView from "./views/SettingsView.vue";
import BookDetailView from "./views/BookDetailView.vue";
import ReaderView from "./views/ReaderView.vue";

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", redirect: "/bookshelf" },
    { path: "/bookshelf", name: "bookshelf", component: BookshelfView, meta: { title: "书架" } },
    { path: "/search", name: "search", component: SearchView, meta: { title: "搜索" } },
    { path: "/book", name: "book", component: BookDetailView, meta: { title: "书籍详情" } },
    { path: "/reader/:bookId", name: "reader", component: ReaderView, meta: { title: "阅读" } },
    { path: "/explore", name: "explore", component: ExploreView, meta: { title: "发现" } },
    { path: "/sources", name: "sources", component: BookSourceView, meta: { title: "书源管理" } },
    { path: "/settings", name: "settings", component: SettingsView, meta: { title: "设置" } },
  ],
});