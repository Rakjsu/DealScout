import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { I18nProvider } from "../i18n";
import { FOCUS_TTL_MS } from "../lib/offersFilter";
import Offers from "./Offers";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const ROW = { appid: 10, name: "Alpha", kind: "sale", discount: 50, price: 1000, currency: "USD", at: 1_700_000_000 };
const OTHER = { appid: 20, name: "Beta", kind: "free", discount: 100, price: 0, currency: "USD", at: 1_700_000_100 };

let root: Root;
let host: HTMLElement;
let scroll: ReturnType<typeof vi.fn>;
let release: () => void;
let rows: unknown[];

const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const kindSelect = () => host.querySelector("select") as HTMLSelectElement;

function render(focus: { appid: number; n: number } | null, onHandled: () => void) {
  return act(async () => {
    root.render(createElement(I18nProvider, null, createElement(Offers, { focus, onHandled })));
  });
}
async function setKind(value: string) {
  const sel = kindSelect();
  await act(async () => {
    sel.value = value;
    sel.dispatchEvent(new Event("change", { bubbles: true }));
  });
}

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  scroll = vi.fn();
  rows = [OTHER, ROW];
  // jsdom has no scrollIntoView.
  Element.prototype.scrollIntoView = scroll as unknown as Element["scrollIntoView"];
  const gate = new Promise<void>((r) => { release = r; });
  mockIPC(async (cmd) => {
    if (cmd === "get_alert_log") { await gate; return rows; }
    if (cmd === "get_muted" || cmd === "get_only_low") return [];
    return null;
  }, { shouldMockEvents: true });
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => { root.unmount(); });
  host.remove();
  clearMocks();
});

describe("Offers notification focus", () => {
  it("waits for the history, clears the filter that hides the row, scrolls once and consumes the request", async () => {
    const onHandled = vi.fn();
    const focus = { appid: 10, n: Date.now() };
    await render(focus, onHandled);
    expect(scroll).not.toHaveBeenCalled(); // still loading
    expect(onHandled).not.toHaveBeenCalled();
    release();
    await flush();
    expect(host.querySelectorAll("tbody tr").length).toBe(2);
    expect(scroll).toHaveBeenCalledTimes(1);
    expect(onHandled).toHaveBeenCalledTimes(1);

    // Same request again (re-render): not acted on twice.
    await render(focus, onHandled);
    expect(scroll).toHaveBeenCalledTimes(1);
  });

  it("clears a filter that hides the row before scrolling", async () => {
    release();
    await render(null, vi.fn());
    await flush();
    await setKind("free");
    expect(host.querySelectorAll("tbody tr").length).toBe(1);
    const onHandled = vi.fn();
    await render({ appid: 10, n: Date.now() }, onHandled);
    await flush();
    expect(kindSelect().value).toBe("all");
    expect(host.querySelectorAll("tbody tr").length).toBe(2);
    expect(scroll).toHaveBeenCalledTimes(1);
    expect(onHandled).toHaveBeenCalledTimes(1);
  });

  it("draws the rows in parts, and a click on a row past the first part draws up to it before scrolling", async () => {
    // Newest first: appid 1000 is the newest, appid 1129 the oldest (row 130).
    rows = Array.from({ length: 130 }, (_, i) => ({ ...ROW, appid: 1000 + i, name: "Game " + i, at: 1_700_000_000 - i }));
    release();
    await render(null, vi.fn());
    await flush();
    expect(host.querySelectorAll("tbody tr").length).toBe(100);
    expect(host.textContent).toContain("30");
    const onHandled = vi.fn();
    await render({ appid: 1129, n: Date.now() }, onHandled);
    await flush();
    expect(host.querySelectorAll("tbody tr").length).toBe(130);
    expect(host.querySelector("#offer-" + `${rows[129] ? (rows[129] as typeof ROW).at : 0}-1129-sale-`)).not.toBeNull();
    expect(scroll).toHaveBeenCalledTimes(1);
    expect(onHandled).toHaveBeenCalledTimes(1);
  });

  it("an old request is consumed without clearing the filter or scrolling", async () => {
    release();
    await render(null, vi.fn());
    await flush();
    await setKind("free");
    const onHandled = vi.fn();
    await render({ appid: 10, n: Date.now() - FOCUS_TTL_MS - 1000 }, onHandled);
    await flush();
    expect(onHandled).toHaveBeenCalledTimes(1);
    expect(scroll).not.toHaveBeenCalled();
    expect(kindSelect().value).toBe("free");
    expect(host.querySelectorAll("tbody tr").length).toBe(1);
  });

  it("an old request is consumed even before the history has loaded", async () => {
    const onHandled = vi.fn();
    await render({ appid: 10, n: Date.now() - FOCUS_TTL_MS - 1000 }, onHandled);
    expect(onHandled).toHaveBeenCalledTimes(1);
    release();
    await flush();
    expect(scroll).not.toHaveBeenCalled();
  });
});
