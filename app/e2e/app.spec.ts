// The app (index.html) on the dev edition, what needs the tiny model or the dev engine: the boot
// screen, its font's one character a cell, the error screen's retry, a kept copy
// (src/engine/cache.ts) failing its hash, and reading: the golden documents, a random one, the
// URL's back/forward, the keys and the options. Cross-origin isolation, the load, find, the self-test and a link
// for another edition run on a PR's preview, on the deployed edition's real model
// (e2e/deployed/model.spec.ts).
import { expect, test, type Page } from "@playwright/test";
import { STORE } from "../src/engine/cache";
import { golden, TEXT, tinySha256 } from "../src/engine/fixtures";
import { ggufKey, r2Path } from "../src/engine/load";
import { format } from "../src/url";
import { withEngine } from "./engine";

/** The app on the tiny model, from the local R2 (./setup.ts), at the golden cap. */
const TINY = `/?gguf=${tinySha256}&cap=${golden.cap}`;
const TINY_PATH = r2Path(ggufKey("dev", tinySha256));

/** The size of the page's kept copy of `path`, or null. */
const kept = (page: Page, path: string) =>
  page.evaluate(async ([store, path]) => {
    const response = await (await caches.open(store)).match(path);
    return response ? (await response.arrayBuffer()).byteLength : null;
  }, [STORE, path] as const);

/** Opens `address` from the address box. */
const open = async (page: Page, address: string) => {
  await page.locator("#address").fill(address);
  await page.getByRole("button", { name: "F2 OPEN" }).click();
};

/** Expects the golden document `g` shown to its end: shown, as a hidden document keeps its text. */
const ended = async (page: Page, g: (typeof golden.documents)[number]) => {
  await expect(page.locator("#reader")).toBeVisible();
  await expect(page.locator("#ending")).toHaveText(new RegExp(`Fingerprint ${g.fingerprint}\\.$`, "i"));
};

test("the page shows the edition it loads", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#edition")).toHaveText("dev");
  await expect(page.locator("#engine")).toHaveText(withEngine ? /^WASM, 1 THREAD, [0-9a-f]{8}$/ : /^NOT BUILT/);
});

test("a failed load goes to the error screen, and retries", async ({ page }) => {
  // Not in R2; without a dev engine built, the engine fails first, named the same.
  await page.goto(`/?gguf=${"0".repeat(64)}`);
  await expect(page.locator("#failure")).toHaveText(/^Download: /);
  await expect(page.locator("#advice")).toHaveText(/connection/);
  await page.getByRole("button", { name: "Retry" }).click();
  await expect(page.locator("#failure")).toHaveText(/^Download: /);
});

test("the layout follows the window: desktop, stacked, mobile", async ({ page }) => {
  await page.goto("/");
  const mode = () => page.locator("body").evaluate(({ classList }) => (classList.contains("crt-mobile") ? "mobile" : classList.contains("crt-stacked") ? "stacked" : "desktop"));
  for (const [width, height, expected] of [[1920, 1080, "desktop"], [1024, 768, "stacked"], [390, 844, "mobile"], [844, 390, "mobile"]] as const) {
    await page.setViewportSize({ width, height });
    await expect.poll(mode).toBe(expected);
  }
});

test("the screen draws one character a cell: no ligatures", async ({ page }) => {
  await page.goto("/");
  const widths = await page.locator(".crt-tty").evaluate(async (tty) => {
    await document.fonts.load(`16px ${getComputedStyle(tty).fontFamily}`);
    return ["ffffff", "fififi", "flflfl", "gggggg"].map((text) => {
      const span = tty.appendChild(Object.assign(document.createElement("span"), { textContent: text }));
      // Not a flex item, stretched to the screen's width, nor hidden with the rest while it boots.
      Object.assign(span.style, { position: "absolute", display: "inline" });
      const width = span.getBoundingClientRect().width;
      span.remove();
      return width;
    });
  });
  for (const width of widths) expect(width).toBeCloseTo(widths[3]);
});

test("the header has the edition in its middle", async ({ page }) => {
  await page.goto("/");
  const [edition, header] = await page.locator(".crt-hdr").evaluate((hdr) => {
    // The shell as it is once loaded, a title, edition and clock of different widths.
    document.body.classList.remove("crt-boot");
    hdr.querySelector("#hdr-edition")!.textContent = "V1";
    hdr.querySelector("#clock")!.textContent = "12:00";
    return [hdr.children[1], hdr].map((e) => {
      const { left, width } = e.getBoundingClientRect();
      return left + width / 2;
    });
  });
  expect(edition).toBeCloseTo(header, 0);
});

test("the key row fits in each font", async ({ page }) => {
  await page.goto("/");
  for (const [width, height] of [[1920, 1080], [1024, 768]]) {
    await page.setViewportSize({ width, height });
    for (const font of ["vt", "share", "plex"]) {
      const fits = await page.locator("#keys").evaluate(async (keys, font) => {
        // The shell as it is once loaded.
        document.body.classList.remove("crt-boot");
        document.body.dataset.font = font;
        await document.fonts.load(`16px ${getComputedStyle(keys).fontFamily}`);
        return { scrollWidth: keys.scrollWidth, clientWidth: keys.clientWidth };
      }, font);
      expect(fits.scrollWidth, `${font} at ${width}×${height}`).toBeLessThanOrEqual(fits.clientWidth);
    }
  }
});

test.describe("on the dev engine", () => {
  test.skip(!withEngine, "no dev engine built: python tools/engine.py build");

  test("a kept copy that fails its hash is dropped, and the retry downloads it", async ({ page, browserName }) => {
    // Playwright's WebKit loses the store across a reload (CI found it empty after one, with no
    // load having failed), so the kept copy never reaches the worker. Safari is checked by hand.
    test.skip(browserName === "webkit", "Playwright's WebKit doesn't keep the Cache API across a reload");
    await page.goto(TINY);
    await expect(page.locator("#cap")).toBeVisible();
    await expect.poll(() => kept(page, TINY_PATH)).toBeGreaterThan(0);
    // Its last byte changed: the file parses, and fails only its SHA-256.
    const size = await page.evaluate(async ([store, path]) => {
      const cache = await caches.open(store);
      const response = (await cache.match(path))!;
      const bytes = new Uint8Array(await response.arrayBuffer());
      bytes[bytes.length - 1] ^= 1;
      await cache.put(path, new Response(bytes, { headers: response.headers }));
      return bytes.length;
    }, [STORE, TINY_PATH] as const);

    await page.reload();
    await expect(page.locator("#failure")).toHaveText(/^File: /);
    expect(await kept(page, TINY_PATH)).toBeNull();
    await page.getByRole("button", { name: "Retry" }).click();
    await expect(page.locator("#cap")).toBeVisible();
    await expect.poll(() => kept(page, TINY_PATH)).toBe(size);
  });

  test("decodes the golden documents", async ({ page }) => {
    await page.goto(TINY);
    for (const g of golden.documents) {
      await open(page, g.address);
      await ended(page, g);
      await expect(page.locator("#status")).toHaveText(new RegExp(` · ${g.end === "eot" ? "END" : "LIMIT"}${g.tokens} TOKENS`));
    }
  });

  test("opens a random document, and says why a malformed address can't open", async ({ page }) => {
    await page.goto(TINY);
    await page.getByRole("button", { name: "F3 RANDOM" }).click();
    await expect(page.locator("#status")).toHaveText(/^PAGE 1\/[1?] · (END|LIMIT)\d+ TOKENS[\d.]+ BITS/);
    const text = await page.locator("#text").textContent();
    // From a link: the address box takes only address characters.
    await page.evaluate((hash) => (location.hash = hash), format("dev", "abc!"));
    await expect(page.locator("#notice")).toHaveText(/is not an address character/);
    await expect(page.locator("#text")).toHaveText(text!);
  });

  test("the URL follows the document open: back, forward and reload", async ({ page }) => {
    const [a, b] = golden.documents;
    await page.goto(TINY);
    await open(page, a.address);
    await ended(page, a);
    expect(new URL(page.url()).hash).toBe(format("dev", a.address));
    await open(page, b.address);
    await ended(page, b);
    await page.goBack();
    await ended(page, a);
    await page.goBack();
    await expect(page.locator("#home")).toBeVisible();
    await page.goForward();
    await ended(page, a);
    await page.reload();
    await ended(page, a);
    expect(new URL(page.url()).hash).toBe(format("dev", a.address));
  });

  test("the keys open, find and leave find", async ({ page }) => {
    const [a] = golden.documents;
    await page.goto(TINY);
    await expect(page.locator("#home")).toBeVisible();
    await page.locator("#address").fill(a.address);
    await page.keyboard.press("F2");
    await ended(page, a);
    await page.keyboard.press("F4");
    await expect(page.locator("#find-text")).toBeFocused();
    await page.keyboard.type(TEXT);
    await page.keyboard.press("Enter");
    await expect(page.locator("#status")).toHaveText(/^FOUND/);
    // A changed text clears what was found; F2 finds it, then opens what it found.
    await page.keyboard.type("!");
    await expect(page.locator("#status")).toHaveText(/^FIND A TEXT/);
    // Labelled GO while it finds, OPEN once there's something to open.
    await expect(page.locator("#key-open")).toHaveText("F2 GO");
    await page.keyboard.press("F2");
    await expect(page.locator("#status")).toHaveText(/^FOUND/);
    await expect(page.locator("#key-open")).toHaveText("F2 OPEN");
    const found = (await page.locator("#finder a[data-open]").getAttribute("data-open"))!;
    await page.keyboard.press("F2");
    await expect(page.locator("#reader")).toBeVisible();
    await expect(page.locator("#address")).toHaveValue(found);
    await page.locator("#address").fill(a.address);
    await page.keyboard.press("F2");
    await ended(page, a);
    await page.keyboard.press("F4");
    await page.keyboard.press("Escape");
    await expect(page.locator("#reader")).toBeVisible();
    await page.keyboard.press("F1");
    await expect(page.locator("#help")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("#help")).toBeHidden();
    await expect(page.locator("#reader")).toBeVisible();
    await page.keyboard.press("F3");
    await expect(page).not.toHaveURL(new RegExp(`a=${a.address}$`));
  });

  test("options change the look and keep it, and run the self-test, which goes back to them", async ({ page }) => {
    const options = page.locator("#options");
    const chosen = page.locator(".crt-opt.is-hover .k");
    await page.goto(TINY);
    await expect(page.locator("#home")).toBeVisible();
    // F5 opens them, not the browser's reload.
    await page.keyboard.press("F5");
    await expect(options).toBeVisible();
    await expect(chosen).toHaveText("PHOSPHOR");
    await page.keyboard.press("ArrowRight");
    await expect(page.locator("body")).toHaveAttribute("data-phos", "green");
    await page.keyboard.press("ArrowUp");
    await expect(chosen).toHaveText("SELF-TEST");
    for (let i = 0; i < 2; i++) await page.keyboard.press("ArrowUp");
    await expect(chosen).toHaveText("FLICKER");
    await page.keyboard.press("Enter");
    await expect(page.locator("body")).toHaveAttribute("data-fx", "glow scan curve surprisal flicker");
    // Shading off, help leaves out what it does.
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await page.keyboard.press("F1");
    await expect(options).toBeHidden();
    await expect(page.locator("#help .if-shading")).toBeHidden();

    // T runs the self-test; Esc goes back to options, the self-test's row chosen, and Esc again
    // closes them.
    await page.keyboard.press("F5");
    await page.keyboard.press("t");
    // Its verdicts are the real model's, on the preview (e2e/deployed/model.spec.ts).
    await expect(page.locator("#selftest")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.locator("#selftest")).toBeHidden();
    await expect(options).toBeVisible();
    await expect(chosen).toHaveText("SELF-TEST");
    // A click outside it goes back too.
    await page.keyboard.press("t");
    await page.locator(".crt-hdr .inv").click();
    await expect(page.locator("#selftest")).toBeHidden();
    await expect(options).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(options).toBeHidden();
    // A click closes them, on the panel's empty space or outside it, but not on a row.
    await page.keyboard.press("F5");
    // Twice: the first redraws the row's value under the pointer.
    for (let i = 0; i < 2; i++) await page.locator(".crt-opt").first().click();
    await expect(options).toBeVisible();
    await options.click({ position: { x: 10, y: (await options.boundingBox())!.height - 10 } });
    await expect(options).toBeHidden();
    await page.keyboard.press("F5");
    await page.locator(".crt-hdr .inv").click();
    await expect(options).toBeHidden();

    // Kept across a reload.
    await page.reload();
    await expect(page.locator("#home")).toBeVisible();
    await expect(page.locator("body")).toHaveAttribute("data-phos", "cyan");
    await expect(page.locator("body")).toHaveAttribute("data-fx", "glow scan curve flicker");
  });

  test("the address box takes only address characters", async ({ page }) => {
    await page.goto(TINY);
    await expect(page.locator("#home")).toBeVisible();
    const box = page.locator("#address");
    await box.pressSequentially("Hello, World!");
    await expect(box).toHaveValue("helloorld");
    // Pasted as links show it, with its `0.`; the caret stays among what's kept.
    await box.fill("0.ab");
    await expect(box).toHaveValue("ab");
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.type("x-Z");
    await expect(box).toHaveValue("ab");
    await page.keyboard.type("c");
    await expect(box).toHaveValue("acb");
  });

  test("what doesn't fit scrolls a row at a time, with its scrollbar", async ({ page }) => {
    /** `id`'s scroll in rows, and whether its bar shows. */
    const scrolled = (id: string) =>
      page.evaluate((id) => {
        const el = document.getElementById(id)!;
        return { rows: Math.round(el.scrollTop / parseFloat(getComputedStyle(el).lineHeight)), bar: !document.getElementById(`${id}-sb`)!.hidden };
      }, id);
    await page.goto(TINY);
    await expect(page.locator("#home")).toBeVisible();
    // Home fits a desktop's screen; a long address doesn't fit its box's 2 rows.
    await expect.poll(() => scrolled("doc")).toEqual({ rows: 0, bar: false });
    // Typed, the box follows the caret to the end; back to its start, its `0.` shows.
    await page.locator("#address").fill("a".repeat(400));
    await page.keyboard.press("Control+Home");
    await expect.poll(() => scrolled("address")).toEqual({ rows: 0, bar: true });
    await expect(page.locator("#address-box .pre")).toHaveCSS("visibility", "visible");
    // A wheel click is a row; the box's ▼ another.
    await page.locator("#address").hover();
    await page.mouse.wheel(0, 100);
    await expect.poll(() => scrolled("address")).toEqual({ rows: 1, bar: true });
    // The `0.` is on the first line, scrolled out of view.
    await expect(page.locator("#address-box .pre")).toHaveCSS("visibility", "hidden");
    await page.locator("#address-sb .dn").click();
    await expect.poll(() => scrolled("address")).toEqual({ rows: 2, bar: true });

    // A phone held sideways has a few rows: home doesn't fit, and the keys scroll it, out of the box.
    await page.setViewportSize({ width: 740, height: 320 });
    await page.locator("#address").blur();
    await expect.poll(() => scrolled("doc")).toEqual({ rows: 0, bar: true });
    await expect(page.locator("#doc-sb .up")).toHaveClass(/off/);
    await page.keyboard.press("ArrowDown");
    await expect.poll(() => scrolled("doc")).toEqual({ rows: 1, bar: true });
    await page.keyboard.press("End");
    await expect(page.locator("#doc-sb .dn")).toHaveClass(/off/);
  });

  test.describe("on a phone", () => {
    test.use({ viewport: { width: 390, height: 844 } });

    test("the touch bar opens, finds and leaves find; ≡ opens options", async ({ page }) => {
      const [a] = golden.documents;
      const button = (name: string) => page.locator("#touch").getByRole("button", { name, exact: true });
      const press = (name: string) => button(name).click();
      await page.goto(TINY);
      await expect(page.locator("#home")).toBeVisible();
      await expect(page.locator("#keys")).toBeHidden();
      expect((await page.locator("#touch button").first().boundingBox())!.height).toBeGreaterThanOrEqual(46);
      await expect(page.locator("#touch")).toHaveText(["◀", "RANDOM", "FIND", "OPEN", "▶"].join(""));

      await page.locator("#address").fill(a.address);
      await press("OPEN");
      await ended(page, a);
      await press("FIND");
      await expect(page.locator("#find-text")).toBeFocused();
      await expect(page.locator("#touch")).toContainText("BACK");
      // FIND is a toggle, lit while it's on, not only while hovered.
      await page.mouse.move(0, 0);
      await expect(button("FIND")).not.toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
      await page.locator("#find-text").fill(TEXT);
      await page.keyboard.press("Enter");
      await expect(page.locator("#status")).toHaveText(/^FOUND/);
      await press("BACK");
      await expect(page.locator("#reader")).toBeVisible();
      await expect(page.locator("#touch")).toContainText("RANDOM");

      // ≡ opens options; a tap on a row changes it, and on the screen outside them closes them.
      const options = page.locator("#options");
      const row = (label: string) => options.locator(".crt-opt").filter({ has: page.getByText(label, { exact: true }) });
      await page.getByRole("button", { name: "OPTIONS", exact: true }).click();
      await expect(options).toBeVisible();
      await expect(page.locator(".crt-about")).toBeHidden();
      await row("PHOSPHOR").click();
      await expect(page.locator("body")).toHaveAttribute("data-phos", "green");
      await page.locator(".crt-hdr .inv").click();
      await expect(options).toBeHidden();
      // The self-test, from options; a tap on it goes back to them, and doesn't close them too.
      await page.getByRole("button", { name: "OPTIONS", exact: true }).click();
      await row("SELF-TEST").click();
      await expect(page.locator("#selftest")).toBeVisible();
      await page.locator("#selftest").click();
      await expect(page.locator("#selftest")).toBeHidden();
      await expect(options).toBeVisible();
      // Help is in options on phones.
      await row("HELP").click();
      await expect(page.locator("#help")).toBeVisible();
      await page.locator("#help").click();
      await expect(page.locator("#help")).toBeHidden();
    });
  });
});
