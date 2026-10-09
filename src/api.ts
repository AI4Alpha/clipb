import { invoke, isTauri } from "@tauri-apps/api/core";

export type HistoryItem = {
  id: number;
  preview: string;
  updatedAt: number;
  charCount: number;
};
export type HistoryPage = {
  items: HistoryItem[];
  total: number;
  hasMore: boolean;
};
export type AppStatus = {
  paused: boolean;
  total: number;
  limit: number;
  shortcut: string;
  shortcutError: string | null;
  monitorError: string | null;
  autoPaste: boolean;
  pasteAvailable: boolean;
  pasteNotice: string | null;
};

export const desktop = isTauri();
export const api = {
  status: () => invoke<AppStatus>("get_status"),
  search: (query: string, offset = 0) =>
    invoke<HistoryPage>("search_history", { query, offset }),
  content: (id: number) => invoke<string>("get_content", { id }),
  copy: (id: number) => invoke<void>("copy_item", { id }),
  pause: (paused: boolean) => invoke<void>("set_paused", { paused }),
  delete: (id: number) => invoke<void>("delete_item", { id }),
  clear: () => invoke<void>("clear_history"),
  limit: (limit: number) => invoke<void>("set_limit", { limit }),
  hide: () => invoke<void>("hide_window"),
  autoPaste: (enabled: boolean) => invoke<void>("set_auto_paste", { enabled }),
  requestPastePermission: () => invoke<boolean>("request_paste_permission"),
};
