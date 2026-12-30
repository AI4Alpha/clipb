import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, desktop, type AppStatus, type HistoryPage } from "./api";

export const mac = /Mac/i.test(navigator.platform);

export function useTauriEvent<T>(
  name: string,
  handler: (payload: T) => void,
  onError: (err: unknown) => void,
) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    if (!desktop) return;
    let disposed = false;
    let stop: (() => void) | undefined;
    listen<T>(name, (event) => latest.current(event.payload))
      .then((unlisten) => {
        if (disposed) unlisten();
        else stop = unlisten;
      })
      .catch(onError);
    return () => {
      disposed = true;
      stop?.();
    };
  }, [name, onError]);
}

type Loaded = HistoryPage & { query: string | null };

/** Items can shift between pages while new text is being recorded. */
function append(current: HistoryPage, next: HistoryPage): HistoryPage {
  const known = new Set(current.items.map((item) => item.id));
  const added = next.items.filter((item) => !known.has(item.id));
  return {
    ...next,
    hasMore: next.hasMore && added.length > 0,
    items: [...current.items, ...added],
  };
}

export function useHistory(query: string) {
  const [page, setPage] = useState<Loaded>({
    items: [],
    total: 0,
    hasMore: false,
    query: null,
  });
  const [status, setStatus] = useState<AppStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const request = useRef(0);
  const current = useRef(page);
  const loadingMore = useRef(false);

  const report = useCallback((err: unknown) => setError(String(err)), []);
  const show = useCallback((next: Loaded) => {
    current.current = next;
    setPage(next);
  }, []);

  const refresh = useCallback(async () => {
    if (!desktop) return;
    const id = ++request.current;
    // Reload as many rows as are on screen, so deleting one keeps the scroll position.
    const wanted =
      current.current.query === query ? current.current.items.length : 0;
    try {
      const nextStatus = await api.status();
      let result = await api.search(query);
      while (result.hasMore && result.items.length < wanted - 1) {
        if (id !== request.current) return;
        result = append(result, await api.search(query, result.items.length));
      }
      if (id !== request.current) return;
      setStatus(nextStatus);
      show({ ...result, query });
    } catch (err) {
      if (id === request.current) report(err);
    }
  }, [query, report, show]);

  useEffect(() => {
    void refresh();
    const onFocus = () => void refresh();
    window.addEventListener("focus", onFocus);
    return () => {
      request.current++;
      window.removeEventListener("focus", onFocus);
    };
  }, [refresh]);
  useTauriEvent("history-changed", () => void refresh(), report);

  const loadMore = useCallback(async () => {
    const base = current.current;
    if (!base.hasMore || base.query !== query || loadingMore.current) return;
    loadingMore.current = true;
    try {
      const next = await api.search(query, base.items.length);
      // A refresh that finished meanwhile already holds newer rows.
      if (current.current === base) show({ ...append(base, next), query });
    } catch (err) {
      report(err);
    } finally {
      loadingMore.current = false;
    }
  }, [query, report, show]);

  const onScroll = useCallback(
    (event: React.UIEvent<HTMLElement>) => {
      const list = event.currentTarget;
      if (list.scrollHeight - list.scrollTop - list.clientHeight < 400)
        void loadMore();
    },
    [loadMore],
  );

  const act = useCallback(
    async (action: () => Promise<unknown>) => {
      setBusy(true);
      setError(null);
      try {
        await action();
        await refresh();
      } catch (err) {
        report(err);
      } finally {
        setBusy(false);
      }
    },
    [refresh, report],
  );

  return {
    page,
    status,
    error,
    setError,
    busy,
    report,
    act,
    onScroll,
    ready: page.query === query,
  };
}
