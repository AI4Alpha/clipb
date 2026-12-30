import { useCallback, useEffect, useRef, useState } from "react";
import { Copy, Search, Settings, Trash2, X } from "lucide-react";
import { api, desktop } from "./api";
import ItemContent from "./ItemContent";
import LimitSetting from "./LimitSetting";
import {
  chooseLanguage,
  chosenLanguage,
  describe,
  languages,
  relativeTime,
  useMessages,
  type Language,
} from "./i18n";
import { mac, useHistory, useTauriEvent } from "./useHistory";

const shortcutLabel = mac ? "⌘ ⇧ V" : "Ctrl Shift V";

function Toggle(props: {
  label: string;
  hint?: string;
  on: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <div className="setting-row">
      <div>
        {props.label}
        {props.hint && <p>{props.hint}</p>}
      </div>
      <button
        className={`toggle ${props.on ? "on" : ""}`}
        role="switch"
        aria-label={props.label}
        aria-checked={props.on}
        disabled={props.disabled}
        onClick={() => props.onChange(!props.on)}
      >
        <span />
      </button>
    </div>
  );
}

export default function App() {
  const t = useMessages();
  const [input, setInput] = useState("");
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [settings, setSettings] = useState(false);
  const [clearConfirm, setClearConfirm] = useState(false);
  const [toast, setToast] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  const settingsRef = useRef<HTMLDialogElement>(null);
  const clearRef = useRef<HTMLDialogElement>(null);
  const { page, status, error, setError, busy, report, act, onScroll, ready } =
    useHistory(query);
  const pending = input !== query || !ready;
  const selected =
    page.items.find((item) => item.id === selectedId) ?? page.items[0];

  useEffect(() => {
    const timer = window.setTimeout(() => setQuery(input), 150);
    return () => window.clearTimeout(timer);
  }, [input]);
  useEffect(() => setSelectedId(null), [query]);

  const focusSearch = useCallback(() => {
    searchRef.current?.focus();
    searchRef.current?.select();
  }, []);
  useTauriEvent("focus-search", focusSearch, report);

  useEffect(() => {
    document
      .querySelector(`[data-history-id="${selectedId}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [selectedId]);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(""), 2000);
    return () => window.clearTimeout(timer);
  }, [toast]);

  useEffect(() => {
    if (settings) settingsRef.current?.showModal();
    else settingsRef.current?.close();
  }, [settings]);
  useEffect(() => {
    if (clearConfirm) clearRef.current?.showModal();
    else clearRef.current?.close();
  }, [clearConfirm]);

  const copy = useCallback(
    (id: number) =>
      act(async () => {
        await api.copy(id);
        setToast(t.copied);
      }),
    [act, t],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // 229: the key press that confirms an input method candidate in WebKit.
      if (event.isComposing || event.keyCode === 229) return;
      if (settings || clearConfirm) return;
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        focusSearch();
      }
      if (event.key === "Escape") {
        if (input) setInput("");
        else if (desktop) api.hide().catch(report);
      }
      if (event.target !== searchRef.current) return;
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const index = page.items.findIndex((item) => item.id === selected?.id);
        const next =
          page.items[index + (event.key === "ArrowDown" ? 1 : -1)] ?? selected;
        if (next) setSelectedId(next.id);
      }
      if (event.key === "Enter" && selected && !busy && !pending) {
        event.preventDefault();
        void copy(selected.id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [
    page.items,
    selected,
    input,
    settings,
    clearConfirm,
    busy,
    pending,
    copy,
    report,
    focusSearch,
  ]);

  const notice =
    status?.shortcutError || status?.monitorError || status?.autostartError;
  const disabled = !status || busy;

  return (
    <div className="app">
      <header className="toolbar">
        <label className="search">
          <Search size={16} />
          <input
            ref={searchRef}
            autoFocus
            type="search"
            aria-label={t.searchLabel}
            placeholder={t.search}
            value={input}
            maxLength={1024}
            onChange={(event) => setInput(event.target.value)}
          />
          {input && (
            <button
              className="row-action"
              aria-label={t.clearSearch}
              onClick={() => setInput("")}
            >
              <X size={15} />
            </button>
          )}
        </label>
        <button
          className="icon-button"
          aria-label={t.settings}
          title={t.settings}
          onClick={() => setSettings(true)}
        >
          <Settings size={18} />
        </button>
      </header>

      {!desktop && <div className="notice">{t.previewOnly}</div>}
      {notice && <div className="notice">{describe(t, notice)}</div>}
      {error && (
        <div className="notice error" role="alert">
          <span>{describe(t, error)}</span>
          <button aria-label={t.dismissError} onClick={() => setError(null)}>
            <X size={14} />
          </button>
        </div>
      )}

      {page.items.length > 0 ? (
        <ul className="list" aria-label={t.history} onScroll={onScroll}>
          {page.items.map((item) => (
            <li
              key={item.id}
              data-history-id={item.id}
              aria-current={item.id === selected?.id}
              className="row"
            >
              <button
                className="row-main"
                title={t.copyHint}
                disabled={busy || pending}
                onClick={() => {
                  setSelectedId(item.id);
                  void copy(item.id);
                }}
              >
                <ItemContent item={item} query={query} />
                <span className="row-time">
                  {relativeTime(t, item.updatedAt)}
                </span>
              </button>
              <button
                className="row-action"
                aria-label={t.copy}
                title={t.copy}
                disabled={busy || pending}
                onClick={() => void copy(item.id)}
              >
                <Copy size={15} />
              </button>
              <button
                className="row-action danger"
                aria-label={t.delete}
                title={t.delete}
                disabled={busy}
                onClick={() => void act(() => api.delete(item.id))}
              >
                <Trash2 size={15} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <div className="empty">
          {desktop && !ready ? "" : query ? t.nothingFound : t.nothingCopied}
        </div>
      )}

      <footer className="footer">
        <span>
          {query ? t.found(page.total) : t.total(status?.total ?? 0)}
          {status?.paused && ` · ${t.paused}`}
        </span>
        <button
          disabled={!status?.total || busy}
          onClick={() => setClearConfirm(true)}
        >
          {t.clear}
        </button>
      </footer>

      <dialog
        ref={settingsRef}
        className="modal"
        aria-label={t.settings}
        onClose={() => setSettings(false)}
        onClick={(event) => {
          if (event.target === event.currentTarget) setSettings(false);
        }}
      >
        <div className="modal-inner">
          <div className="modal-heading">
            <h2>{t.settings}</h2>
            <button
              className="icon-button"
              aria-label={t.closeSettings}
              onClick={() => setSettings(false)}
            >
              <X size={18} />
            </button>
          </div>
          <Toggle
            label={t.recording}
            on={!!status && !status.paused}
            disabled={disabled}
            onChange={(on) => void act(() => api.pause(!on))}
          />
          <Toggle
            label={t.autostart}
            hint={t.autostartHint}
            on={status?.autostart ?? false}
            disabled={disabled}
            onChange={(on) => void act(() => api.autostart(on))}
          />
          <Toggle
            label={t.autoPaste}
            hint={t.autoPasteHint}
            on={status?.autoPaste ?? false}
            disabled={disabled}
            onChange={(on) => void act(() => api.autoPaste(on))}
          />
          {mac && status?.autoPaste && !status.pasteAvailable && (
            <div className="permission">
              <span>{t.permissionHint}</span>
              <button
                className="button"
                disabled={busy}
                onClick={() => void act(api.requestPastePermission)}
              >
                {t.grant}
              </button>
            </div>
          )}
          <Toggle
            label={t.richText}
            hint={t.richTextHint}
            on={status?.keepFormat ?? false}
            disabled={disabled}
            onChange={(on) => void act(() => api.keepFormat(on))}
          />
          {status && (
            <LimitSetting
              status={status}
              busy={busy}
              onChange={(limit) => void act(() => api.limit(limit))}
            />
          )}
          <div className="setting-row">
            <div>{t.language}</div>
            <select
              aria-label={t.language}
              value={chosenLanguage() ?? ""}
              onChange={(event) =>
                chooseLanguage((event.target.value || null) as Language | null)
              }
            >
              <option value="">{t.systemLanguage}</option>
              {Object.entries(languages).map(([language, messages]) => (
                <option key={language} value={language}>
                  {messages.languageName}
                </option>
              ))}
            </select>
          </div>
          <div className="setting-row">
            <div>{t.shortcut}</div>
            <kbd>{shortcutLabel}</kbd>
          </div>
          <div className="limits">
            <div>{t.scope}</div>
            <ul>
              {t.scopeItems.map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          </div>
          <p className="footnote">{t.privacy}</p>
        </div>
      </dialog>

      <dialog
        ref={clearRef}
        className="modal small"
        aria-label={t.clearConfirm}
        onClose={() => setClearConfirm(false)}
      >
        <div className="modal-inner">
          <h2>{t.clearTitle(status?.total ?? 0)}</h2>
          <p className="footnote">{t.clearWarning}</p>
          <div className="confirm-actions">
            <button
              className="button"
              disabled={busy}
              onClick={() => setClearConfirm(false)}
            >
              {t.cancel}
            </button>
            <button
              className="button destructive"
              disabled={busy}
              onClick={() =>
                void act(async () => {
                  await api.clear();
                  setClearConfirm(false);
                })
              }
            >
              {t.clearConfirm}
            </button>
          </div>
        </div>
      </dialog>

      {toast && (
        <div className="toast" role="status">
          {toast}
        </div>
      )}
    </div>
  );
}
