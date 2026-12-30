import { useEffect, useSyncExternalStore } from "react";

// To add a language: translate `zh` into a new object of type `Messages`, then list it in
// `languages`. TypeScript reports anything left untranslated.

const zh = {
  locale: "zh-CN",
  languageName: "中文",

  search: "搜索",
  searchLabel: "搜索剪贴板历史",
  clearSearch: "清除搜索",
  history: "历史记录",
  copy: "复制",
  copyHint: "点击复制",
  copied: "已复制",
  delete: "删除",
  nothingFound: "没有找到相关内容",
  nothingCopied: "还没有复制过内容",
  found: (count: number) => `找到 ${count.toLocaleString()} 条`,
  total: (count: number) => `共 ${count.toLocaleString()} 条`,
  paused: "已暂停记录",
  dismissError: "关闭错误提示",
  previewOnly: "当前是界面预览，请运行桌面版。",

  image: (size: string) => `图片 ${size}`,
  listSeparator: "、",
  justNow: "刚刚",
  minutesAgo: (count: number) => `${count} 分钟前`,
  hoursAgo: (count: number) => `${count} 小时前`,

  clear: "清空",
  clearTitle: (count: number) => `清空全部 ${count.toLocaleString()} 条记录？`,
  clearWarning: "此操作无法撤销。",
  clearConfirm: "确认清空",
  cancel: "取消",

  open: "打开 Clipb",
  pasteAfterPicking: "选中后自动粘贴",
  pause: "暂停记录",
  resume: "继续记录",
  quit: "退出 Clipb",
  permissionNeeded: "自动粘贴需要授权",
  grant: "去授权",

  settings: "设置",
  closeSettings: "关闭设置",
  language: "语言 / Language",
  systemLanguage: "跟随系统",
  recording: "记录剪贴板",
  autostart: "开机启动",
  autostartHint: "在后台静默启动，不弹窗口",
  autoPaste: "自动粘贴",
  autoPasteHint: "点图标弹出的列表中选一条，直接粘贴到原来的输入框",
  permissionHint:
    "在打开的系统设置页中启用 Clipb；列表里没有就点 + 添加。更新 Clipb 后需重新授权。",
  richText: "富文本",
  richTextHint:
    "保留文字的字体、颜色等格式，粘贴时一起带上；关闭后只复制纯文字",
  shortcut: "打开快捷键",

  limit: "保留条数",
  limitCustom: "自定义",
  limitCustomLabel: "自定义条数",
  limitNever: "永不删除",
  save: "保存",
  limitWarning: (count: number) =>
    `会立即删除最旧的 ${count.toLocaleString()} 条`,
  limitConfirm: "删除并保存",
  usage: (size: string) => `现在约占 ${size}`,
  usageWithImages: (size: string, images: string) =>
    `现在约占 ${size}（其中图片 ${images}）`,
  usageGrows: (usage: string) => `${usage}，会随记录一直增加。`,
  usageWhenFull: (usage: string, size: string) =>
    `${usage}，按目前的平均大小，存满约 ${size}。`,
  usageOnly: (usage: string) => `${usage}。`,
  usageFreed: "删除记录后会立即释放空间。",

  scope: "保存范围",
  scopeItems: [
    "文字：单条最多 1 MB，超出不记录",
    "图片：单张最多 50 MB，超出不记录",
    "文件：只记位置，原文件移动或删除后无法再复制",
    "同时含文字和图片时（如表格），只保存文字",
    "格式：单条超过 5 MB 时只保留文字",
  ],
  privacy:
    "文字、图片和文件位置只保存在本机，未加密；复制敏感内容前可先关闭记录。",

  // Codes sent by the backend, see src-tauri/src/message.rs.
  messages: {
    internalError: "后台状态异常，请退出并重新打开 Clipb",
    databaseError: "无法访问本地历史数据库，请检查磁盘空间或重新启动应用",
    autostartUnknown: "无法读取开机启动状态，可在系统登录项中手动检查",
    autostartFailed: "无法修改开机启动设置，请重试",
    shortcutTaken: "快捷键被其他应用占用，可点击 Clipb 图标打开",
    queryTooLong: "搜索条件过长",
    invalidLimit: "不支持的保留条数",
    itemDeleted: "这条历史已被删除",
    fileMissing: "原文件已移动或删除，无法复制",
    clipboardBusy: "剪贴板暂时被占用，请再试一次",
    clipboardRetrying: "剪贴板暂时不可读取，正在自动重试",
    windowError: "无法收起窗口",
    pasteNoTarget: "已复制；请在目标输入框中手动粘贴",
    pasteNoInput: "已复制；未检测到可编辑的输入框，可手动粘贴",
    pasteFocusChanged: "已复制；输入窗口已切换，请手动粘贴",
    pasteNoPermission: "已复制；自动粘贴需要先授权",
    pasteFailed: "已复制；自动粘贴没有成功，请手动粘贴",
  },
};

export type Messages = typeof zh;
export type MessageCode = keyof Messages["messages"];

const items = (count: number) =>
  `${count.toLocaleString()} ${count === 1 ? "item" : "items"}`;

const en: Messages = {
  locale: "en-US",
  languageName: "English",

  search: "Search",
  searchLabel: "Search clipboard history",
  clearSearch: "Clear search",
  history: "History",
  copy: "Copy",
  copyHint: "Click to copy",
  copied: "Copied",
  delete: "Delete",
  nothingFound: "No matches",
  nothingCopied: "Nothing copied yet",
  found: (count) => `${items(count)} found`,
  total: items,
  paused: "Recording paused",
  dismissError: "Dismiss error",
  previewOnly: "This is an interface preview. Run the desktop app instead.",

  image: (size) => `Image ${size}`,
  listSeparator: ", ",
  justNow: "Just now",
  minutesAgo: (count) => `${count} min ago`,
  hoursAgo: (count) => `${count} hr ago`,

  clear: "Clear all",
  clearTitle: (count) =>
    count === 1 ? "Delete the only item?" : `Delete all ${items(count)}?`,
  clearWarning: "This can’t be undone.",
  clearConfirm: "Delete all",
  cancel: "Cancel",

  open: "Open Clipb",
  pasteAfterPicking: "Paste after picking",
  pause: "Pause recording",
  resume: "Resume recording",
  quit: "Quit Clipb",
  permissionNeeded: "Auto-paste needs permission",
  grant: "Allow",

  settings: "Settings",
  closeSettings: "Close settings",
  language: "Language",
  systemLanguage: "Same as system",
  recording: "Record clipboard",
  autostart: "Launch at login",
  autostartHint: "Starts quietly in the background, without a window",
  autoPaste: "Auto-paste",
  autoPasteHint:
    "Pick an item from the icon’s list to paste it right where you were typing",
  permissionHint:
    "Turn on Clipb on the settings page that opens, or add it with + if it isn’t listed. Needed again after each Clipb update.",
  richText: "Rich text",
  richTextHint:
    "Keeps fonts, colors and other formatting when you paste. Turn off to copy plain text only",
  shortcut: "Shortcut to open",

  limit: "Items to keep",
  limitCustom: "Custom",
  limitCustomLabel: "Custom number of items",
  limitNever: "Never delete",
  save: "Save",
  limitWarning: (count) => `Deletes the oldest ${items(count)} right away`,
  limitConfirm: "Delete and save",
  usage: (size) => `Using about ${size}`,
  usageWithImages: (size, images) =>
    `Using about ${size} (${images} for images)`,
  usageGrows: (usage) => `${usage}, growing as you copy.`,
  usageWhenFull: (usage, size) =>
    `${usage}, or about ${size} when full at the current average size.`,
  usageOnly: (usage) => `${usage}.`,
  usageFreed: "Deleting items frees the space immediately.",

  scope: "What gets saved",
  scopeItems: [
    "Text: up to 1 MB per item; longer text is skipped",
    "Images: up to 50 MB each; larger ones are skipped",
    "Files: only their location, so moved or deleted files can’t be copied again",
    "Text and image together (such as table cells): only the text",
    "Formatting: dropped above 5 MB, keeping the text",
  ],
  privacy:
    "Text, images and file locations stay on this computer, unencrypted. Turn off recording before copying anything sensitive.",

  messages: {
    internalError: "Something went wrong. Quit and reopen Clipb",
    databaseError:
      "Can’t access the local history. Check your disk space or restart Clipb",
    autostartUnknown:
      "Can’t tell whether launch at login is on. Check your system’s login items",
    autostartFailed: "Couldn’t change launch at login. Try again",
    shortcutTaken:
      "Another app is using the shortcut. Click the Clipb icon to open it instead",
    queryTooLong: "The search is too long",
    invalidLimit: "That number of items isn’t supported",
    itemDeleted: "This item has been deleted",
    fileMissing: "Can’t copy: the original file was moved or deleted",
    clipboardBusy: "The clipboard is busy. Try again",
    clipboardRetrying: "Can’t read the clipboard right now. Retrying",
    windowError: "Couldn’t hide the window",
    pasteNoTarget: "Copied. Paste it yourself where you need it",
    pasteNoInput: "Copied. No text field found, so paste it yourself",
    pasteFocusChanged:
      "Copied. The active window changed, so paste it yourself",
    pasteNoPermission: "Copied. Auto-paste needs permission first",
    pasteFailed: "Copied. Auto-paste didn’t work, so paste it yourself",
  },
};

export const languages = { zh, en };
export type Language = keyof typeof languages;

const STORAGE_KEY = "clipb.language";
const listeners = new Set<() => void>();

/** `null` follows the system. */
export function chosenLanguage(): Language | null {
  const value = localStorage.getItem(STORAGE_KEY);
  return value !== null && Object.hasOwn(languages, value)
    ? (value as Language)
    : null;
}

export function chooseLanguage(language: Language | null) {
  if (language) localStorage.setItem(STORAGE_KEY, language);
  else localStorage.removeItem(STORAGE_KEY);
  listeners.forEach((listener) => listener());
}

function systemLanguage(): Language {
  for (const tag of navigator.languages) {
    const base = tag.toLowerCase().split("-")[0];
    if (Object.hasOwn(languages, base)) return base as Language;
  }
  return "en";
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  // Fires in the other window when the language is changed in this one.
  window.addEventListener("storage", listener);
  return () => {
    listeners.delete(listener);
    window.removeEventListener("storage", listener);
  };
}

export function useMessages(): Messages {
  const language = useSyncExternalStore(
    subscribe,
    () => chosenLanguage() ?? systemLanguage(),
  );
  const messages = languages[language];
  useEffect(() => {
    document.documentElement.lang = messages.locale;
  }, [messages]);
  return messages;
}

/** Translates a backend code; anything unexpected is shown as it came. */
export function describe(t: Messages, code: string) {
  return Object.hasOwn(t.messages, code)
    ? t.messages[code as MessageCode]
    : code;
}

export function relativeTime(t: Messages, time: number) {
  const seconds = Math.max(0, (Date.now() - time) / 1000);
  if (seconds < 60) return t.justNow;
  if (seconds < 3600) return t.minutesAgo(Math.floor(seconds / 60));
  if (seconds < 86400) return t.hoursAgo(Math.floor(seconds / 3600));
  return new Date(time).toLocaleDateString(t.locale, {
    month: "short",
    day: "numeric",
  });
}
