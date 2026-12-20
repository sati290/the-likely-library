// The app's view: index.html's screen per state of ./app.ts, its
// text from ./boot.ts and ./screen.ts. Help, options, and find's box before a find, are the view's
// own: they change nothing in the engine, so a page being retrieved goes on under them. So are the
// settings options change, kept in the browser.
import { isPanel, stopped, type App, type Load, type State } from "./app";
import { failure, megabytes, meter } from "./boot";
import { addressChars, addressOf, command, optionKey, scroll, type Scroll } from "./keys";
import { autoSize } from "./layout";
import { change, CHOOSABLE, OPTIONS, restore, SELFTEST_ROW, STORAGE_KEY, type Settings } from "./options";
import { scrollbar } from "./scroll";
import { ending, failedAction, failureCode, finding, goes, KEYS, keys, optionRows, optionValue, ROW_AFTER, ROW_LABELS, selfTest, shade, showsFind, status, touch, TOUCH, warning, type Key, type Overlay, type Panel } from "./screen";

/** The element `id` of `doc`. */
const elementOf = (doc: Document) => <T extends HTMLElement>(id: string) => doc.getElementById(id) as T;

/** The token spans of a page, kept between frames so a page arriving only adds its new tokens. */
type Shown = { address: string; page: number };

export class View {
  /** What the view shows over the state. */
  readonly overlay: Overlay = { finder: false };
  /** The options row chosen, by the keys or the mouse (`OPTIONS`' index). */
  #chosen = 0;
  /** The options rows, and the value each shows. */
  readonly #rows: { row: HTMLElement; value: HTMLElement; shown?: string }[];
  readonly #doc: Document;
  readonly #byId: ReturnType<typeof elementOf>;
  readonly #edition: string;
  #state: State | undefined;
  /** The page whose tokens are in `#text`. */
  #shown: Shown | undefined;
  /** The document address last put in the address box. */
  #address: string | undefined;
  /** The page being retrieved: when, and at how many tokens, it was first drawn, for its rate. */
  #retrieving: (Shown & { since: number; from: number }) | undefined;
  /** The HTML last written to each element by `#html`. */
  readonly #written = new Map<string, string>();
  /** Scrolls the document area, as the keys do. */
  readonly scroll: (step: Scroll) => void;

  /** Fills in what `load` loads, `model` naming its GGUF. */
  constructor(doc: Document, load: Load, model: string) {
    this.#doc = doc;
    this.#byId = elementOf(doc);
    this.#edition = load.edition;
    this.#text("edition", load.edition);
    this.#text("hdr-edition", load.edition.toUpperCase());
    this.#text("model", model.toUpperCase());
    this.#text("gguf", load.gguf.slice(0, 8));
    this.#text("engine", load.engine ? `WASM, 1 THREAD, ${load.engine.slice(0, 8)}` : "NOT BUILT: python tools/engine.py build");
    // What index.html's inline script put in place, checked.
    let kept = null;
    try {
      kept = localStorage.getItem(STORAGE_KEY);
    } catch {
      // Storage refused (a privacy setting): the defaults, and nothing kept.
    }
    Object.assign(doc.body.dataset, restore(kept));
    this.#byId("opts").innerHTML = optionRows();
    this.#rows = [...this.#byId("opts").querySelectorAll<HTMLElement>(".crt-opt")].map((row) => ({ row, value: row.querySelector(".v")! }));
    this.#options();
    this.chosen = 0;
    this.#byId("keys").innerHTML = KEYS.map(([id, cap, label]) => {
      const shown = ROW_LABELS[id] ?? label;
      const text = shown ? ` <span id="key-${id}-label">${shown}</span>` : "";
      // Named for what it does where the row shows less.
      const name = shown === label ? "" : ` aria-label="${cap} ${label}"`;
      const after = ROW_AFTER[id] ? `<span class="after">${ROW_AFTER[id]}</span>` : "";
      return `<button class="crt-key" id="key-${id}"${name}><span class="inv">${cap}</span>${text}</button>${after}`;
    }).join("");
    // The touch bar's buttons, their labels and actions set as they're drawn.
    this.#byId("touch").replaceChildren(...TOUCH.map(() => doc.createElement("button")));
    for (const id of ["address", "find-text"]) {
      autoSize(this.#byId<HTMLTextAreaElement>(id));
      scrollbar(this.#byId(id), this.#byId(`${id}-sb`), false);
    }
    this.scroll = scrollbar(this.#byId("doc"), this.#byId("doc-sb"), true);
    const clock = () => this.#text("clock", new Date().toTimeString().slice(0, 8));
    clock();
    setInterval(clock, 1000);
  }

  /** Unchanged text isn't written again: the boot screen draws every frame while loading. */
  #text(id: string, value: string) {
    const element = this.#byId(id);
    if (element.textContent !== value) element.textContent = value;
  }

  #html(id: string, value: string) {
    if (this.#written.get(id) === value) return;
    this.#written.set(id, value);
    this.#byId(id).innerHTML = value;
  }

  /** Sets a box's value, as the app changes it rather than the reader. */
  #value(id: string, value: string) {
    this.#byId<HTMLTextAreaElement>(id).value = value;
    this.#changed(id);
  }

  /** Tells what follows box `id` (its fit where `field-sizing` isn't supported, layout.ts's
   * autoSize, and its scrollbar) that it changed in a way the reader didn't type. */
  #changed(id: string) {
    this.#byId(id).dispatchEvent(new Event("input"));
  }

  /** The settings, as the root has them. */
  get settings(): Settings {
    const { phos = "", font = "", fx = "" } = this.#doc.body.dataset;
    return { phos, font, fx };
  }

  /** Puts `settings` in place, and keeps them. */
  set settings(settings: Settings) {
    const font = settings.font !== this.#doc.body.dataset.font;
    Object.assign(this.#doc.body.dataset, settings);
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
    } catch {
      // Storage refused or full: they last until the page closes.
    }
    // Another font wraps the boxes and the document differently: refit them, and their
    // scrollbars, once it's loaded. Loaded by name: `fonts.ready` read now is the old font's,
    // already settled, before the new one has been asked for.
    if (font) {
      const refit = () => ["address", "find-text", "doc"].forEach((id) => this.#changed(id));
      void this.#doc.fonts.load(`1em ${getComputedStyle(this.#doc.body).getPropertyValue("--font")}`).then(refit, refit);
    }
    this.#options();
  }

  /** The options row chosen. */
  get chosen(): number {
    return this.#chosen;
  }

  /** Chooses options row `row`, lit. */
  set chosen(row: number) {
    this.#rows[this.#chosen]?.row.classList.remove("is-hover");
    this.#chosen = row;
    this.#rows[row]?.row.classList.add("is-hover");
  }

  /** Draws `state`, or the last state again after the overlay changed. */
  draw(state = this.#state): void {
    if (!state) return;
    const previous = this.#state;
    this.#state = state;
    // Find's box closes when find does.
    if (previous?.name === "find" && state.name !== "find") this.overlay.finder = false;
    // And for a new link this edition can't open, so home's warning shows.
    const foreign = (s?: State) => (s && "foreign" in s ? s.foreign : undefined);
    if (foreign(state) && foreign(state) !== foreign(previous)) this.overlay.finder = false;
    // Nothing but the error popup's retry is open to the reader.
    if (stopped(state)) this.overlay.panel = undefined;
    // And with find off: a find that went off may never have been drawn.
    if ("findOff" in state && state.findOff) this.overlay.finder = false;
    const { overlay } = this;
    const finder = showsFind(state, overlay);
    const byId = this.#byId;
    const reading = state.name !== "loading" && state.name !== "error";
    this.#doc.body.classList.toggle("crt-boot", !reading);
    byId("loading").hidden = state.name !== "loading";
    byId("error").hidden = state.name !== "error";

    switch (state.name) {
      case "loading":
        // The meters' widths, desktop and mobile.
        this.#text("meter", meter(state.done, state.total, 40));
        this.#text("meter-m", meter(state.done, state.total, 16));
        this.#text("bytes", megabytes(state.done, state.total));
        return;
      case "error": {
        const { step, headline, advice } = failure(state.error.name);
        this.#text("step", step);
        this.#text("headline", headline);
        this.#text("advice", advice);
        this.#text("failure", `${state.error.name}: ${state.error.message}`);
        // Enter retries.
        byId("retry").focus();
        return;
      }
    }

    this.#text("cap", state.cap.toLocaleString("en"));
    byId("help").hidden = overlay.panel !== "help";
    byId("options").hidden = overlay.panel !== "options";
    byId("selftest").hidden = state.name !== "selftest";
    const popup = state.failure;
    byId("failed").hidden = !popup;
    if (popup) {
      this.#text("failed-action", failedAction(popup));
      this.#text("failed-code", failureCode(popup.error));
      const { restart } = popup;
      // The retry, until it's pressed; then its load.
      byId("failed-retry").hidden = !!restart;
      byId("failed-restart").hidden = !restart;
      if (restart) {
        // Shorter on phones, so it fits beside RESTARTING on the narrowest.
        this.#text("failed-meter", meter(restart.done, restart.total, 16));
        this.#text("failed-meter-m", meter(restart.done, restart.total, 10));
      }
      // Enter retries.
      else if (!previous || !stopped(previous)) byId("failed-retry").focus();
    }
    // The self-test's panel is over what was shown: the document area stays as it was.
    if (state.name !== "selftest") {
      for (const [box, field, shown] of [["address-box", "address", !finder], ["find-box", "find-text", finder]] as const) {
        const element = byId(box);
        // Refit as it's shown: hidden, a box can't be measured (layout.ts's autoSize).
        if (element.hidden && shown) {
          element.hidden = false;
          this.#changed(field);
        } else element.hidden = !shown;
      }
      byId("home").hidden = finder || state.name !== "home";
      byId("reader").hidden = finder || state.name === "home";
      byId("finder").hidden = !finder;
      this.#html("warning", warning(state, this.#edition));
    }
    if (finder) this.#html("finder", finding(state, this.#edition));
    if (state.name === "find") {
      const field = byId<HTMLTextAreaElement>("find-text");
      if (field.value !== state.text && this.#doc.activeElement !== field) this.#value("find-text", state.text);
    }
    if (state.name === "selftest") this.#html("selftest-body", selfTest(state, this.#edition, import.meta.env.VITE_COMMIT));

    // The address box follows the document open.
    const address = state.name === "home" ? undefined : "page" in state ? state.page.address : this.#address;
    if (address !== this.#address) {
      this.#address = address;
      this.#value("address", address ?? "");
    }
    if ("page" in state) this.#page(state);
    this.#html("status", status(state, overlay, this.#rate(state)).map((part) => `<span>${part}</span>`).join(""));

    const shown = keys(state, overlay);
    const { off, hot } = shown;
    this.#text("key-open-label", goes(state, overlay) ? "GO" : "OPEN");
    for (const [id] of KEYS) {
      const key = byId<HTMLButtonElement>(`key-${id}`);
      key.disabled = off.includes(id);
      key.classList.toggle("hot", hot === id);
    }
    const buttons = byId("touch").children as HTMLCollectionOf<HTMLButtonElement>;
    touch(state, overlay, shown).forEach(({ action, name, label, off, hot, on }, i) => {
      const button = buttons[i];
      if (button.dataset.action !== action || button.textContent !== label) {
        button.dataset.action = action;
        button.textContent = label;
        button.setAttribute("aria-label", name);
      }
      button.disabled = off;
      button.classList.toggle("hot", hot);
      button.classList.toggle("on", on);
    });
  }

  /** The options rows' values, as the settings have them. */
  #options() {
    const { settings } = this;
    this.#rows.forEach((row, i) => {
      const html = optionValue(settings, OPTIONS[i]);
      if (row.shown !== html) row.value.innerHTML = row.shown = html;
    });
  }

  /** The page's tokens, a span each shaded by its bits, and what follows them. */
  #page(state: Extract<State, { page: unknown }>) {
    const { page } = state;
    const text = this.#byId("text");
    const area = this.#byId("doc");
    const same = this.#shown?.address === page.address && this.#shown.page === page.page;
    if (!same || text.childElementCount > page.pieces.length) {
      text.replaceChildren();
      area.scrollTop = 0;
      this.#shown = { address: page.address, page: page.page };
    }
    // The page's end, and what follows it once it's done, stays in view unless the reader has scrolled up.
    // Measured only when they change: it forces a layout.
    const end = ending(state, this.#edition);
    const following =
      (state.name === "retrieving" || (same && this.#written.get("ending") !== end)) &&
      area.scrollTop + area.clientHeight >= area.scrollHeight - 1;
    // The last token shown may have grown: a character completed at the document's end.
    const last = text.lastElementChild;
    const grown = page.pieces[text.childElementCount - 1]?.text;
    if (last && last.textContent !== grown) last.textContent = grown;
    for (const { text: piece, bits } of page.pieces.slice(text.childElementCount)) {
      const span = this.#doc.createElement("span");
      span.className = "tok";
      span.textContent = piece;
      span.title = `${bits.toFixed(2)} bits`;
      span.style.setProperty("--s", shade(bits).toFixed(2));
      text.append(span);
    }
    this.#html("ending", end);
    // Clamped to the end, without measuring again.
    if (following) area.scrollTop = Number.MAX_SAFE_INTEGER;
  }

  /** Tokens a second while a page is retrieved, once there's a second to go on. */
  #rate(state: State): number | undefined {
    // Catching up isn't the page arriving: its count starts once that's done.
    if (state.name !== "retrieving" || state.catchingUp !== undefined) return (this.#retrieving = undefined);
    const { page } = state;
    const now = performance.now();
    const r = this.#retrieving;
    // A page opened again from its start is a new count.
    if (r?.address !== page.address || r.page !== page.page || page.pieces.length < r.from) {
      this.#retrieving = { address: page.address, page: page.page, since: now, from: page.pieces.length };
      return;
    }
    const seconds = (now - r.since) / 1000;
    return seconds >= 1 ? (page.pieces.length - r.from) / seconds : undefined;
  }
}

/** Wires index.html's controls and keys to `app`, drawn by `view`. */
export function controls(doc: Document, app: App, view: View): void {
  const byId = elementOf(doc);
  const address = byId<HTMLTextAreaElement>("address");
  const findText = byId<HTMLTextAreaElement>("find-text");
  const { overlay } = view;
  // The app's state, not the one last drawn: a change is drawn at the next frame.
  const redraw = () => view.draw(app.state);

  /** Leaves what has focus: the keys are the panel's, not a field's or a button's. */
  const blur = () => (doc.activeElement as HTMLElement | null)?.blur();

  const actions = {
    help: () => toggle("help"),
    options() {
      // From the self-test, back to them.
      if (app.state.name === "selftest") return actions.back();
      view.chosen = 0;
      toggle("options");
    },
    open() {
      const state = app.state;
      // In find, what it found; until then it goes: finds the text in the box, unless it's finding it.
      if (state.name === "find" && state.found) return void app.open(state.found.address);
      if (goes(state, overlay)) {
        const text = findText.value;
        if (state.name === "find" && state.finding && state.text === text) return;
        if (text.trim()) void app.find(text);
        else findText.focus();
        return;
      }
      // The address typed, or the field to type it in.
      if (address.value) void app.open(address.value);
      else address.focus();
    },
    random() {
      overlay.finder = false;
      void app.random();
    },
    find() {
      // FIND again leaves it, as F4 does.
      if (overlay.finder || app.state.name === "find") return actions.back();
      // From the self-test, its panel closes first: find's box isn't shown under it.
      if (app.state.name === "selftest") app.back();
      overlay.finder = true;
      // The app's state, not the one last drawn: back's is drawn at the next frame.
      view.draw(app.state);
      findText.focus();
    },
    prev: () => app.prev(),
    next: () => void app.next(),
    stop: () => app.stop(),
    back() {
      // The self-test is reached from options, and goes back to them, its row chosen.
      if (app.state.name === "selftest") [overlay.panel, view.chosen] = ["options", SELFTEST_ROW];
      if (isPanel(app.state.name)) app.back();
      overlay.finder = false;
      redraw();
      blur();
    },
    selftest() {
      overlay.finder = false;
      void app.selfTest();
    },
    retry: () => void app.retry(),
  };
  /** Opens panel `panel`, or closes it if it's open, the keys its own. */
  function toggle(panel: Panel) {
    overlay.panel = overlay.panel === panel ? undefined : panel;
    blur();
    redraw();
  }
  /** Runs `action`: any but the open panel's own closes it. Under the error popup, only its retry
   * runs. */
  const run = (action: keyof typeof actions) => {
    if (stopped(app.state) && action !== "retry") return;
    if (overlay.panel && action !== overlay.panel) {
      overlay.panel = undefined;
      redraw();
    }
    actions[action]();
  };
  /** Acts on options row `row`: changes its setting (`dir` as `change`'s), or runs it, but not
   * backwards. */
  const act = (row: number, dir: -1 | 0 | 1) => {
    const option = OPTIONS[row];
    if (!("run" in option)) view.settings = change(view.settings, option, dir);
    else if (dir >= 0) run(option.run);
  };

  for (const [id] of KEYS) byId(`key-${id}`).addEventListener("click", () => run(id));
  byId("touch").addEventListener("click", (event) => {
    const button = (event.target as Element).closest<HTMLButtonElement>("button[data-action]");
    if (!button) return;
    const action = button.dataset.action as keyof typeof actions;
    // As a key does: the bar is drawn at the next frame, so the button may be off by now.
    if (keys(app.state, overlay).off.includes(action as Key)) return;
    run(action);
  });
  byId("menu").addEventListener("click", () => run("options"));
  byId("retry").addEventListener("click", () => void app.load());
  byId("failed-retry").addEventListener("click", () => run("retry"));
  // A click or tap on a row acts on it, as Enter does; the mouse chooses the row it's over.
  const row = (event: Event) => (event.target as Element).closest<HTMLButtonElement>(".crt-opt");
  byId("opts").addEventListener("click", (event) => {
    const button = row(event);
    if (!button) return;
    view.chosen = Number(button.dataset.row);
    // The keys go on choosing from here, not from the button the click focused.
    button.blur();
    act(view.chosen, 1);
  });
  // The mouse chooses the row it's over, and Tab the row it focuses: the keys act on that one.
  for (const type of ["mousemove", "focusin"]) {
    byId("opts").addEventListener(type, (event) => {
      const button = row(event);
      if (button) view.chosen = Number(button.dataset.row);
    });
  }
  // A tap on help closes it, but not on a button or link in it.
  byId("help").addEventListener("click", (event) => !(event.target as Element).closest("button, a") && run("help"));
  // A click on the screen, in the panel or outside it, leaves the self-test, back to options, or
  // closes options; not on a button or link, which does its own. Their path as dispatched: a row's
  // value is redrawn as it's clicked, and the target in it is gone from the page by now.
  doc.querySelector(".crt-tty")!.addEventListener("click", (event) => {
    if (event.composedPath().some((node) => node instanceof Element && node.matches("button, a"))) return;
    if (app.state.name === "selftest") run("back");
    else if (overlay.panel === "options") run("options");
  });
  // A link to an address opens it here; it's a link to copy, or to open in another tab.
  byId("doc").addEventListener("click", (event) => {
    const a = (event.target as Element).closest<HTMLAnchorElement>("a[data-open]");
    if (!a || event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    // Under the error popup, only its retry runs.
    if (stopped(app.state)) return;
    overlay.finder = false;
    void app.open(a.dataset.open!);
  });
  // Enter in a box: opens the address, or finds the text.
  address.addEventListener("keydown", (event) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    run("open");
  });
  // The box keeps only address characters, the caret where it was among them: whether it changed.
  const keep = (): boolean => {
    const { value, selectionEnd } = address;
    const kept = addressOf(value);
    if (kept === value) return false;
    const after = addressChars(value.slice(selectionEnd)).length;
    address.value = kept;
    address.selectionStart = address.selectionEnd = kept.length - after;
    return true;
  };
  // Captured, so the box's fit and scrollbar, listening on it too, see it filtered. Not while a
  // phone's keyboard composes a word, which a changed value breaks: once it's composed.
  address.addEventListener("input", (event) => void (!(event as InputEvent).isComposing && keep()), { capture: true });
  address.addEventListener("compositionend", () => keep() && address.dispatchEvent(new Event("input")));
  // A changed text clears what was found for the last one.
  findText.addEventListener("input", () => app.edit(findText.value));
  findText.addEventListener("keydown", (event) => {
    if (event.key !== "Enter") return;
    event.preventDefault();
    if (findText.value.trim()) void app.find(findText.value);
  });

  doc.addEventListener("keydown", (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const typing = event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement;
    const state = app.state;
    // Under the error popup, only Enter does anything: it retries.
    if (stopped(state)) {
      if (event.key === "Enter") {
        event.preventDefault();
        run("retry");
      }
      return;
    }
    const name = showsFind(state, overlay) ? "find" : state.name;
    const over = overlay.panel;
    const action = command(event.key, name, typing, over);
    const option = over === "options" && !action ? optionKey(event.key, typing) : undefined;
    if (option) {
      event.preventDefault();
      if ("choose" in option) {
        // A focused row stays lit as focused: it lets go, so only the row chosen is.
        if ((event.target as Element).closest?.(".crt-opt")) blur();
        view.chosen = (view.chosen + option.choose + CHOOSABLE) % CHOOSABLE;
        return;
      }
      // Held, only choosing repeats.
      if (!event.repeat) act(view.chosen, option.change);
      return;
    }
    if (!action) {
      const step = scroll(event.key, name, typing, over);
      // Space on a button presses it.
      if (!step || (event.key === " " && event.target instanceof HTMLButtonElement)) return;
      event.preventDefault();
      return view.scroll(step);
    }
    event.preventDefault();
    // Held, only the arrows repeat: a held F3 would open a document, and push a history entry, per repeat.
    if (event.repeat && action !== "prev" && action !== "next") return;
    // A key presses its button, so it does nothing where the button is off.
    if (keys(state, overlay).off.includes(action as Key)) return;
    run(action);
  });
}
