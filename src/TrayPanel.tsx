import { useEffect, useRef, useState } from "react";
import { Check, Search, X } from "lucide-react";
import { api } from "./api";
import ItemContent from "./ItemContent";
import { describe, useMessages } from "./i18n";
import { mac, useHistory, useTauriEvent } from "./useHistory";

export default function TrayPanel() {
  const t = useMessages();
  const [input, setInput] = useState("");
  const [query, setQuery] = useState("");
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const { page, status, error, setError, busy, report, act, onScroll, ready } =
    useHistory(query);
  const pending = input !== query || !ready;
  const selected =
    page.items.find((item) => item.id === selectedId) ?? page.items[0];

  useEffect(() => {
    const timer = window.setTimeout(() => setQuery(input), 150);
    return () => window.clearTimeout(timer);
  }, [input]);
  useEffect(() => {
    setSelectedId(null);
    listRef.current?.scrollTo(0, 0);
  }, [query]);
  useEffect(() => {
    document
      .querySelector(`[data-history-id="${selectedId}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }, [selectedId]);

  useTauriEvent(
    "panel-opened",
    () => {
      setError(null);
      setInput("");
      setQuery("");
      setSelectedId(null);
      listRef.current?.scrollTo(0, 0);
      searchRef.current?.focus();
    },
    report,
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      // 229: the key press that confirms an input method candidate in WebKit.
      if (event.isComposing || event.keyCode === 229) return;
      if (event.key === "Escape") {
        if (input) setInput("");
        else api.hide().catch(report);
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
        void act(() => api.pick(selected.id));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [page.items, selected, input, busy, pending, act, report]);

  const needsPermission = mac && status?.autoPaste && !status.pasteAvailable;
  const problem = error || status?.monitorError;
  const message = problem
    ? describe(t, problem)
    : status?.paused
      ? t.paused
      : status?.pasteNotice && describe(t, status.pasteNotice);
  const disabled = !status || busy;

  return (
    <div className="panel">
      <label className="search panel-search">
        <Search size={14} />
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
            <X size={14} />
          </button>
        )}
      </label>
      {needsPermission ? (
        <div className="panel-notice">
          <span>{t.permissionNeeded}</span>
          <button
            disabled={busy}
            onClick={() => void act(api.requestPastePermission)}
          >
            {t.grant}
          </button>
        </div>
      ) : (
        message && (
          <div className="panel-notice" role="status">
            <span title={message}>{message}</span>
          </div>
        )
      )}
      {page.items.length > 0 ? (
        <ul
          ref={listRef}
          className="panel-list"
          aria-label={t.history}
          onScroll={onScroll}
        >
          {page.items.map((item) => (
            <li
              key={item.id}
              data-history-id={item.id}
              aria-current={item.id === selected?.id}
              className="panel-row"
            >
              <button
                className="panel-pick"
                disabled={busy}
                onClick={() => void act(() => api.pick(item.id))}
              >
                <ItemContent item={item} />
              </button>
              <button
                className="row-action danger"
                aria-label={t.delete}
                title={t.delete}
                disabled={busy}
                onClick={() => void act(() => api.delete(item.id))}
              >
                <X size={14} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <div className="empty">
          {!ready ? "" : query ? t.nothingFound : t.nothingCopied}
        </div>
      )}
      <footer className="panel-menu">
        <button onClick={() => void api.openMain().catch(report)}>
          {t.open}
        </button>
        <button
          role="switch"
          aria-checked={status?.autoPaste ?? false}
          disabled={disabled}
          onClick={() => void act(() => api.autoPaste(!status?.autoPaste))}
        >
          {t.pasteAfterPicking}
          {status?.autoPaste && <Check size={14} />}
        </button>
        <button
          disabled={disabled}
          onClick={() => void act(() => api.pause(!status?.paused))}
        >
          {status?.paused ? t.resume : t.pause}
        </button>
        <hr />
        <button onClick={() => void api.quit().catch(report)}>{t.quit}</button>
      </footer>
    </div>
  );
}
