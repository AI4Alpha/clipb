import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronRight,
  Clipboard,
  ClipboardList,
  Copy,
  FileText,
  History,
  Keyboard,
  Link,
  LoaderCircle,
  Pause,
  Play,
  Search,
  Settings2,
  ShieldCheck,
  Trash2,
  X,
  AlertCircle,
  Code2,
  CornerDownLeft,
} from "lucide-react";
import {
  api,
  desktop,
  type AppStatus,
  type HistoryItem,
  type HistoryPage,
} from "./api";

const mac = /Mac/i.test(navigator.platform);
const shortcutLabel = mac ? "⌘ ⇧ V" : "Ctrl Shift V";
const emptyPage: HistoryPage = { items: [], total: 0, hasMore: false };

function relativeTime(time: number) {
  const seconds = Math.max(0, (Date.now() - time) / 1000);
  if (seconds < 60) return "刚刚";
  if (seconds < 3600) return `${Math.floor(seconds / 60)} 分钟前`;
  if (seconds < 86400) return `${Math.floor(seconds / 3600)} 小时前`;
  return new Date(time).toLocaleDateString("zh-CN", {
    month: "short",
    day: "numeric",
  });
}

function contentKind(text: string) {
  if (/^https?:\/\/\S+\s*$/.test(text))
    return { label: "链接", Icon: Link, className: "link" };
  if (
    /^(\s*(const |let |import |function |def |class |SELECT |\{|<\w))|=>/.test(
      text,
    )
  )
    return { label: "代码", Icon: Code2, className: "code" };
  return { label: "文本", Icon: FileText, className: "text" };
}

function Highlight({ text, query }: { text: string; query: string }) {
  const position = query
    ? text.toLocaleLowerCase().indexOf(query.toLocaleLowerCase())
    : -1;
  if (position < 0) return <>{text}</>;
  return (
    <>
      {text.slice(0, position)}
      <mark>{text.slice(position, position + query.length)}</mark>
      {text.slice(position + query.length)}
    </>
  );
}

export default function App() {
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [query, setQuery] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [page, setPage] = useState<HistoryPage>(emptyPage);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [content, setContent] = useState<string | null>(null);
  const [loading, setLoading] = useState(desktop);
  const [moreLoading, setMoreLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [settings, setSettings] = useState(false);
  const [clearConfirm, setClearConfirm] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState("");
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [revision, setRevision] = useState(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const settingsRef = useRef<HTMLDialogElement>(null);
  const clearRef = useRef<HTMLDialogElement>(null);
  const requestRef = useRef(0);
  const queryRef = useRef(debouncedQuery);
  const selected = page.items.find((item) => item.id === selectedId);
  const searchPending = loading || query !== debouncedQuery;

  const refresh = useCallback(() => setRevision((value) => value + 1), []);
  const report = useCallback((err: unknown) => setError(String(err)), []);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedQuery(query), 150);
    return () => window.clearTimeout(timer);
  }, [query]);

  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    const subscriptions = [
      listen("history-changed", refresh),
      listen("focus-search", () => {
        searchRef.current?.focus();
        searchRef.current?.select();
        refresh();
      }),
      listen<string>("app-error", (event) => report(event.payload)),
    ];
    const cleanups: (() => void)[] = [];
    subscriptions.forEach((subscription) => {
      subscription
        .then((unlisten) => {
          if (disposed) unlisten();
          else cleanups.push(unlisten);
        })
        .catch(report);
    });
    const onFocus = () => refresh();
    window.addEventListener("focus", onFocus);
    return () => {
      disposed = true;
      cleanups.forEach((unlisten) => unlisten());
      window.removeEventListener("focus", onFocus);
    };
  }, [refresh, report]);

  useEffect(() => {
    if (!desktop) return;
    const request = ++requestRef.current;
    const changedQuery = queryRef.current !== debouncedQuery;
    queryRef.current = debouncedQuery;
    setLoading(true);
    setMoreLoading(false);
    Promise.all([api.search(debouncedQuery), api.status()])
      .then(([result, nextStatus]) => {
        if (request !== requestRef.current) return;
        setPage(result);
        setStatus(nextStatus);
        setSelectedId((current) =>
          !changedQuery && result.items.some((item) => item.id === current)
            ? current
            : (result.items[0]?.id ?? null),
        );
      })
      .catch((err) => {
        if (request === requestRef.current) report(err);
      })
      .finally(() => {
        if (request === requestRef.current) setLoading(false);
      });
    return () => {
      requestRef.current++;
    };
  }, [debouncedQuery, revision, report]);

  useEffect(() => {
    setContent(null);
    if (selectedId === null || !desktop) return;
    let cancelled = false;
    api
      .content(selectedId)
      .then((text) => {
        if (!cancelled) setContent(text);
      })
      .catch((err) => {
        if (!cancelled) report(err);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedId, report]);

  useEffect(() => {
    document
      .querySelector(`[data-history-id="${selectedId}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [selectedId]);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => {
      setToast("");
      setCopiedId(null);
    }, 2200);
    return () => window.clearTimeout(timer);
  }, [toast, copiedId]);

  useEffect(() => {
    if (settings) settingsRef.current?.showModal();
    else settingsRef.current?.close();
  }, [settings]);
  useEffect(() => {
    if (clearConfirm) clearRef.current?.showModal();
    else clearRef.current?.close();
  }, [clearConfirm]);

  const act = useCallback(
    async (action: () => Promise<void>) => {
      setBusy(true);
      try {
        await action();
        refresh();
      } catch (err) {
        report(err);
      } finally {
        setBusy(false);
      }
    },
    [refresh, report],
  );

  const copy = useCallback(
    async (id: number) => {
      await act(async () => {
        await api.copy(id);
        setCopiedId(id);
        setToast(`已复制，按 ${mac ? "⌘ V" : "Ctrl V"} 粘贴`);
      });
    },
    [act],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (settings || clearConfirm || event.isComposing) return;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
      if (event.key === "Escape") {
        if (query) setQuery("");
        else if (desktop) api.hide().catch(report);
      }
      const target = event.target as HTMLElement;
      const inSearch = target === searchRef.current;
      const inList = !!target.closest('[role="listbox"]');
      if (!inSearch && !inList) return;
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const index = page.items.findIndex((item) => item.id === selectedId);
        const next = Math.max(
          0,
          Math.min(
            page.items.length - 1,
            index + (event.key === "ArrowDown" ? 1 : -1),
          ),
        );
        if (page.items[next]) setSelectedId(page.items[next].id);
      }
      if (
        event.key === "Enter" &&
        selectedId !== null &&
        !busy &&
        !searchPending
      ) {
        event.preventDefault();
        void copy(selectedId);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    page.items,
    selectedId,
    query,
    settings,
    clearConfirm,
    busy,
    searchPending,
    copy,
    report,
  ]);

  async function loadMore() {
    const request = requestRef.current;
    setMoreLoading(true);
    try {
      const next = await api.search(debouncedQuery, page.items.length);
      if (request === requestRef.current)
        setPage((current) => ({
          ...next,
          items: [...current.items, ...next.items],
        }));
    } catch (err) {
      report(err);
    } finally {
      if (request === requestRef.current) setMoreLoading(false);
    }
  }

  const kind = contentKind(selected?.preview ?? "");

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-icon">
            <Clipboard size={23} strokeWidth={1.8} />
          </span>
          <span>
            clipb<span className="brand-dot">.</span>
          </span>
        </div>
        <div className="workspace-label">你的复制，随时找回</div>
        <nav aria-label="主导航">
          <button
            className="nav-item active"
            onClick={() => {
              setQuery("");
              searchRef.current?.focus();
            }}
          >
            <History size={17} />
            <span>全部历史</span>
            <span className="nav-count">{status?.total ?? 0}</span>
          </button>
        </nav>
        <div className="sidebar-spacer" />
        <div className="shortcut-card">
          <Keyboard size={19} />
          <span>随时唤起 Clipb</span>
          <kbd>{shortcutLabel}</kbd>
        </div>
        <button
          className="nav-item settings-button"
          onClick={() => setSettings(true)}
        >
          <Settings2 size={17} />
          偏好设置
        </button>
        <div className="local-note">
          <ShieldCheck size={14} />
          <span>只在本机，安心留存</span>
        </div>
        <div className="sidebar-version">
          CLIPB <span>0.1.0</span>
        </div>
      </aside>

      <main className="main">
        <header className="page-header">
          <div>
            <div className="eyebrow">A LITTLE MEMORY FOR YOUR DAY</div>
            <h1>
              剪贴板历史<span className="heading-dot">.</span>
            </h1>
            <p>留住每一次复制，让灵感和信息随手可得。</p>
          </div>
          <button
            className={`capture-status ${status?.paused ? "paused" : ""}`}
            disabled={!status || busy}
            onClick={() => void act(() => api.pause(!status?.paused))}
            title={status?.paused ? "继续记录剪贴板" : "暂停记录剪贴板"}
          >
            <span className="status-dot" />
            {!desktop
              ? "桌面版专属"
              : !status
                ? "正在连接"
                : status.paused
                  ? "已暂停记录"
                  : "正在记录"}
            {status?.paused ? <Play size={13} /> : <Pause size={13} />}
          </button>
        </header>

        {!desktop && (
          <div className="notice">
            <AlertCircle size={17} />
            <span>当前是界面预览。请运行桌面版以启用后台监听和本地历史。</span>
          </div>
        )}
        {(status?.shortcutError || status?.monitorError) && (
          <div className="notice">
            <AlertCircle size={17} />
            <span>{status.shortcutError || status.monitorError}</span>
          </div>
        )}
        {error && (
          <div className="notice error" role="alert">
            <AlertCircle size={17} />
            <span>{error}</span>
            <button aria-label="关闭错误提示" onClick={() => setError(null)}>
              <X size={15} />
            </button>
            <button
              onClick={() => {
                setError(null);
                refresh();
              }}
            >
              重试
            </button>
          </div>
        )}

        <section className="history-panel" aria-label="剪贴板历史">
          <div className="search-bar">
            <Search size={20} />
            <input
              ref={searchRef}
              autoFocus
              type="search"
              aria-label="搜索剪贴板历史"
              placeholder="搜索复制过的内容…"
              value={query}
              maxLength={1024}
              onChange={(event) => setQuery(event.target.value)}
            />
            {query ? (
              <button
                className="icon-button"
                aria-label="清除搜索"
                onClick={() => setQuery("")}
              >
                <X size={17} />
              </button>
            ) : (
              <kbd>{mac ? "⌘" : "Ctrl"} F</kbd>
            )}
          </div>
          <div className="panel-meta">
            <span>
              {debouncedQuery ? "搜索结果" : "最近复制"}
              <span className="result-count">{page.total} 条</span>
              {loading && <LoaderCircle className="spin" size={13} />}
            </span>
            <span>最近使用优先</span>
          </div>
          {page.items.length > 0 ? (
            <div className="history-content">
              <div
                className="history-list"
                role="listbox"
                tabIndex={0}
                aria-label="历史记录"
                aria-activedescendant={
                  selectedId === null ? undefined : `history-${selectedId}`
                }
              >
                {page.items.map((item) => {
                  const itemKind = contentKind(item.preview);
                  return (
                    <div
                      key={item.id}
                      id={`history-${item.id}`}
                      data-history-id={item.id}
                      role="option"
                      aria-selected={selectedId === item.id}
                      className={`history-item ${selectedId === item.id ? "selected" : ""}`}
                      onClick={() => setSelectedId(item.id)}
                      onDoubleClick={() => {
                        if (!busy && !searchPending) void copy(item.id);
                      }}
                    >
                      <div className={`item-icon ${itemKind.className}`}>
                        <itemKind.Icon size={17} />
                      </div>
                      <div className="item-body">
                        <div className="item-preview">
                          <Highlight
                            text={item.preview.trim()}
                            query={debouncedQuery}
                          />
                        </div>
                        <div className="item-meta">
                          <span>{itemKind.label}</span>
                          <span className="tiny-dot">·</span>
                          <span>{relativeTime(item.updatedAt)}</span>
                          <span className="item-length">
                            {item.charCount.toLocaleString()} 字符
                          </span>
                        </div>
                      </div>
                      <ChevronRight className="item-chevron" size={15} />
                    </div>
                  );
                })}
                {page.hasMore && (
                  <button
                    className="load-more"
                    disabled={moreLoading || loading}
                    onClick={() => void loadMore()}
                  >
                    {moreLoading ? "正在加载…" : "加载更多历史"}
                    <ArrowDown size={14} />
                  </button>
                )}
                {!page.hasMore && (
                  <div className="list-end">— 已显示全部历史 —</div>
                )}
              </div>
              <aside className="preview-pane" aria-label="内容预览">
                <div className="preview-heading">
                  <span>内容预览</span>
                  <span className={`type-badge ${kind.className}`}>
                    <kind.Icon size={12} />
                    {kind.label}
                  </span>
                </div>
                <div className="preview-content">
                  {content === null ? (
                    <div className="preview-loading">
                      <LoaderCircle className="spin" size={20} />
                    </div>
                  ) : (
                    <pre>{content}</pre>
                  )}
                </div>
                <div className="preview-details">
                  <span>{selected?.charCount.toLocaleString()} 字符</span>
                  <span>
                    {selected
                      ? new Date(selected.updatedAt).toLocaleString("zh-CN", {
                          month: "2-digit",
                          day: "2-digit",
                          hour: "2-digit",
                          minute: "2-digit",
                          hour12: false,
                        })
                      : ""}
                  </span>
                </div>
                <div className="preview-actions">
                  <button
                    className="primary-button"
                    disabled={selectedId === null || busy || searchPending}
                    onClick={() => {
                      if (selectedId !== null) void copy(selectedId);
                    }}
                  >
                    {copiedId === selectedId ? (
                      <Check size={16} />
                    ) : (
                      <Copy size={16} />
                    )}
                    {copiedId === selectedId ? "已复制" : "复制内容"}
                    <kbd>↵</kbd>
                  </button>
                  <button
                    className="delete-button"
                    title="删除这条历史"
                    aria-label="删除这条历史"
                    disabled={selectedId === null || busy}
                    onClick={() => {
                      if (selectedId !== null)
                        void act(() => api.delete(selectedId));
                    }}
                  >
                    <Trash2 size={17} />
                  </button>
                </div>
              </aside>
            </div>
          ) : (
            <div className="empty-state">
              <div className="empty-art">
                <ClipboardList size={38} strokeWidth={1.3} />
                <span>
                  <Search size={17} />
                </span>
              </div>
              <h2>
                {loading
                  ? "正在读取历史…"
                  : debouncedQuery
                    ? "没有找到相关内容"
                    : "你的下一次复制，从这里开始"}
              </h2>
              <p>
                {debouncedQuery
                  ? "换个关键词试试，支持搜索完整内容。"
                  : status?.paused
                    ? "当前已暂停。继续记录后，新复制的文本会出现在这里。"
                    : "复制一段文字、链接或代码，Clipb 会帮你记住。"}
              </p>
              {debouncedQuery ? (
                <button className="text-button" onClick={() => setQuery("")}>
                  查看全部历史 <ChevronRight size={14} />
                </button>
              ) : (
                <span className="empty-hint">
                  <kbd>{mac ? "⌘" : "Ctrl"} C</kbd>
                  <span>复制</span>
                  <span className="hint-arrow">→</span>
                  <span>自动留存</span>
                </span>
              )}
            </div>
          )}
          <footer className="panel-footer">
            <div>
              <span>
                <kbd>
                  <ArrowUp size={10} />
                </kbd>
                <kbd>
                  <ArrowDown size={10} />
                </kbd>
                选择
              </span>
              <span>
                <kbd>
                  <CornerDownLeft size={10} />
                </kbd>
                复制
              </span>
              <span>
                <kbd>esc</kbd>收起
              </span>
            </div>
            <span>
              <ShieldCheck size={12} />
              本地保存
            </span>
          </footer>
        </section>
        <footer className="page-footer">
          <span>一点小记忆，多一点从容。</span>
          <button
            disabled={!status?.total || busy}
            onClick={() => setClearConfirm(true)}
          >
            <Trash2 size={13} />
            清空历史
          </button>
        </footer>
      </main>

      <dialog
        ref={settingsRef}
        className="modal"
        onCancel={() => setSettings(false)}
        onClose={() => setSettings(false)}
        onClick={(event) => {
          if (event.target === event.currentTarget) setSettings(false);
        }}
      >
        <div className="modal-inner">
          <div className="modal-heading">
            <div>
              <span className="eyebrow">MAKE IT YOURS</span>
              <h2>偏好设置</h2>
            </div>
            <button
              className="icon-button"
              aria-label="关闭设置"
              onClick={() => setSettings(false)}
            >
              <X size={19} />
            </button>
          </div>
          <div className="setting-row">
            <div>
              <strong>后台记录</strong>
              <p>关闭窗口后继续保存新复制的文本。</p>
            </div>
            <button
              className={`toggle ${status && !status.paused ? "on" : ""}`}
              role="switch"
              aria-checked={status ? !status.paused : false}
              aria-label="后台记录"
              disabled={!status || busy}
              onClick={() => void act(() => api.pause(!status?.paused))}
            >
              <span />
            </button>
          </div>
          <div className="setting-row">
            <div>
              <strong>保留历史</strong>
              <p>超出上限时，自动删除最旧的记录。</p>
            </div>
            <select
              aria-label="保留历史条数"
              value={status?.limit ?? 5000}
              disabled={!status || busy}
              onChange={(event) => {
                const limit = Number(event.target.value);
                void act(() => api.limit(limit));
              }}
            >
              {[500, 1000, 5000, 10000].map((limit) => (
                <option key={limit} value={limit}>
                  {limit.toLocaleString()} 条
                </option>
              ))}
            </select>
          </div>
          <div className="setting-row">
            <div>
              <strong>唤起快捷键</strong>
              <p>在其他应用里也能打开搜索。</p>
            </div>
            <kbd className="shortcut-key">{shortcutLabel}</kbd>
          </div>
          <div className="setting-row">
            <div>
              <strong>菜单栏选中后自动粘贴</strong>
              <p>
                图标菜单显示最近 100 条，点击复制到剪贴板。
                <br />
                开启后，还会粘贴到原来聚焦的输入框。
              </p>
            </div>
            <button
              className={`toggle ${status?.autoPaste ? "on" : ""}`}
              role="switch"
              aria-label="菜单栏选中后自动粘贴"
              aria-checked={status?.autoPaste ?? false}
              disabled={!status || busy}
              onClick={() => void act(() => api.autoPaste(!status?.autoPaste))}
            >
              <span />
            </button>
          </div>
          {mac && status?.autoPaste && !status.pasteAvailable && (
            <div className="paste-permission">
              <p>自动粘贴需要辅助功能权限。未授权时，点击菜单条目仍可复制。</p>
              <button
                className="secondary-button"
                disabled={busy}
                onClick={() =>
                  void act(async () => {
                    const allowed = await api.requestPastePermission();
                    setToast(
                      allowed
                        ? "自动粘贴权限已就绪"
                        : "请在系统设置 → 隐私与安全性 → 辅助功能中允许 Clipb",
                    );
                  })
                }
              >
                允许自动粘贴…
              </button>
            </div>
          )}
          {status?.pasteNotice && (
            <p className="settings-footnote" role="status">
              {status.pasteNotice}
            </p>
          )}
          <div className="privacy-box">
            <ShieldCheck size={20} />
            <div>
              <strong>你的内容，留在你的电脑</strong>
              <p>
                纯文本历史只保存在本机，不上传。内容未加密；复制敏感信息前可暂停记录。单条最多保存
                1 MB。
              </p>
            </div>
          </div>
          <p className="settings-footnote">
            关闭窗口会收起到菜单栏 /
            托盘；彻底退出请使用托盘菜单。没有可编辑的输入框、焦点已切换或权限不足时，仅复制，不自动粘贴。当前版本不含开机自启和跨设备同步。
          </p>
        </div>
      </dialog>

      <dialog
        ref={clearRef}
        className="modal small"
        onCancel={() => setClearConfirm(false)}
        onClose={() => setClearConfirm(false)}
      >
        <div className="modal-inner">
          <div className="confirm-icon">
            <Trash2 size={23} />
          </div>
          <h2>清空全部历史？</h2>
          <p className="confirm-description">
            将删除本机保存的 {status?.total ?? 0}{" "}
            条记录，此操作无法撤销。系统剪贴板里的当前内容不会改变。
          </p>
          <div className="confirm-actions">
            <button
              className="secondary-button"
              disabled={busy}
              onClick={() => setClearConfirm(false)}
            >
              取消
            </button>
            <button
              className="danger-button"
              disabled={busy}
              onClick={() =>
                void act(async () => {
                  await api.clear();
                  setClearConfirm(false);
                  setToast("历史已清空");
                })
              }
            >
              确认清空
            </button>
          </div>
        </div>
      </dialog>

      {toast && (
        <div className="toast" role="status">
          <Check size={16} />
          {toast}
        </div>
      )}
    </div>
  );
}
