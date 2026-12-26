import { invoke } from "@tauri-apps/api/core";

export interface AppInfo {
  name: string;
  version: string;
  dataDir: string;
  dbPath: string;
  schemaVersion: number;
  buildCommit: string;
  exePath: string;
}

export interface UpdateResult {
  status: "success" | "failed" | string;
  message: string;
}

export interface UpdateInfo {
  available: boolean;
  currentVersion: string;
  currentCommit: string;
  latestVersion: string;
  latestCommit: string;
  publishedAt: string;
  notes: string;
  downloadUrl: string;
  size: number;
  sha256: string;
}

export interface UpdateProgress {
  downloaded: number;
  total: number;
  percent: number;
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

export interface ImportOutcome {
  total: number;
  imported: number;
  updated: number;
  skipped: number;
}

export interface SearchBook {
  name: string;
  author: string;
  bookUrl: string;
  coverUrl: string;
  intro: string;
  kind: string;
  lastChapter: string;
  wordCount: string;
}

export interface BookInfo {
  name: string;
  author: string;
  coverUrl: string;
  intro: string;
  kind: string;
  latestChapter: string;
  tocUrl: string;
  bookUrl: string;
}

export interface TocChapter {
  title: string;
  url: string;
  isVolume: boolean;
}

export interface RemoteBookDetail {
  info: BookInfo;
  chapters: TocChapter[];
}

export interface SwitchCandidate {
  sourceId: number;
  sourceName: string;
  book: SearchBook;
}

export interface ChapterSummary {
  idx: number;
  title: string;
  url: string;
  isVolume: boolean;
  cached: boolean;
}

export interface BookDetailRow {
  id: number;
  name: string;
  author: string;
  coverUrl: string;
  intro: string;
  kind: string;
  bookUrl: string;
  sourceId: number | null;
  sourceName: string;
  latestChapter: string;
  readChapterIndex: number;
  readPosition: number;
  updatedAt: number;
}

export interface ChapterRow {
  idx: number;
  title: string;
  url: string;
  cached: boolean;
  content: string | null;
}

/** 所有后端命令的类型化封装，页面只通过这里访问 Rust。 */
export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  installUpdate: (url: string, sha256?: string | null, size?: number | null) =>
    invoke<boolean>("install_update", {
      url,
      sha256: sha256 ?? null,
      size: size ?? null,
    }),
  takeUpdateResult: () => invoke<UpdateResult | null>("take_update_result"),
  getAutostart: () => invoke<boolean>("get_autostart"),
  setAutostart: (enabled: boolean) => invoke<boolean>("set_autostart", { enabled }),
  setWindowTheme: (mode: "light" | "dark" | "system") =>
    invoke<void>("set_window_theme", { mode }),
  listBookSources: () => invoke<BookSourceSummary[]>("list_book_sources"),
  listBooks: () => invoke<BookSummary[]>("list_books"),
  getSetting: (key: string) => invoke<string | null>("get_setting", { key }),
  setSetting: (key: string, value: string) =>
    invoke<void>("set_setting", { key, value }),

  // 书源管理
  importBookSources: (text: string) =>
    invoke<ImportOutcome>("import_book_sources", { text }),
  setBookSourceEnabled: (id: number, enabled: boolean) =>
    invoke<boolean>("set_book_source_enabled", { id, enabled }),
  deleteBookSource: (id: number) => invoke<boolean>("delete_book_source", { id }),

  // 书源链路：搜索 / 详情 / 加入书架
  searchBook: (sourceId: number, keyword: string) =>
    invoke<SearchBook[]>("search_book", { sourceId, keyword }),
  fetchBookDetail: (sourceId: number, bookUrl: string) =>
    invoke<RemoteBookDetail>("fetch_book_detail", { sourceId, bookUrl }),
  addToShelf: (
    sourceId: number,
    bookUrl: string,
    name?: string | null,
    author?: string | null,
  ) =>
    invoke<number>("add_to_shelf", {
      sourceId,
      bookUrl,
      name: name ?? null,
      author: author ?? null,
    }),
  refreshBook: (bookId: number) => invoke<BookDetailRow>("refresh_book", { bookId }),
  switchBookSource: (
    bookId: number,
    sourceId: number,
    bookUrl: string,
    name?: string | null,
    author?: string | null,
    coverUrl?: string | null,
    intro?: string | null,
    kind?: string | null,
    latestChapter?: string | null,
  ) =>
    invoke<BookDetailRow>("switch_book_source", {
      bookId,
      sourceId,
      bookUrl,
      name: name ?? null,
      author: author ?? null,
      coverUrl: coverUrl ?? null,
      intro: intro ?? null,
      kind: kind ?? null,
      latestChapter: latestChapter ?? null,
    }),

  // 书架 / 目录 / 正文 / 进度
  getBookDetail: (bookId: number) =>
    invoke<BookDetailRow | null>("get_book_detail", { bookId }),
  listChapters: (bookId: number) =>
    invoke<ChapterSummary[]>("list_chapters", { bookId }),
  getChapterContent: (bookId: number, idx: number) =>
    invoke<ChapterRow>("get_chapter_content", { bookId, idx }),
  updateReadProgress: (bookId: number, chapterIndex: number, position: number) =>
    invoke<boolean>("update_read_progress", { bookId, chapterIndex, position }),
  deleteBook: (bookId: number) => invoke<boolean>("delete_book", { bookId }),
};