import { invoke } from "@tauri-apps/api/core";

export interface AppInfo {
  name: string;
  version: string;
  dataDir: string;
  dbPath: string;
  schemaVersion: number;
}

export interface BookSourceSummary {
  id: number;
  name: string;
  url: string;
  groupName: string;
  sourceType: number;
  enabled: boolean;
  updatedAt: number;
}

export interface BookSummary {
  id: number;
  name: string;
  author: string;
  coverUrl: string;
  kind: string;
  bookType: number;
  groupName: string;
  latestChapter: string;
  readChapterIndex: number;
  updatedAt: number;
}

/** 所有后端命令的类型化封装，页面只通过这里访问 Rust。 */
export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  listBookSources: () => invoke<BookSourceSummary[]>("list_book_sources"),
  listBooks: () => invoke<BookSummary[]>("list_books"),
  getSetting: (key: string) => invoke<string | null>("get_setting", { key }),
  setSetting: (key: string, value: string) =>
    invoke<void>("set_setting", { key, value }),
};