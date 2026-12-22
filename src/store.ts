import { reactive } from "vue";
import { api, type AppInfo } from "./api";

export const appStore = reactive({
  info: null as AppInfo | null,
  ready: false,
  async init() {
    try {
      this.info = await api.appInfo();
    } catch (err) {
      console.error("读取应用信息失败", err);
    } finally {
      this.ready = true;
    }
  },
});