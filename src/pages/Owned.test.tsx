import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Fragment, act, createElement, type FunctionComponent } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { I18nProvider } from "../i18n";
import type { MissingDlc, OwnedMark } from "../lib/api";
import type { BestDeal } from "../lib/deals";
import { BAR_MS } from "../lib/Owned";
import Deals from "./Deals";
import MissingDlcs from "./MissingDlcs";
import Wishlist from "./Wishlist";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const price = { currency: "BRL", initial: 4000, final: 2000, discountPercent: 50 };
const app = (appid: number, name: string, kind = "dlc") => ({ appid, name, kind, isFree: false, dlc: [], headerImage: null, price });
const missing = (gameAppid: number, gameName: string, appid: number, name: string): MissingDlc => ({ gameAppid, gameName, dlc: app(appid, name) });
const SCAN = [
  missing(100, "Game A", 11, "Pack One"), missing(100, "Game A", 12, "Pack Two"), missing(100, "Game A", 13, "Pack Zed"),
  missing(200, "Game B", 21, "Solo Pack"), missing(300, "Game C", 31, "Last Pack"),
];
const WISH = [app(1, "Alpha", "game"), app(2, "Beta Pack"), app(3, "Gamma", "game"), app(4, "Delta Pack")];
const deal = (d: ReturnType<typeof app>, gameName: string | null): BestDeal => ({ ...d, gameName, gameAppid: gameName ? 100 : null });
const DEALS = [deal(app(1, "Alpha", "game"), null), deal(app(2, "Beta Pack"), null), deal(app(11, "Pack One"), "Game A"), deal(app(14, "Game A Music", "music"), "Game A")];

let root: Root;
let host: HTMLElement;
let marks: OwnedMark[];
let calls: (OwnedMark & { owned: boolean })[];
let fails: { kind: string; code: string } | null;
let scanData: MissingDlc[];
let dealData: BestDeal[];
let compared: number[][];
let asked: Record<string, number>;
let wishData: ReturnType<typeof app>[];

const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const settle = async () => { for (let i = 0; i < 4; i++) await flush(); };
const plain = (s: string | null | undefined) => (s ?? "").replace(/[\s\u00a0\u202f]+/g, " ").trim();
const listed = (id: number) => !marks.some((m) => m.appid === id);
const $ = <T extends HTMLElement = HTMLElement>(sel: string, scope: ParentNode = host) => scope.querySelector<T>(sel);
const own = (id: number, scope: ParentNode = host) => $<HTMLButtonElement>(`[data-own="${id}"]`, scope);
const bar = (scope: ParentNode = host) => plain($(".owned-bar-text", scope)?.textContent);
const names = () => [...host.querySelectorAll("tbody .item-name")].map((n) => n.firstChild?.textContent);
const button = (re: RegExp, scope: ParentNode = host) => [...scope.querySelectorAll("button")].find((b) => re.test(plain(b.textContent)));
const click = async (el: Element | null | undefined) => {
  expect(el).toBeTruthy();
  await act(async () => { (el as HTMLElement).focus(); (el as HTMLElement).click(); });
  await settle();
};

async function mount(...pages: FunctionComponent<any>[]) {
  const all = pages.map((p, i) => createElement("div", { key: i, className: "panel" }, createElement(p, { onGoTo: () => {} })));
  await act(async () => { root.render(createElement(I18nProvider, null, createElement(Fragment, null, ...all))); });
  await settle();
}

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  localStorage.setItem("dealscout_lang", "pt-BR");
  localStorage.setItem("dealscout_dlc_sort", JSON.stringify({ sort: "name" }));
  localStorage.setItem("dealscout_dlc_expand_all", JSON.stringify({ all: true }));
  localStorage.setItem("dealscout_deals_filters", JSON.stringify({ sort: "name", showMusic: true }));
  localStorage.setItem("dealscout_wishlist_view", JSON.stringify({ sort: "name" }));
  marks = []; calls = []; fails = null; scanData = SCAN; dealData = DEALS; compared = []; asked = {}; wishData = WISH;
  // Like the backend: the scan, the offers and the bundles come without the marked items; the wishlist does not.
  mockIPC(async (cmd, args) => {
    asked[cmd] = (asked[cmd] ?? 0) + 1;
    if (cmd === "get_owned_marks") return [...marks];
    if (cmd === "set_owned_mark") {
      const a = args as unknown as OwnedMark & { owned: boolean };
      if (fails) throw fails;
      calls.push(a);
      marks = marks.filter((m) => m.appid !== a.appid);
      if (a.owned) marks.push({ appid: a.appid, name: a.name, game: a.game });
      await emit("owned-changed");
      return [...marks];
    }
    if (cmd === "last_scan") return { items: scanData.filter((m) => listed(m.dlc.appid)), failedGames: 0, failedItems: 0, scannedAt: 1_700_000_000, bundles: [] };
    if (cmd === "best_deals") return {
      deals: dealData.filter((d) => listed(d.appid)), hasLists: true,
      buying: [{ appid: 11, name: "Pack One", dlc: true, auto: false, state: listed(11) ? "onSale" : "gone" }],
    };
    if (cmd === "last_wishlist" || cmd === "get_wishlist") return { items: wishData, entries: [], failed: 0, savedAt: 1_700_000_000 };
    if (cmd === "compare_prices") {
      const ids = (args as { ids: number[] }).ids;
      compared.push(ids);
      return { items: {}, hasGgdealsKey: true, hasItadKey: false, ggdealsError: null, itadError: null };
    }
    if (cmd === "is_scanning") return false;
    if (cmd === "scan_missing_dlcs") return new Promise(() => {}); // a scan that is still running
    if (cmd === "get_muted" || cmd === "get_only_low" || cmd === "wishlist_bundles") return [];
    if (cmd === "history_lows") return {};
    if (cmd === "get_extra_cost") return 0;
    if (cmd === "get_watch") return { intervalHours: 6, running: false, last: null };
    return null;
  }, { shouldMockEvents: true });
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
});
afterEach(async () => {
  vi.useRealTimers();
  await act(async () => { root.unmount(); });
  host.remove();
  clearMocks();
});

describe("I have it: missing DLCs", () => {
  it("every row has the button, with the DLC's name and what it does", async () => {
    await mount(MissingDlcs);
    expect(host.querySelectorAll("[data-own]").length).toBe(SCAN.length);
    expect(own(11)!.getAttribute("aria-label")).toBe("Já tenho: Pack One");
    expect(own(11)!.title).toBe("Já tenho: a DLC sai das listas e dos avisos deste app; nada muda na Steam.");
    expect(host.textContent).not.toContain("marcada");
  });

  it("one click marks: the row leaves, the bar says so and the focus goes to the next row", async () => {
    await mount(MissingDlcs);
    await click(own(11));
    expect(calls).toEqual([{ appid: 11, name: "Pack One", game: "Game A", owned: true }]);
    expect(names()).not.toContain("Pack One");
    expect(bar()).toBe("Pack One marcada como “Já tenho”.");
    expect($(".owned-bar-text")!.getAttribute("role")).toBe("status");
    expect(document.activeElement).toBe(own(12));
    // The last row of the game: the focus goes to the one before. A new mark replaces the bar.
    await click(own(13));
    expect(document.activeElement).toBe(own(12));
    expect(bar()).toBe("Pack Zed marcada como “Já tenho”.");
    expect(host.querySelectorAll(".owned-bar").length).toBe(1);
  });

  it("when the game leaves with its last DLC, the focus goes to the next game's header", async () => {
    await mount(MissingDlcs);
    await click(own(21));
    expect($(`[data-group-head="200"]`)).toBeNull();
    expect(document.activeElement).toBe($(`[data-group-head="300"]`));
  });

  it("'Desfazer' brings the DLC back and puts the focus on its button", async () => {
    await mount(MissingDlcs);
    await click(own(11));
    await click(button(/^Desfazer$/));
    expect(calls[1]).toEqual({ appid: 11, name: "Pack One", game: "Game A", owned: false });
    expect(names()).toContain("Pack One");
    expect(document.activeElement).toBe(own(11));
    expect(bar()).toBe("Pack One voltou para as listas.");
    expect(button(/^Desfazer$/)).toBeUndefined();
  });

  it("keeps the search and the open games, and does not disturb a scan that is running", async () => {
    await mount(MissingDlcs);
    await click(button(/^Verificar meus jogos$/));
    await act(async () => { await emit("scan-progress", { phase: "dlcs", done: 3, total: 9 }); });
    await act(async () => {
      const el = $<HTMLInputElement>(".search-input")!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(el, "Pack");
      el.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
    await click($(`[data-group-head="300"]`)); // closed by the user
    await click(own(12));
    expect($<HTMLInputElement>(".search-input")!.value).toBe("Pack");
    expect($(`[data-group-head="300"]`)!.getAttribute("aria-expanded")).toBe("false");
    expect($(`[data-group-head="100"]`)!.getAttribute("aria-expanded")).toBe("true");
    expect(button(/^Verificar meus jogos$/)!.disabled).toBe(true);
    expect(host.textContent).toContain("3 de 9");
    expect(names()).toEqual(["Pack One", "Pack Zed", "Solo Pack"]);
  });

  it("a failed write keeps the row and says why; a full list is named", async () => {
    await mount(MissingDlcs);
    fails = { kind: "storage", code: "storage" };
    await click(own(11));
    expect(names()).toContain("Pack One");
    expect(bar()).toBe("");
    expect($('[role="alert"]')!.textContent).toContain("Não consegui guardar a marca de “Já tenho”.");
    // The next one that works clears it.
    fails = null;
    await click(own(12));
    expect($('[role="alert"]')).toBeNull();
    marks = Array.from({ length: 2000 }, (_, i) => ({ appid: 50_000 + i, name: "x", game: null }));
    await act(async () => { await emit("owned-changed"); });
    await settle();
    fails = { kind: "invalidInput", code: "invalidInput" };
    await click(own(11));
    expect($('[role="alert"]')!.textContent).toBe("A lista de “Já tenho” guarda no máximo 2000 itens.");
  });
});

describe("I have it: one press marks one DLC", () => {
  const key = async (el: Element, type: string, repeat = false) => {
    const e = new KeyboardEvent(type, { key: "Enter", repeat, bubbles: true, cancelable: true });
    await act(async () => { el.dispatchEvent(e); });
    return e.defaultPrevented;
  };

  it("ignores the second click of a double click, which lands on the row that moved up", async () => {
    await mount(MissingDlcs);
    const press = async (id: number, detail: number) => {
      await act(async () => { own(id)!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail })); });
      await settle();
    };
    await press(11, 1);
    await press(12, 2);
    expect(calls.map((c) => c.appid)).toEqual([11]);
    expect(names()).toContain("Pack Two");
    await press(12, 1);
    expect(calls.map((c) => c.appid)).toEqual([11, 12]);
  });

  it("ignores a held Enter wherever the focus goes, until the key is let go", async () => {
    await mount(Wishlist);
    expect(await key(own(2)!, "keydown")).toBe(false);
    await click(own(2));
    const next = document.activeElement!;
    expect(next.closest("tr")!.textContent).toContain("Delta Pack");
    // It would be marked too (or, on a game's row, its store page would open).
    expect(await key(next, "keydown", true)).toBe(true);
    expect(await key($(".controls input")!, "keydown", true)).toBe(true);
    await key(next, "keyup");
    expect(await key($(".controls input")!, "keydown", true)).toBe(false);
    // Held since before the button had the focus ("Undo" of the bar gives it back to the row).
    expect(await key(own(4)!, "keydown", true)).toBe(true);
  });
});

describe("I have it: the marked list", () => {
  const toggle = () => $<HTMLButtonElement>("[data-owned-toggle]");

  it("opens in the summary and 'Não tenho' takes the mark back, moving the focus along", async () => {
    marks = [{ appid: 11, name: "Pack One", game: "Game A" }, { appid: 12, name: "Pack Two", game: null }];
    await mount(MissingDlcs);
    expect($(".owned-box")!.textContent).toContain("2 marcadas como “Já tenho”");
    expect(toggle()!.textContent).toBe("Ver");
    expect(toggle()!.getAttribute("aria-expanded")).toBe("false");
    await click(toggle());
    expect(toggle()!.textContent).toBe("Fechar");
    expect(toggle()!.getAttribute("aria-expanded")).toBe("true");
    expect($(".owned-list")!.textContent).toContain("nada muda na Steam");
    expect([...host.querySelectorAll(".owned-name")].map((n) => n.textContent)).toEqual(["Pack Two", "Pack One · Game A"]);
    await click($(`[data-unown="12"]`));
    expect(calls).toEqual([{ appid: 12, name: "Pack Two", game: null, owned: false }]);
    expect(names()).toContain("Pack Two");
    expect(document.activeElement).toBe($(`[data-unown="11"]`));
    await click($(`[data-unown="11"]`));
    expect(toggle()).toBeNull();
    expect($(".owned-list")).toBeNull();
    expect(document.activeElement).toBe($(".controls input"));
  });

  it("is there when everything is marked, and draws 50 at a time", async () => {
    scanData = [SCAN[0]];
    marks = [{ appid: 11, name: "Pack One", game: "Game A" }, ...Array.from({ length: 60 }, (_, i) => ({ appid: 500 + i, name: `Old ${i}`, game: null }))];
    await mount(MissingDlcs);
    expect(host.textContent).toContain("Nenhuma DLC faltando.");
    await click(toggle());
    expect(host.querySelectorAll(".owned-list li").length).toBe(50);
    await click(button(/^Mostrar mais 11$/));
    expect(host.querySelectorAll(".owned-list li").length).toBe(61);
    // The last one of the list brings its row back without closing the list.
    await click($(`[data-unown="11"]`));
    expect(names()).toContain("Pack One");
    expect($(".owned-list")).toBeTruthy();
  });

  it("closes the bar when its mark is taken back from the list", async () => {
    await mount(MissingDlcs);
    await click(own(11));
    await click(toggle());
    await click($(`[data-unown="11"]`));
    expect(bar()).toBe("");
    expect($(".owned-bar")).toBeNull();
  });
});

describe("I have it: the bar", () => {
  const wait = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
  const fire = (el: Element, type: string) => act(async () => { el.dispatchEvent(new MouseEvent(type, { bubbles: true })); });

  it("leaves after 12 s, but not while pointed at or focused", async () => {
    await mount(MissingDlcs);
    vi.useFakeTimers();
    await act(async () => { own(11)!.click(); });
    await wait(10);
    expect(bar()).toContain("Pack One");
    await fire($(".owned-bar")!, "mouseover");
    await wait(BAR_MS * 2);
    expect(bar()).toContain("Pack One");
    await fire($(".owned-bar")!, "mouseout");
    await act(async () => { button(/^Desfazer$/)!.focus(); });
    await wait(BAR_MS * 2);
    expect(bar()).toContain("Pack One");
    await act(async () => { own(12)!.focus(); });
    await wait(BAR_MS - 100);
    expect(bar()).toContain("Pack One");
    await wait(200);
    expect(bar()).toBe("");
    // The live region stays, ready for the next message.
    expect($(".owned-bar-text")).toBeTruthy();
  });

  it("closing it gives the focus back to the row that had it, without scrolling the list", async () => {
    await mount(MissingDlcs);
    await click(own(11));
    const focus = vi.spyOn(HTMLElement.prototype, "focus");
    await click($('button[aria-label="Fechar este aviso"]'));
    expect($(".owned-bar")).toBeNull();
    expect(document.activeElement).toBe(own(12));
    expect(focus.mock.lastCall).toEqual([{ preventScroll: true }]);
    focus.mockRestore();
  });

  it("closing it when nothing had the focus goes to the first filter, without scrolling either", async () => {
    await mount(MissingDlcs);
    await click(own(11));
    await act(async () => { (document.activeElement as HTMLElement).blur(); });
    const focus = vi.spyOn(HTMLElement.prototype, "focus");
    await click($('button[aria-label="Fechar este aviso"]'));
    expect(document.activeElement).toBe($(".controls input"));
    expect(focus.mock.lastCall).toEqual([{ preventScroll: true }]);
    focus.mockRestore();
  });

  it("lives only in the page where the mark was made, so a hidden tab shows none", async () => {
    await mount(Wishlist, MissingDlcs);
    const [wish, dlcs] = [...host.querySelectorAll<HTMLElement>(".panel > section")];
    await click(own(2, wish));
    expect(bar(wish)).toContain("Beta Pack");
    expect(dlcs.querySelector(".owned-bar")).toBeNull();
    expect(bar(dlcs)).toBe("");
    // The other page still learns of the mark.
    expect(dlcs.querySelector(".owned-box")!.textContent).toContain("1 marcada");
  });
});

describe("I have it: wishlist", () => {
  it("only DLC rows have the button; marked ones leave the table, totals and 'Comparar todos'", async () => {
    await mount(Wishlist);
    expect([...host.querySelectorAll("[data-own]")].map((b) => b.getAttribute("data-own"))).toEqual(["2", "4"]);
    expect(plain($(".summary")!.textContent)).toContain("R$ 80,00");
    const bundles = asked.wishlist_bundles;
    await click(own(2));
    expect(calls).toEqual([{ appid: 2, name: "Beta Pack", game: null, owned: true }]);
    expect(names()).toEqual(["Alpha", "Delta Pack", "Gamma"]);
    expect(plain($(".summary")!.textContent)).toContain("R$ 60,00");
    expect(plain($(".owned-box")!.textContent)).toContain("1 marcada como “Já tenho” · Ver · 1 desta lista de desejos ficou fora da tabela e dos totais");
    expect(plain($(".summary")!.textContent)).not.toContain("escondid");
    expect(asked.wishlist_bundles).toBeGreaterThan(bundles);
    expect(document.activeElement).toBe(own(4));
    await click(button(/^Comparar todos$/));
    expect(compared).toEqual([[1, 3, 4]]);
    await click(button(/^Desfazer$/));
    expect(names()).toContain("Beta Pack");
    expect(document.activeElement).toBe(own(2));
  });

  it("moves the focus to the row beside it, even a game's, not to a DLC far away", async () => {
    wishData = [app(1, "A Game", "game"), app(2, "B Pack"), app(3, "C Game", "game"), app(5, "D Game", "game"), app(4, "E Pack")];
    await mount(Wishlist);
    const rowNames = () => plain(document.activeElement!.closest("tr")?.querySelector(".item-name")?.textContent);
    await click(own(2));
    expect(rowNames()).toBe("C Game");
    expect(document.activeElement!.closest(".row-actions")).toBeTruthy();
    // The last row, with the row before it compared: the panel between them is skipped.
    await click([...host.querySelectorAll("tr")].find((r) => r.textContent!.includes("D Game"))!.querySelector('button[aria-expanded="false"]'));
    await click(own(4));
    expect(rowNames()).toBe("D Game");
  });

  it("goes to the first filter without scrolling when no row is left", async () => {
    wishData = [app(2, "Beta Pack")];
    await mount(Wishlist);
    const focus = vi.spyOn(HTMLElement.prototype, "focus");
    await click(own(2));
    expect(host.contains(document.activeElement)).toBe(true);
    expect(focus.mock.lastCall).toEqual([{ preventScroll: true }]);
    focus.mockRestore();
  });

  it("says so when the whole list is marked, and still offers the way back", async () => {
    marks = WISH.map((d) => ({ appid: d.appid, name: d.name, game: null }));
    await mount(Wishlist);
    expect(host.textContent).toContain("Tudo o que está na sua lista de desejos está marcado como “Já tenho”.");
    expect(host.querySelector("table")).toBeNull();
    await click($("[data-owned-toggle]"));
    await click($(`[data-unown="2"]`));
    expect(names()).toEqual(["Beta Pack"]);
  });
});

describe("I have it: best deals", () => {
  it("scan rows and DLC rows have the button; marking one shows it as gone in 'Vou comprar'", async () => {
    await mount(Deals);
    expect([...host.querySelectorAll("[data-own]")].map((b) => b.getAttribute("data-own")).sort()).toEqual(["11", "14", "2"]);
    await click(own(11));
    expect(calls).toEqual([{ appid: 11, name: "Pack One", game: "Game A", owned: true }]);
    expect(names()).not.toContain("Pack One");
    await click(button(/^Ver a lista \(1\)$/));
    expect($(".buy-list")!.textContent).toContain("saiu da sua lista (comprado ou removido)");
  });

  it("keeps the list, the bar and the focus when nothing is left on sale", async () => {
    dealData = [DEALS[2]];
    await mount(Deals);
    await click(own(11));
    expect(host.textContent).toContain("Nada da sua lista de desejos nem das DLCs que faltam está em promoção");
    expect(bar()).toContain("Pack One");
    expect($("[data-owned-toggle]")).toBeTruthy();
    expect(host.contains(document.activeElement)).toBe(true);
    await click(button(/^Desfazer$/));
    expect(names()).toContain("Pack One");
    expect(document.activeElement).toBe(own(11));
  });
});
