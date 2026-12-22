import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { StrictMode, act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { I18nProvider } from "../i18n";
import type { Buying, BuyingEntry } from "../lib/api";
import type { BestDeal, BestDealsAnswer } from "../lib/deals";
import Deals from "./Deals";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

const price = (initial: number, final: number) => ({ currency: "BRL", initial, final, discountPercent: Math.round(((initial - final) * 100) / initial) });
const deal = (appid: number, name: string, initial: number, final: number, over: Partial<BestDeal> = {}): BestDeal => ({
  appid, name, kind: "game", isFree: false, dlc: [], headerImage: null, price: price(initial, final), gameName: null, gameAppid: null, ...over,
});
// Prices in cents. Alpha 25,00 · Beta 15,00 · Gamma (DLC) 5,00 · Delta 10,00 · Epsilon (DLC with no base game) 1,00
const ALPHA = deal(1, "Alpha", 5000, 2500);
const BETA = deal(2, "Beta", 3000, 1500);
const GAMMA = deal(3, "Gamma Pack", 1000, 500, { gameName: "Some Game", gameAppid: 100, kind: "dlc" });
const DELTA = deal(4, "Delta", 2000, 1000);
const EPSILON = deal(5, "Epsilon Pack", 200, 100, { gameName: "Other Game", gameAppid: 200, kind: "dlc", needsBase: true });
const DEALS = [ALPHA, BETA, GAMMA, DELTA, EPSILON];

const entry = (d: { appid: number; name: string }, state: BuyingEntry["state"], over: Partial<Buying> = {}): BuyingEntry =>
  ({ appid: d.appid, name: d.name, dlc: false, auto: false, state, ...over });

let root: Root;
let host: HTMLElement;
let answer: BestDealsAnswer;
let saves: Buying[][];
let saveGate: Promise<void> | null;
let saveFails: boolean;
let dealsGate: Promise<void> | null;

const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
/** Text with every kind of space (the money format uses a no-break one) turned into a plain one. */
const plain = (s: string | null | undefined) => (s ?? "").replace(/[\s\u00a0\u202f]+/g, " ").trim();
const bar = () => plain(host.querySelector(".buy-total")?.textContent);
const note = () => plain(host.querySelector(".buy-note")?.textContent);
const box = (name: string) => host.querySelector<HTMLInputElement>(`input[type="checkbox"][aria-label="Vou comprar: ${name}"]`)!;
const button = (re: RegExp) => [...host.querySelectorAll("button")].find((b) => re.test(plain(b.textContent)) || re.test(b.getAttribute("aria-label") ?? ""));
const click = async (re: RegExp) => {
  const b = button(re);
  expect(b, String(re)).toBeTruthy();
  await act(async () => { b!.click(); });
  await flush();
};
const tick = async (name: string) => { await act(async () => { box(name).click(); }); await flush(); };
const type = async (el: HTMLInputElement, v: string) => {
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(el, v);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await flush();
};
const haveInput = () => host.querySelector<HTMLInputElement>(".buy-row input.price-input")!;
const lastSave = () => saves[saves.length - 1];
const rows = () => [...host.querySelectorAll("tbody tr")].length;

async function mount(a: BestDealsAnswer) {
  answer = a;
  await act(async () => { root.render(createElement(I18nProvider, null, createElement(Deals, { onGoTo: () => {} }))); });
  await flush(); await flush();
}

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  localStorage.setItem("dealscout_lang", "pt-BR");
  saves = []; saveGate = null; saveFails = false; dealsGate = null;
  mockIPC(async (cmd, args) => {
    if (cmd === "best_deals") {
      const a = structuredClone(answer); // read now, delivered after the gate (a slow answer)
      if (dealsGate) await dealsGate;
      return a;
    }
    if (cmd === "save_buying") {
      if (saveGate) await saveGate;
      if (saveFails) throw { kind: "storage", code: "x" };
      saves.push((args as { items: Buying[] }).items);
      return null;
    }
    if (cmd === "get_muted") return [];
    if (cmd === "get_only_low") return [];
    if (cmd === "history_lows") return {};
    if (cmd === "get_extra_cost") return 0;
    if (cmd === "get_watch") return { intervalHours: 6, notify: true, keepInTray: true, notifySales: true, cheaperPct: 10, minAlertDiscount: 25, minDlcAlertDiscount: 50, topPriorityAlways: 10, running: false, last: null, nextDue: 0 };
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

describe("Best deals: I'll buy", () => {
  it("starts with nothing marked and the column is called I'll buy", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    expect(bar()).toBe("Vou comprar: nada marcado");
    expect(host.querySelector("thead th .sr-only")?.textContent).toBe("Vou comprar");
    expect(box("Alpha").checked).toBe(false);
  });

  it("marks and saves at once, with the total and the saving of what is marked", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await tick("Alpha");
    await tick("Gamma Pack");
    expect(box("Alpha").checked).toBe(true);
    expect(bar()).toBe("Vou comprar: 2 itens · R$ 30,00 · economia de R$ 30,00");
    // The DLC is marked as a DLC; each click wrote the whole list, in order.
    expect(saves.map((l) => l.map((m) => m.appid))).toEqual([[1], [1, 3]]);
    expect(lastSave()).toEqual([
      { appid: 1, name: "Alpha", dlc: false, auto: false },
      { appid: 3, name: "Gamma Pack", dlc: true, auto: false },
    ]);
    // Unticking saves too.
    await tick("Alpha");
    expect(lastSave().map((m) => m.appid)).toEqual([3]);
    expect(bar()).toBe("Vou comprar: 1 item · R$ 5,00 · economia de R$ 5,00");
  });

  it("when saving fails the mark goes back to what is saved and the error is shown", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    saveFails = true;
    await tick("Alpha");
    await flush();
    expect(box("Alpha").checked).toBe(false);
    expect(bar()).toBe("Vou comprar: nada marcado");
    expect(host.querySelector('[role="alert"]')?.textContent).toContain("Não consegui guardar o que você marcou");
    // The next change that works clears the error.
    saveFails = false;
    await tick("Beta");
    expect(host.querySelector('[role="alert"]')).toBeNull();
    expect(lastSave().map((m) => m.appid)).toEqual([2]);
  });

  it("an answer of best_deals that arrives in the middle of a write does not undo the click", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    let release!: () => void;
    saveGate = new Promise<void>((r) => { release = r; });
    await tick("Alpha");
    expect(box("Alpha").checked).toBe(true);
    // A price check ends now and the list is read again, still without the mark (it is not written yet).
    await act(async () => { await emit("watch-updated"); });
    await flush(); await flush();
    expect(box("Alpha").checked).toBe(true);
    expect(bar()).toContain("1 item");
    // A second click during the write is written after the first, and holds both.
    await tick("Beta");
    saveGate = null;
    await act(async () => { release(); });
    await flush(); await flush();
    expect(saves.map((l) => l.map((m) => m.appid))).toEqual([[1], [1, 2]]);
    expect(box("Alpha").checked).toBe(true);
    expect(box("Beta").checked).toBe(true);
  });

  it("the total does not change with a filter or the search, and says all marks count", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [entry(ALPHA, "onSale"), entry(BETA, "onSale")] });
    const before = bar();
    expect(before).toBe("Vou comprar: 2 itens · R$ 40,00 · economia de R$ 40,00");
    await type(host.querySelector<HTMLInputElement>(".search-input")!, "Delta");
    expect(rows()).toBe(1);
    expect(box("Alpha")).toBeNull();
    expect(bar()).toBe(before);
    // A price limit that hides Alpha and Beta does not change it either.
    await type(host.querySelector<HTMLInputElement>(".search-input")!, "");
    await type(host.querySelector<HTMLInputElement>(".filter-bar .price-input:not(.buy-row .price-input)")!, "5");
    expect(bar()).toBe(before);
  });

  it("chooses by the budget keeping what was marked by hand, and marks the picks as automatic", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await tick("Alpha");
    await type(haveInput(), "40");
    await click(/Escolher por mim/);
    // R$ 40 - R$ 25 (by hand) = R$ 15: Beta (15,00) is the biggest saving among the 50% ones; Delta (10,00) does not fit
    // after it. Only the wishlist is looked at unless the DLC option is on.
    expect(lastSave()).toEqual([
      { appid: 1, name: "Alpha", dlc: false, auto: false },
      { appid: 2, name: "Beta", dlc: false, auto: true },
    ]);
    expect(box("Beta").checked).toBe(true);
    expect(note()).toContain("Escolhi 1 entre os 3 desejos exibidos: pelo desconto.");
    expect(note()).not.toContain("não coube");
    expect(note()).toContain("Desfazer");
    expect(bar()).toContain("sobram R$ 0,00");
    // The amount is kept for next time.
    expect(JSON.parse(localStorage.getItem("dealscout_budget")!).cents).toBe(4000);
  });

  it("says in words when the marks by hand already pass the amount", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await tick("Alpha");
    await type(haveInput(), "10");
    expect(bar()).toContain("passou R$ 15,00");
    await click(/Escolher por mim/);
    expect(note()).toContain("O que você marcou à mão já passa de R$ 10,00. Não escolhi mais nada.");
    expect(lastSave().map((m) => m.appid)).toEqual([1]);
    expect(box("Beta").checked).toBe(false);
  });

  it("says what to do without an amount and when nothing fits", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await click(/Escolher por mim/);
    expect(note()).toBe("Digite quanto você tem para eu escolher.");
    await type(haveInput(), "0,50");
    await click(/Escolher por mim/);
    expect(note()).toContain("Nada cabe em R$ 0,50 entre os 3 desejos exibidos.");
    expect(saves).toEqual([]);
  });

  it("who the user unticks after the budget chose is not chosen again until he asks to consider it again", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await type(haveInput(), "15");
    await click(/Escolher por mim/);
    expect(lastSave().map((m) => m.appid)).toEqual([2]);
    await tick("Beta"); // takes it out
    expect(box("Beta").checked).toBe(false);
    expect(JSON.parse(localStorage.getItem("dealscout_budget")!).skipped).toEqual([2]);
    await click(/Escolher por mim/);
    expect(lastSave().map((m) => m.appid)).toEqual([4]); // Delta, the next one that fits
    expect(note()).toContain("1 que você tirou ficou de fora.");
    await click(/Voltar a considerar/);
    expect(JSON.parse(localStorage.getItem("dealscout_budget")!).skipped).toEqual([]);
    await click(/Escolher por mim/);
    expect(lastSave().map((m) => m.appid)).toEqual([2]);
  });

  it("marking by hand takes the item out of the ones left out, and Clear forgets them all", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await type(haveInput(), "15");
    await click(/Escolher por mim/);
    await tick("Beta"); // chosen by the budget, taken out: left out of the next choices
    expect(JSON.parse(localStorage.getItem("dealscout_budget")!).skipped).toEqual([2]);
    await tick("Beta"); // by hand now: not left out anymore
    expect(JSON.parse(localStorage.getItem("dealscout_budget")!).skipped).toEqual([]);
    await tick("Beta"); // a mark by hand that is taken out is only taken out
    expect(JSON.parse(localStorage.getItem("dealscout_budget")!).skipped).toEqual([]);
    await click(/Escolher por mim/);
    await tick("Beta"); // chosen again, taken out again
    expect(JSON.parse(localStorage.getItem("dealscout_budget")!).skipped).toEqual([2]);
    await tick("Alpha");
    await click(/^Limpar$/);
    expect(JSON.parse(localStorage.getItem("dealscout_budget")!).skipped).toEqual([]);
  });

  it("undoes Clear, Mark all and the budget's choice with the exact list from before", async () => {
    const start = [entry(ALPHA, "onSale"), entry(BETA, "onSale", { auto: true })];
    await mount({ deals: DEALS, hasLists: true, buying: start });
    const before = [
      { appid: 1, name: "Alpha", dlc: false, auto: false },
      { appid: 2, name: "Beta", dlc: false, auto: true },
    ];
    await click(/^Limpar$/);
    expect(bar()).toBe("Vou comprar: nada marcado");
    expect(lastSave()).toEqual([]);
    expect(note()).toContain("Tirei todas as marcas.");
    await click(/^Desfazer$/);
    expect(lastSave()).toEqual(before);
    expect(bar()).toContain("2 itens");
    expect(note()).toBe("Desfeito.");
    // Mark all shown (4 are shown: the DLC with no base game still shows, it only leaves the budget).
    await click(/Marcar todos os exibidos/);
    expect(lastSave().length).toBe(5);
    expect(lastSave().every((m) => !m.auto)).toBe(true);
    await click(/^Desfazer$/);
    expect(lastSave()).toEqual(before);
    // The budget's choice.
    await type(haveInput(), "100");
    await click(/Escolher por mim/);
    expect(lastSave()).not.toEqual(before);
    await click(/^Desfazer$/);
    expect(lastSave()).toEqual(before);
  });

  it("shows marks off sale and gone dimmed with the reason, and removes them with one button", async () => {
    const off = { appid: 50, name: "Not on sale" };
    const gone = { appid: 60, name: "Bought long ago" };
    await mount({ deals: DEALS, hasLists: true, buying: [entry(ALPHA, "onSale"), entry(off, "offSale"), entry(gone, "gone")] });
    // Only the one on sale is in the total; the list counts all three.
    expect(bar()).toBe("Vou comprar: 1 item · R$ 25,00 · economia de R$ 25,00");
    await click(/Ver a lista \(3\)/);
    const list = plain(host.querySelector(".buy-list")?.textContent);
    expect(list).toContain("Alpha");
    expect(list).toContain("R$ 25,00");
    expect(list).toContain("-50%");
    expect(list).toContain("Not on sale");
    expect(list).toContain("fora de promoção agora");
    expect(list).toContain("saiu da sua lista (comprado ou removido)");
    expect(host.querySelector(".buy-list li.off")).toBeTruthy();
    expect(host.querySelector(".buy-list")?.getAttribute("id")).toBe(button(/Esconder a lista/)?.getAttribute("aria-controls"));
    await click(/Tirar os que não estão em promoção/);
    expect(lastSave().map((m) => m.appid)).toEqual([1]);
    expect(host.querySelector(".buy-list li.off")).toBeNull();
    expect(note()).toContain("Tirei 2 itens que não estavam em promoção.");
    await click(/^Desfazer$/);
    expect(lastSave().map((m) => m.appid)).toEqual([1, 50, 60]);
  });

  it("takes one out of the list and keeps the keyboard in the list", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [entry(ALPHA, "onSale"), entry(BETA, "onSale"), entry(DELTA, "onSale")] });
    await click(/Ver a lista/);
    const first = host.querySelector<HTMLButtonElement>('[data-buy-remove="1"]')!;
    first.focus();
    await click(/Tirar: Alpha/);
    expect(lastSave().map((m) => m.appid)).toEqual([2, 4]);
    expect(document.activeElement).toBe(host.querySelector('[data-buy-remove="2"]'));
    // The last one removed: the focus goes to the bar, not to the top of the page.
    await click(/Tirar: Beta/);
    await click(/Tirar: Delta/);
    expect(bar()).toBe("Vou comprar: nada marcado");
    expect(document.activeElement).toBe(host.querySelector(".buy-total"));
  });

  it("with nothing on sale the bar and the list stay, so the marks do not look lost", async () => {
    await mount({ deals: [], hasLists: true, buying: [entry({ appid: 50, name: "Not on sale" }, "offSale")] });
    expect(host.textContent).toContain("Nada da sua lista de desejos");
    expect(bar()).toBe("Vou comprar: nenhum está em promoção agora");
    await click(/Ver a lista \(1\)/);
    expect(plain(host.querySelector(".buy-list")?.textContent)).toContain("fora de promoção agora");
    await click(/Tirar: Not on sale/);
    expect(lastSave()).toEqual([]);
  });

  it("draws at most 50 marks of the list at a time", async () => {
    const many = Array.from({ length: 120 }, (_, i) => entry({ appid: 1000 + i, name: `Old ${i}` }, "gone"));
    await mount({ deals: DEALS, hasLists: true, buying: many });
    await click(/Ver a lista \(120\)/);
    expect(host.querySelectorAll(".buy-list li").length).toBe(50);
    await click(/Mostrar mais 50/);
    expect(host.querySelectorAll(".buy-list li").length).toBe(100);
  });

  it("the budget option for DLCs only shows with the source on all, and then includes the DLCs", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    const dlcBox = () => [...host.querySelectorAll<HTMLInputElement>(".more-filters input[type=checkbox]")].find((i) => /Orçamento: incluir DLCs/.test(i.parentElement?.textContent ?? ""));
    expect(dlcBox()).toBeTruthy();
    await type(haveInput(), "5");
    await click(/Escolher por mim/);
    expect(note()).toContain("Nada cabe"); // the wishlist only: the DLC (5,00) is not looked at
    await act(async () => { dlcBox()!.click(); });
    await flush();
    await click(/Escolher por mim/);
    expect(lastSave().map((m) => m.appid)).toEqual([3]);
    expect(lastSave()[0].dlc).toBe(true);
    // The DLC with no base game in the library is left out and said so.
    expect(note()).toContain("1 DLC ficou de fora: não encontrei o jogo dela na sua biblioteca.");
  });

  it("a mark gone from the list is not chosen again by the budget, nor shown ticked, and its price is not spent", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [entry(BETA, "gone")] });
    expect(box("Beta").checked).toBe(false);
    await type(haveInput(), "40");
    await click(/Escolher por mim/);
    // Beta (15,00) is not a candidate: Alpha (25,00) and Delta (10,00) both fit in the 40,00.
    expect(lastSave().map((m) => m.appid).sort()).toEqual([1, 2, 4]);
    expect(note()).toContain("Escolhi 2 entre os 2 desejos exibidos");
    expect(bar()).toContain("sobram R$ 5,00");
  });

  it("an old answer of best_deals delivered after a finished write does not undo the click", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    let release!: () => void;
    dealsGate = new Promise<void>((r) => { release = r; });
    await act(async () => { await emit("watch-updated"); }); // the list is read now (without the mark)...
    dealsGate = null;
    await tick("Alpha"); // ...the write ends...
    expect(saves.map((l) => l.map((m) => m.appid))).toEqual([[1]]);
    await act(async () => { release(); }); // ...and then the old answer arrives
    await flush(); await flush();
    expect(box("Alpha").checked).toBe(true);
    await tick("Beta");
    expect(saves.map((l) => l.map((m) => m.appid))).toEqual([[1], [1, 2]]);
  });

  it("shows the error of a failed write also under StrictMode (as in dev)", async () => {
    await act(async () => { root.unmount(); });
    root = createRoot(host);
    answer = { deals: DEALS, hasLists: true, buying: [] };
    await act(async () => { root.render(createElement(StrictMode, null, createElement(I18nProvider, null, createElement(Deals, { onGoTo: () => {} })))); });
    await flush(); await flush();
    saveFails = true;
    await tick("Alpha");
    expect(host.querySelector('[role="alert"]')).toBeTruthy();
    expect(box("Alpha").checked).toBe(false);
  });

  it("'Consider again' offers no Undo of the earlier choice", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await type(haveInput(), "15");
    await click(/Escolher por mim/);
    await tick("Beta");
    await click(/Escolher por mim/);
    await click(/Voltar a considerar/);
    expect(note()).toContain("Pronto");
    expect(note()).not.toContain("Desfazer");
  });

  it("the balance is not in the live region of the total (no announcement per key typed)", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await tick("Alpha");
    await type(haveInput(), "40");
    const left = host.querySelector(".buy-left");
    expect(left?.closest("[aria-live]")?.getAttribute("aria-live")).toBe("off");
  });

  it("with nothing on sale, Clear still offers Undo", async () => {
    await mount({ deals: [], hasLists: true, buying: [entry(ALPHA, "offSale"), entry(BETA, "gone")] });
    await click(/^Limpar$/);
    expect(lastSave()).toEqual([]);
    await click(/^Desfazer$/);
    expect(lastSave().map((m) => m.appid)).toEqual([1, 2]);
    expect(bar()).toBe("Vou comprar: nenhum está em promoção agora");
  });

  it("says what it chose among: wishes, missing DLCs or both, and hints when only DLCs are on screen", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [] });
    await type(haveInput(), "50");
    await click(/^Escolher por mim$/);
    expect(note()).toContain("Escolhi 3 entre os 3 desejos exibidos");
    await type(host.querySelector<HTMLInputElement>(".search-input")!, "gamma");
    await click(/^Escolher por mim$/);
    expect(note()).toContain("Não há desejos para escolher entre os itens exibidos. As DLCs que faltam só entram");
    await act(async () => { host.querySelectorAll<HTMLInputElement>(".more-filters label.check input").forEach((c) => { if (/incluir DLCs/.test(c.parentElement!.textContent ?? "")) c.click(); }); });
    await click(/^Escolher por mim$/);
    expect(note()).toContain("Escolhi o único item exibido: pelo desconto.");
  });

  it("brings the answer and the list into view when the page is scrolled, and does not move when they are in view", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [entry(ALPHA, "onSale")] });
    const seen: string[] = [];
    const scroll = vi.fn(function (this: Element) { seen.push(this.className); });
    const old = [Element.prototype.scrollIntoView, Element.prototype.getBoundingClientRect] as const;
    let top = 200;
    Element.prototype.scrollIntoView = scroll as unknown as Element["scrollIntoView"];
    Element.prototype.getBoundingClientRect = () => ({ top, bottom: top + 20, left: 0, right: 0, width: 0, height: 20, x: 0, y: top, toJSON: () => ({}) });
    try {
      await type(haveInput(), "50");
      await click(/^Escolher por mim$/);
      expect(seen).toEqual([]);
      top = -900;
      await click(/^Limpar$/);
      expect(seen).toEqual(["buy-note-box"]);
      await click(/^Desfazer$/); // the emptied list closed; Undo does not open it
      expect(host.querySelector(".buy-list")).toBeNull();
      seen.length = 0;
      await click(/^Ver a lista/);
      expect(seen).toEqual(["buy-list"]);
    } finally { [Element.prototype.scrollIntoView, Element.prototype.getBoundingClientRect] = old; }
  });

  it("opens the list with what the budget chose, and leaves it alone when nothing was chosen", async () => {
    await mount({ deals: DEALS, hasLists: true, buying: [entry(ALPHA, "onSale")] });
    await type(haveInput(), "26");
    await click(/^Escolher por mim$/);
    expect(note()).toContain("Nada cabe");
    expect(host.querySelector(".buy-list")).toBeNull();
    await type(haveInput(), "50");
    await click(/^Escolher por mim$/);
    expect(plain(host.querySelector(".buy-list")?.textContent)).toContain("Delta");
    await click(/^Limpar$/);
    await tick("Delta"); // the list does not open by itself again
    expect(bar()).toContain("1 item");
    expect(host.querySelector(".buy-list")).toBeNull();
  });
});
