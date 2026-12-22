<script setup lang="ts">
const planned = [
  { title: "分类书海", desc: "读取书源 exploreUrl 中的分类与分页规则" },
  { title: "榜单排行", desc: "按书源提供的榜单入口浏览热门书籍" },
  { title: "一键加入书架", desc: "在发现页直接查看详情并加入书架" },
];
</script>

<template>
  <section class="page">
    <header class="page-head">
      <div>
        <h1 class="page-title">发现</h1>
        <p class="page-sub">根据各书源的发现规则浏览分类与榜单</p>
      </div>
    </header>

    <div class="card">
      <div class="empty">
        <div class="empty-art">
          <svg viewBox="0 0 24 24" width="44" height="44" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
            <circle cx="12" cy="12" r="9" />
            <path d="m15.5 8.5-2 5-5 2 2-5z" />
          </svg>
        </div>
        <h3 class="empty-title">发现页待书源就绪</h3>
        <p class="empty-desc">
          完成书源导入与规则引擎后，这里会按书源的发现规则展示分类和榜单。
        </p>
      </div>
    </div>

    <div class="planned-row">
      <div v-for="item in planned" :key="item.title" class="card planned-card">
        <div class="section-title">{{ item.title }}</div>
        <div class="muted planned-desc">{{ item.desc }}</div>
        <span class="tag" style="margin-top: 12px">待开发</span>
      </div>
    </div>
  </section>
</template>

<style scoped>
.planned-row {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 14px;
  margin-top: 16px;
}

.planned-card {
  padding: 18px 20px;
}

.planned-desc {
  font-size: 12.5px;
  line-height: 1.65;
}
</style>