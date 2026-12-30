import { expect, test, type Page } from "@playwright/test";

// An IPC fixture tests the real UI without reading the test runner's clipboard.
// OS capture, SQLite, and persistence are verified separately in Rust/native smoke tests.
async function desktopFixture(
  page: Page,
  path = "/",
  extra = 0,
  media = false,
) {
  await page.addInitScript(
    ({ extra, media }) => {
      const runtime = window as unknown as Record<string, unknown>;
      let nextId = 1;
      const callbacks = new Map<number, (event: unknown) => void>();
      const listeners = new Map<number, { event: string; handler: number }>();
      let paused = false;
      let autoPaste = true;
      let keepFormat = true;
      let pasteAvailable = false;
      let autostart = false;
      let limit = 5000;
      let rows: {
        id: number;
        kind?: string;
        content: string;
        updatedAt: number;
      }[] = [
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
      for (let n = 0; n < extra; n++)
        rows.push({ id: 100 + n, content: `记录 ${n}`, updatedAt: 1e12 - n });
      if (media)
        rows.push(
          { id: 50, kind: "image", content: "1920×1080", updatedAt: 2e13 },
          {
            id: 51,
            kind: "files",
            content: "报告.pdf\n照片.zip",
            updatedAt: 1.9e13,
          },
        );
      const html: Record<number, string> = media
        ? {
            4: `<meta charset="utf-8"><style>.p1 {color: #c00000} @import url(http://127.0.0.1:9/x.css);</style>
            <p class="p1" onclick="window.injected=true">项目<b>灵感</b> <i style="background: url(http://127.0.0.1:9/y.png)">记录</i></p>
            <script>window.injected=true</script><img src="http://127.0.0.1:9/z.png" onerror="window.injected=true">
            <span style="color:#fff">白字</span><span style="color:#fff;background:#222">深色</span>`,
          }
        : {};
      const emit = (event: string) => {
        listeners.forEach((listener) => {
          if (listener.event === event)
            callbacks.get(listener.handler)?.({ event, payload: null });
        });
      };
      runtime.isTauri = true;
      runtime.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
        unregisterListener: (_event: string, id: number) =>
          listeners.delete(id),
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
                diskBytes: 40960,
                imageBytes: 20480,
                shortcut: "CommandOrControl+Shift+V",
                monitorError: null,
                shortcutError: null,
                autoPaste,
                keepFormat,
                pasteAvailable,
                pasteNotice: null,
                autostart,
                autostartError: null,
              };
            case "search_history": {
              const query = String(args.query).toLowerCase();
              const found = rows
                .filter((row) => row.content.toLowerCase().includes(query))
                .sort((a, b) => b.updatedAt - a.updatedAt);
              if (query === "项目")
                await new Promise((resolve) => setTimeout(resolve, 450));
              const offset = Number(args.offset);
              return {
                total: found.length,
                hasMore: offset + 80 < found.length,
                items: found.slice(offset, offset + 80).map((row) => ({
                  id: row.id,
                  kind: row.kind ?? "text",
                  preview: row.content,
                  rich: row.id in html,
                  charCount: [...row.content].length,
                  updatedAt: row.updatedAt,
                })),
              };
            }
            case "get_html":
              return html[args.id as number] ?? null;
            case "get_thumbnail": {
              const canvas = document.createElement("canvas");
              canvas.width = 240;
              canvas.height = 135;
              const context = canvas.getContext("2d")!;
              context.fillStyle = "#4a90d9";
              context.fillRect(0, 0, 240, 135);
              return canvas.toDataURL();
            }
            case "pick_item":
            case "copy_item": {
              const row = rows.find((row) => row.id === args.id)!;
              runtime.copiedText = row.content;
              runtime.copiedWith = command;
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
            case "set_keep_format":
              keepFormat = Boolean(args.enabled);
              emit("history-changed");
              return;
            case "set_autostart":
              autostart = Boolean(args.enabled);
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
    },
    { extra, media },
  );
  await page.goto(path);
  await expect(page.getByRole("listitem")).toHaveCount(
    Math.min(80, 4 + extra + (media ? 2 : 0)),
  );
}

const read = (page: Page, key: string) =>
  page.evaluate(
    (key) => (window as unknown as Record<string, unknown>)[key],
    key,
  );

test("searches Chinese history, selects with keyboard, and copies the full text", async ({
  page,
}) => {
  await desktopFixture(page);
  const rows = page.getByRole("listitem");
  const search = page.getByRole("searchbox");
  await search.fill("世界");
  await expect(rows).toHaveCount(1);
  await search.press("Enter");
  await expect(page.getByRole("status")).toContainText("已复制");
  expect(await read(page, "copiedText")).toContain("console.log(greeting);");
  await search.press("Escape");
  await expect(search).toHaveValue("");
  await expect(rows).toHaveCount(4);
  await search.press("ArrowDown");
  await expect(rows.nth(1)).toHaveAttribute("aria-current", "true");
});

test("ignores a slow stale search response and renders clipboard HTML as text", async ({
  page,
}) => {
  await desktopFixture(page);
  const rows = page.getByRole("listitem");
  const search = page.getByRole("searchbox");
  await search.fill("项目");
  await page.waitForTimeout(200);
  await search.press("Enter");
  expect(await read(page, "copiedText")).toBeUndefined();
  await search.fill("onerror");
  await expect(rows).toHaveCount(1);
  await expect(rows).toContainText("<img src=x");
  await page.waitForTimeout(500);
  await expect(rows).toHaveCount(1);
  expect(await read(page, "injected")).toBeUndefined();
  await expect(page.locator("li img")).toHaveCount(0);
});

test("changes settings, deletes one item, and confirms before clearing", async ({
  page,
}) => {
  await desktopFixture(page);
  const rows = page.getByRole("listitem");
  await page.getByRole("button", { name: "设置", exact: true }).click();
  const recording = page.getByRole("switch", { name: "记录剪贴板" });
  await recording.click();
  await expect(recording).not.toBeChecked();
  const limit = page.getByRole("combobox", { name: "保留条数" });
  await expect(
    page.getByText(/现在约占 40 KB（其中图片 20 KB）.*存满约 49 MB/),
  ).toBeVisible();
  await limit.selectOption("1000");
  await expect(limit).toHaveValue("1000");
  await limit.selectOption("永不删除");
  await expect(page.getByText("会随记录一直增加")).toBeVisible();
  // Nothing is saved while typing, and deleting records needs a confirmation.
  await limit.selectOption("自定义");
  const custom = page.getByRole("spinbutton");
  await custom.fill("0");
  await expect(page.getByRole("button", { name: "保存" })).toBeDisabled();
  await custom.fill("3");
  await page.getByRole("button", { name: "保存" }).click();
  await expect(page.getByText("会立即删除最旧的 1 条")).toBeVisible();
  await page.screenshot({ path: "test-results/limit.png" });
  await page.getByRole("button", { name: "取消" }).click();
  await expect(limit).toHaveValue("0");
  await limit.selectOption("自定义");
  await custom.fill("2345");
  await custom.press("Enter");
  await expect(limit).toHaveValue("custom");
  await expect(custom).toHaveValue("2345");
  const autostart = page.getByRole("switch", { name: "开机启动" });
  await expect(autostart).not.toBeChecked();
  await autostart.click();
  await expect(autostart).toBeChecked();
  const format = page.getByRole("switch", { name: "富文本" });
  await expect(format).toBeChecked();
  await format.click();
  await expect(format).not.toBeChecked();
  await expect(page.getByText("图片：单张最多 50 MB")).toBeVisible();
  await page.screenshot({ path: "test-results/settings.png" });
  await page.getByRole("button", { name: "关闭设置" }).click();
  await expect(page.getByText("已暂停记录")).toBeVisible();
  await rows.first().getByRole("button", { name: "删除" }).click();
  await expect(rows).toHaveCount(3);
  await page.getByRole("button", { name: "清空", exact: true }).click();
  await page.getByRole("button", { name: "取消" }).click();
  await expect(rows).toHaveCount(3);
  await page.getByRole("button", { name: "清空", exact: true }).click();
  await page.getByRole("button", { name: "确认清空" }).click();
  await expect(rows).toHaveCount(0);
  await expect(page.getByText("还没有复制过内容")).toBeVisible();
});

test("auto-paste asks for permission only while it is enabled", async ({
  page,
}) => {
  await page.addInitScript(() =>
    Object.defineProperty(navigator, "platform", { get: () => "MacIntel" }),
  );
  await desktopFixture(page);
  await page.getByRole("button", { name: "设置", exact: true }).click();
  const toggle = page.getByRole("switch", { name: "自动粘贴" });
  const grant = page.getByRole("button", { name: "去授权" });
  await expect(grant).toBeVisible();
  await toggle.click();
  await expect(grant).toHaveCount(0);
  await toggle.click();
  await grant.click();
  await expect(grant).toHaveCount(0);
  await expect(toggle).toBeChecked();
});

test("main window loads everything on scroll and fits its minimum size", async ({
  page,
}) => {
  await page.setViewportSize({ width: 440, height: 360 });
  await desktopFixture(page, "/", 200);
  await page.screenshot({ path: "test-results/main-minimum.png" });
  await page.setViewportSize({ width: 640, height: 600 });
  await page.screenshot({ path: "test-results/main.png" });
  const list = page.getByRole("list");
  await expect(async () => {
    await list.evaluate((el) => el.scrollTo(0, el.scrollHeight));
    await expect(page.getByRole("listitem")).toHaveCount(204, { timeout: 100 });
  }).toPass();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  ).toBe(true);
});

test("tray panel shows ten rows, scrolls, deletes in place, and picks", async ({
  page,
}) => {
  await page.addInitScript(() =>
    Object.defineProperty(navigator, "platform", { get: () => "Win32" }),
  );
  await page.setViewportSize({ width: 300, height: 524 });
  await desktopFixture(page, "/?tray", 200);
  const rows = page.getByRole("listitem");
  await expect(rows.nth(9)).toBeInViewport({ ratio: 1 });
  await expect(rows.nth(10)).not.toBeInViewport({ ratio: 0.2 });
  await page.screenshot({ path: "test-results/tray-panel.png" });

  const list = page.getByRole("list");
  await list.evaluate((el) => el.scrollTo(0, el.scrollHeight));
  await expect(rows).toHaveCount(160);
  // Deleting far down must not throw the user back to the first page.
  const target = rows.filter({ hasText: /^记录 100$/ });
  await target.scrollIntoViewIfNeeded();
  const before = await list.evaluate((el) => el.scrollTop);
  await target.getByRole("button", { name: "删除" }).click();
  await expect(target).toHaveCount(0);
  expect(
    Math.abs((await list.evaluate((el) => el.scrollTop)) - before),
  ).toBeLessThan(40);

  await rows
    .filter({ hasText: "记录 99" })
    .getByRole("button", { name: "记录 99" })
    .click();
  await expect.poll(() => read(page, "copiedText")).toBe("记录 99");
  expect(await read(page, "copiedWith")).toBe("pick_item");
});

test("tray panel searches, picks with the keyboard, and offers the menu actions", async ({
  page,
}) => {
  await page.setViewportSize({ width: 300, height: 524 });
  await desktopFixture(page, "/?tray");
  const rows = page.getByRole("listitem");
  const search = page.getByRole("searchbox");
  await expect(search).toBeFocused();
  await search.fill("世界");
  await expect(rows).toHaveCount(1);
  await search.press("Escape");
  await expect(search).toHaveValue("");
  await expect(rows).toHaveCount(4);
  await search.press("ArrowDown");
  await search.press("Enter");
  await expect.poll(() => read(page, "copiedWith")).toBe("pick_item");
  expect(await read(page, "copiedText")).toBe("https://v2.tauri.app/");

  const autoPaste = page.getByRole("switch", { name: "选中后自动粘贴" });
  await expect(autoPaste).toBeChecked();
  await autoPaste.click();
  await expect(autoPaste).not.toBeChecked();
  await page.getByRole("button", { name: "暂停记录" }).click();
  await expect(page.getByRole("button", { name: "继续记录" })).toBeVisible();
  await expect(page.getByRole("button", { name: "打开 Clipb" })).toBeVisible();
  await expect(page.getByRole("button", { name: "退出 Clipb" })).toBeInViewport(
    { ratio: 1 },
  );
});

test("shows images with a thumbnail and files by name in both windows", async ({
  page,
}) => {
  for (const path of ["/", "/?tray"]) {
    await page.setViewportSize(
      path === "/" ? { width: 640, height: 600 } : { width: 300, height: 524 },
    );
    if (path === "/") await desktopFixture(page, path, 0, true);
    else await page.goto(path);
    const rows = page.getByRole("listitem");
    await expect(rows.first()).toContainText("图片 1920×1080");
    await expect(rows.first().locator("img")).toBeVisible();
    await expect(rows.nth(1)).toContainText("报告.pdf、照片.zip");
    await page.screenshot({
      path: `test-results/media-${path === "/" ? "main" : "panel"}.png`,
    });
  }
});

test("shows rich text with its formatting and never runs or loads anything", async ({
  page,
}) => {
  const requests: string[] = [];
  page.on("request", (request) => requests.push(request.url()));
  await desktopFixture(page, "/", 0, true);
  const row = page.getByRole("listitem").nth(2);
  const run = (text: string) => row.getByText(text, { exact: true });
  await expect(run("灵感")).toHaveCSS("font-weight", "700");
  await expect(run("灵感")).toHaveCSS("color", "rgb(192, 0, 0)");
  await expect(run("记录")).toHaveCSS("font-style", "italic");
  // White text is only readable on the dark background it came with.
  await expect(run("白字")).toHaveCSS("color", "rgb(36, 49, 43)");
  await expect(run("深色")).toHaveCSS("background-color", "rgb(34, 34, 34)");
  await page.screenshot({ path: "test-results/rich.png" });
  await page.waitForTimeout(200);
  expect(await read(page, "injected")).toBeUndefined();
  expect(requests.filter((url) => url.includes(":9/"))).toEqual([]);
  await page.getByRole("searchbox").fill("灵感");
  await expect(page.locator("mark")).toHaveText("灵感");
});

test("switches language at once, in both windows, and remembers it", async ({
  page,
}) => {
  await desktopFixture(page, "/", 0, true);
  await page.getByRole("button", { name: "设置", exact: true }).click();
  const language = page.getByRole("combobox", { name: /Language/ });
  await expect(language).toHaveValue("");
  await language.selectOption("English");
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "en-US");
  await page.setViewportSize({ width: 640, height: 900 });
  await page.screenshot({ path: "test-results/settings-en.png" });
  await page.getByRole("button", { name: "Close settings" }).click();
  await expect(page.getByText("6 items", { exact: true })).toBeVisible();
  await expect(page.getByText("Image 1920×1080")).toBeVisible();
  await expect(page.getByText("报告.pdf, 照片.zip")).toBeVisible();
  await expect(page.locator("body")).not.toContainText(/刚刚|分钟|小时|共/);

  await page.setViewportSize({ width: 300, height: 524 });
  await page.goto("/?tray");
  await expect(page.getByRole("button", { name: "Quit Clipb" })).toBeVisible();
  await page.screenshot({ path: "test-results/panel-en.png" });
});

test.describe("on a system in another language", () => {
  test.use({ locale: "fr-FR" });
  test("falls back to English and translates backend codes", async ({
    page,
  }) => {
    await page.goto("/");
    await expect(page.getByText("Nothing copied yet")).toBeVisible();
    await desktopFixture(page);
    await page.evaluate(() => {
      const internals = (
        window as unknown as {
          __TAURI_INTERNALS__: {
            invoke: (name: string, ...rest: unknown[]) => Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__;
      const invoke = internals.invoke;
      internals.invoke = (name, ...rest) =>
        name === "copy_item"
          ? Promise.reject("fileMissing")
          : invoke(name, ...rest);
    });
    await page.getByRole("button", { name: "Copy" }).first().click();
    await expect(page.getByRole("alert")).toContainText("moved or deleted");
  });
});

test("browser preview says that recording is unavailable", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByText("当前是界面预览，请运行桌面版。")).toBeVisible();
  await expect(page.getByText("还没有复制过内容")).toBeVisible();
});
