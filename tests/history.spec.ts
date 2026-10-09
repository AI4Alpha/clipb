import { expect, test, type Page } from "@playwright/test";

// An IPC fixture tests the real UI without reading the test runner's clipboard.
// OS capture, SQLite, and persistence are verified separately in Rust/native smoke tests.
async function desktopFixture(page: Page) {
  await page.addInitScript(() => {
    const runtime = window as unknown as Record<string, unknown>;
    let nextId = 1;
    const callbacks = new Map<number, (event: unknown) => void>();
    const listeners = new Map<number, { event: string; handler: number }>();
    let paused = false;
    let autoPaste = true;
    let pasteAvailable = false;
    let limit = 5000;
    let rows = [
      {
        id: 4,
        content:
          "项目灵感记录\n做一个简单、安静的剪贴板工具。\n支持中文搜索，随时找回复制过的内容。",
        updatedAt: Date.now() - 30_000,
      },
      {
        id: 3,
        content: "https://v2.tauri.app/",
        updatedAt: Date.now() - 180_000,
      },
      {
        id: 2,
        content: 'const greeting = "你好，世界";\nconsole.log(greeting);',
        updatedAt: Date.now() - 900_000,
      },
      {
        id: 1,
        content: '<img src=x onerror="window.injected=true">',
        updatedAt: Date.now() - 3_600_000,
      },
    ];
    const emit = (event: string) => {
      listeners.forEach((listener) => {
        if (listener.event === event)
          callbacks.get(listener.handler)?.({ event, payload: null });
      });
    };
    runtime.isTauri = true;
    runtime.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
      unregisterListener: (_event: string, id: number) => listeners.delete(id),
    };
    runtime.__TAURI_INTERNALS__ = {
      transformCallback: (callback: (event: unknown) => void) => {
        const id = nextId++;
        callbacks.set(id, callback);
        return id;
      },
      invoke: async (command: string, args: Record<string, unknown>) => {
        switch (command) {
          case "plugin:event|listen": {
            const id = nextId++;
            listeners.set(id, args as { event: string; handler: number });
            return id;
          }
          case "plugin:event|unlisten":
            return listeners.delete(args.eventId as number);
          case "get_status":
            return {
              paused,
              total: rows.length,
              limit,
              shortcut: "CommandOrControl+Shift+V",
              monitorError: null,
              shortcutError: null,
              autoPaste,
              pasteAvailable,
              pasteNotice: null,
            };
          case "search_history": {
            const query = String(args.query).toLowerCase();
            const found = rows
              .filter((row) => row.content.toLowerCase().includes(query))
              .sort((a, b) => b.updatedAt - a.updatedAt);
            if (query === "项目")
              await new Promise((resolve) => setTimeout(resolve, 450));
            return {
              total: found.length,
              hasMore: false,
              items: found.map((row) => ({
                id: row.id,
                preview: row.content,
                charCount: [...row.content].length,
                updatedAt: row.updatedAt,
              })),
            };
          }
          case "get_content":
            return rows.find((row) => row.id === args.id)?.content;
          case "copy_item": {
            const row = rows.find((row) => row.id === args.id)!;
            runtime.copiedText = row.content;
            row.updatedAt = Date.now();
            emit("history-changed");
            return;
          }
          case "set_paused":
            paused = Boolean(args.paused);
            emit("history-changed");
            return;
          case "set_auto_paste":
            autoPaste = Boolean(args.enabled);
            emit("history-changed");
            return;
          case "request_paste_permission":
            pasteAvailable = true;
            emit("history-changed");
            return true;
          case "set_limit":
            limit = Number(args.limit);
            emit("history-changed");
            return;
          case "delete_item":
            rows = rows.filter((row) => row.id !== args.id);
            emit("history-changed");
            return;
          case "clear_history":
            rows = [];
            emit("history-changed");
            return;
          case "hide_window":
            runtime.hidden = true;
            return;
          default:
            throw new Error(`Unexpected command: ${command}`);
        }
      },
    };
  });
  await page.goto("/");
  await expect(page.getByRole("option")).toHaveCount(4);
}

test("searches Chinese history, selects with keyboard, and copies the full text", async ({
  page,
}) => {
  await desktopFixture(page);
  const search = page.getByRole("searchbox");
  await search.fill("世界");
  await expect(page.getByRole("option")).toHaveCount(1);
  await expect(page.locator("pre")).toHaveText(
    'const greeting = "你好，世界";\nconsole.log(greeting);',
  );
  await search.press("Enter");
  await expect(page.getByRole("status")).toContainText("已复制");
  expect(
    await page.evaluate(
      () => (window as unknown as { copiedText: string }).copiedText,
    ),
  ).toContain("console.log(greeting);");
  await search.press("Escape");
  await expect(search).toHaveValue("");
  await expect(page.getByRole("option")).toHaveCount(4);
  await search.press("ArrowDown");
  await expect(page.getByRole("option").nth(1)).toHaveAttribute(
    "aria-selected",
    "true",
  );
});

test("ignores a slow stale search response and renders clipboard HTML as text", async ({
  page,
}) => {
  await desktopFixture(page);
  const search = page.getByRole("searchbox");
  await search.fill("项目");
  await page.waitForTimeout(200);
  await expect(page.getByRole("button", { name: "复制内容" })).toBeDisabled();
  await search.press("Enter");
  expect(
    await page.evaluate(
      () => (window as unknown as { copiedText?: string }).copiedText,
    ),
  ).toBeUndefined();
  await search.fill("onerror");
  await expect(page.getByRole("option")).toHaveCount(1);
  await expect(page.locator("pre")).toContainText("<img src=x");
  await page.waitForTimeout(500);
  await expect(page.getByRole("option")).toHaveCount(1);
  expect(
    await page.evaluate(
      () => (window as unknown as { injected?: boolean }).injected,
    ),
  ).toBeUndefined();
  await expect(page.locator(".preview-content img")).toHaveCount(0);
});

test("pauses recording, changes retention, deletes one item, and confirms before clearing", async ({
  page,
}) => {
  await desktopFixture(page);
  await page.getByRole("button", { name: "正在记录" }).click();
  await expect(page.getByRole("button", { name: "已暂停记录" })).toBeVisible();
  await page.getByRole("button", { name: "偏好设置" }).click();
  await expect(
    page.getByRole("switch", { name: "后台记录", exact: true }),
  ).not.toBeChecked();
  await page.getByRole("combobox").selectOption("1000");
  await expect(page.getByRole("combobox")).toHaveValue("1000");
  await page.getByRole("switch", { name: "后台记录", exact: true }).click();
  await expect(
    page.getByRole("switch", { name: "后台记录", exact: true }),
  ).toBeChecked();
  await page.getByRole("button", { name: "关闭设置" }).click();
  await page.getByRole("button", { name: "删除这条历史" }).click();
  await expect(page.getByRole("option")).toHaveCount(3);
  await page.getByRole("button", { name: "清空历史", exact: true }).click();
  await page.getByRole("button", { name: "取消", exact: true }).click();
  await expect(page.getByRole("option")).toHaveCount(3);
  await page.getByRole("button", { name: "清空历史", exact: true }).click();
  await page.getByRole("button", { name: "确认清空" }).click();
  await expect(page.getByRole("option")).toHaveCount(0);
  await expect(page.getByText("你的下一次复制，从这里开始")).toBeVisible();
});

test("fits the minimum desktop window and provides a usable empty browser preview", async ({
  page,
}) => {
  await page.setViewportSize({ width: 760, height: 520 });
  await desktopFixture(page);
  await expect(page.getByRole("button", { name: "复制内容" })).toBeInViewport();
  await expect(
    page.getByRole("button", { name: "清空历史", exact: true }),
  ).toBeInViewport();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
  await page.screenshot({ path: "test-results/desktop-minimum.png" });
});

test("desktop visual smoke", async ({ page }) => {
  await desktopFixture(page);
  await expect(page.locator("pre")).toContainText("项目灵感");
  await page.screenshot({ path: "test-results/desktop-history.png" });
});

test("tray auto-paste preference can be disabled and permission has an explicit action", async ({
  page,
}) => {
  await page.addInitScript(() =>
    Object.defineProperty(navigator, "platform", { get: () => "MacIntel" }),
  );
  await desktopFixture(page);
  await page.getByRole("button", { name: "偏好设置" }).click();
  const toggle = page.getByRole("switch", { name: "菜单栏选中后自动粘贴" });
  await expect(toggle).toBeChecked();
  await expect(
    page.getByRole("button", { name: "允许自动粘贴…" }),
  ).toBeVisible();
  await toggle.click();
  await expect(toggle).not.toBeChecked();
  await expect(page.getByRole("button", { name: "允许自动粘贴…" })).toHaveCount(
    0,
  );
  await toggle.click();
  await page.getByRole("button", { name: "允许自动粘贴…" }).click();
  await expect(page.getByRole("status")).toContainText("自动粘贴权限已就绪");
  await expect(page.getByRole("button", { name: "允许自动粘贴…" })).toHaveCount(
    0,
  );
  await page.screenshot({ path: "test-results/auto-paste-settings.png" });
});

test("browser preview clearly identifies that background recording is unavailable", async ({
  page,
}) => {
  await page.goto("/");
  await expect(
    page.getByText("当前是界面预览。请运行桌面版以启用后台监听和本地历史。"),
  ).toBeVisible();
  await expect(page.getByRole("button", { name: "桌面版专属" })).toBeDisabled();
  await expect(page.getByText("你的下一次复制，从这里开始")).toBeVisible();
});
