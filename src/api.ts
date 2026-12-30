import { invoke, isTauri } from "@tauri-apps/api/core";
import type { MessageCode } from "./i18n";

export type HistoryItem = {
  id: number;
  kind: "text" | "files" | "image";
  /** For files, one name per line; for images, their size in pixels. */
  preview: string;
  /** The preview can be shown with its formatting. */
  rich: boolean;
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
  /** 0 keeps everything. */
  limit: number;
  diskBytes: number;
  imageBytes: number;
  shortcut: string;
  shortcutError: MessageCode | null;
  monitorError: MessageCode | null;
  autoPaste: boolean;
  keepFormat: boolean;
  pasteAvailable: boolean;
  pasteNotice: MessageCode | null;
  autostart: boolean;
  autostartError: MessageCode | null;
};

export const desktop = isTauri();
export const api = {
  status: () => invoke<AppStatus>("get_status"),
  search: (query: string, offset = 0) =>
    invoke<HistoryPage>("search_history", { query, offset }),
  html: (id: number) => invoke<string | null>("get_html", { id }),
  thumbnail: (id: number) => invoke<string | null>("get_thumbnail", { id }),
  copy: (id: number) => invoke<void>("copy_item", { id }),
  pick: (id: number) => invoke<void>("pick_item", { id }),
  openMain: () => invoke<void>("open_main"),
  quit: () => invoke<void>("quit"),
  pause: (paused: boolean) => invoke<void>("set_paused", { paused }),
  delete: (id: number) => invoke<void>("delete_item", { id }),
  clear: () => invoke<void>("clear_history"),
  limit: (limit: number) => invoke<void>("set_limit", { limit }),
  hide: () => invoke<void>("hide_window"),
  autoPaste: (enabled: boolean) => invoke<void>("set_auto_paste", { enabled }),
  keepFormat: (enabled: boolean) =>
    invoke<void>("set_keep_format", { enabled }),
  requestPastePermission: () => invoke<boolean>("request_paste_permission"),
  autostart: (enabled: boolean) => invoke<void>("set_autostart", { enabled }),
};
