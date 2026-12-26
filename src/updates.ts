import { reactive } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api, type UpdateInfo, type UpdateProgress } from "./api";
import { toast } from "./composables/toast";

let unlistenProgress: (() => void) | null = null;

async function ensureProgressListener() {
  if (unlistenProgress) return;
  unlistenProgress = await listen<UpdateProgress>("update-progress", (event) => {
    updateStore.progress = event.payload;
  });
}

export const updateStore = reactive({
  info: null as UpdateInfo | null,
  checking: false,
  checked: false,
  installing: false,
  error: "",
  progress: { downloaded: 0, total: 0, percent: 0 } as UpdateProgress,

  async check(silent = false) {
    if (this.checking || this.installing) return this.info;
    this.checking = true;
    this.error = "";
    try {
      const info = await api.checkUpdate();
      this.info = info;
      this.checked = true;
      if (!silent) {
        toast(
          info.available
            ? "发现新版本，可在设置页一键更新"
            : "当前已是最新版本",
          "success"
        );
      }
      return info;
    } catch (err) {
      if (!silent) {
        this.error = String(err);
        toast(`检查更新失败：${this.error}`, "warning", 5000);
      } else {
        // 静默检查失败（如离线）不打扰用户，也不在设置页展示红色报错
        this.error = "";
      }
      return null;
    } finally {
      this.checking = false;
    }
  },

  async install() {
    if (!this.info?.available || this.installing) return;
    this.installing = true;
    this.error = "";
    this.progress = { downloaded: 0, total: this.info.size || 0, percent: 0 };
    try {
      await ensureProgressListener();
      await api.installUpdate(
        this.info.downloadUrl,
        this.info.sha256 || null,
        this.info.size || null
      );
      toast("更新安装包已下载并通过校验，软件即将退出并自动覆盖当前安装目录", "success", 4000);
    } catch (err) {
      this.error = String(err);
      this.installing = false;
      toast(`更新失败：${this.error}`, "warning", 5500);
    }
  },
});