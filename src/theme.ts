import { ref } from "vue";
import { api } from "./api";

export type ThemeMode = "system" | "light" | "dark";

export const themeMode = ref<ThemeMode>("system");

const media = window.matchMedia("(prefers-color-scheme: dark)");

export function applyTheme() {
  const isDark =
    themeMode.value === "dark" ||
    (themeMode.value === "system" && media.matches);
  document.documentElement.dataset.theme = isDark ? "dark" : "light";
  // 同步 Windows 原生标题栏（软件名称所在的一行）的明暗外观
  void api.setWindowTheme(isDark ? "dark" : "light").catch(() => {});
}

export async function initTheme() {
  try {
    const saved = await api.getSetting("theme");
    if (saved === "light" || saved === "dark" || saved === "system") {
      themeMode.value = saved;
    }
  } catch {
    // 数据库不可用时退回到默认主题
  }
  applyTheme();
  media.addEventListener("change", applyTheme);
}

export async function setTheme(mode: ThemeMode) {
  themeMode.value = mode;
  applyTheme();
  try {
    await api.setSetting("theme", mode);
  } catch (err) {
    console.error("保存主题失败", err);
  }
}