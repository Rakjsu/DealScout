import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, createElement, type FunctionComponent } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { openUrl } from "@tauri-apps/plugin-opener";
import { I18nProvider } from "../i18n";
import type { Comparison, Deal } from "../lib/compare";
import type { BestDeal } from "../lib/deals";
import { setExtraCost } from "../lib/extraCost";
import Deals from "./Deals";
import MissingDlcs from "./MissingDlcs";
import Wishlist from "./Wishlist";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

// Every item costs 20,00 on Steam.
const price = { currency: "BRL", initial: 4000, final: 2000, discountPercent: 50 };
const item = (appid: number, name: string, over: Partial<BestDeal> = {}): BestDeal =>
  ({ appid, name, kind: "game", isFree: false, dlc: [], headerImage: null, price, gameName: null, gameAppid: null, ...over });
const ITEMS = [
  item(1, "Alpha"), item(2, "Beta"), item(3, "Gamma Pack", { kind: "dlc", gameName: "Some Game", gameAppid: 100 }),
  item(4, "Delta"), item(5, "Epsilon"), item(6, "Zeta"),
  item(7, "Eta Pack", { kind: "dlc" }), // a DLC on the wishlist
  // What the scan of Some Game also lists: kinds that need the game, then ones that work without it.
  ...(["other", "edition", "game", "demo", "music"] as const).map((kind, i) => item(8 + i, `Scan ${kind}`, { kind, gameName: "Some Game", gameAppid: 100 })),
  item(13, "Theta"), item(14, "Iota"),
  item(15, "Kappa"), item(16, "Kappa Pack", { kind: "dlc", gameName: "Some Game", gameAppid: 100 }), // hardly cheaper outside
];

const offer = (shop: string, amount: number, drm: string[], voucher: string | null = null): Deal => ({
  shopId: shop.length, shop, price: { amount, currency: "BRL" }, regular: { amount: 4000, currency: "BRL" }, cut: 50,
  voucher, storeLow: null, url: `https://example.test/${shop.replaceAll(" ", "-")}`, drm,
});
const answer = (deals: Deal[], retail: number | null = null): Comparison => ({
  gg: retail === null ? null : { title: "x", url: "https://gg.deals/game/x/", currency: "BRL", currentRetail: retail, currentKeyshops: null, historicalRetail: null, historicalKeyshops: null },
  itad: { deals, historyLow: null },
});
const ANSWERS: Record<number, Comparison> = {
  1: answer([offer("Nuuvem", 1500, ["Steam"], "ABC10")]),
  2: answer([offer("Epic Game Store", 1500, ["Epic"])]),
  3: answer([offer("Microsoft Store", 1500, ["Microsoft Store"])]),
  4: answer([offer("GOG", 1500, ["Drm Free"])]),
  5: answer([offer("Nuuvem", 1500, ["Steam"])], 900), // only GG.deals is that cheap
  6: answer([offer("Nuuvem", 2500, ["Steam"])]), // Steam is the cheapest
  7: answer([offer("Epic Game Store", 1500, ["Epic"])]),
  ...Object.fromEntries([8, 9, 10, 11, 12].map((id) => [id, answer([offer("GOG", 1500, ["Drm Free"])])])),
  13: answer([{ ...offer("Nuuvem", 1500, ["Steam"]), url: "" }]),
  14: { ...answer([], 1500), gg: { ...answer([], 1500).gg!, url: "" } },
  15: answer([offer("Nuuvem", 1950, ["Steam"])]),
  16: answer([offer("Nuuvem", 1950, ["Steam"])]),
};

let root: Root;
let host: HTMLElement;
const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
const plain = (s: string | null | undefined) => (s ?? "").replace(/[\s\u00a0\u202f]+/g, " ").trim();
const rowOf = (name: string) => [...host.querySelectorAll("tbody tr")].find((r) => r.querySelector(".item-name")?.firstChild?.textContent === name)!;
const line = (name: string) => plain(rowOf(name).querySelector(".item-name .shop-line")?.textContent) || null;
const click = async (el: Element | null | undefined) => {
  expect(el).toBeTruthy();
  await act(async () => { (el as HTMLElement).click(); });
  await flush(); await flush();
};
const button = (re: RegExp) => [...host.querySelectorAll("button")].find((b) => re.test(plain(b.textContent)));

async function mount(page: FunctionComponent<any>, props: object = {}) {
  await act(async () => { root.render(createElement(I18nProvider, null, createElement(page, props))); });
  await flush(); await flush();
}

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.clear();
  localStorage.setItem("dealscout_lang", "pt-BR");
  localStorage.setItem("dealscout_dlc_expand_all", JSON.stringify({ all: true }));
  vi.mocked(openUrl).mockClear();
  mockIPC(async (cmd, args) => {
    if (cmd === "best_deals") return { deals: ITEMS, hasLists: true, buying: [] };
    if (cmd === "last_wishlist") return { items: ITEMS.filter((d) => d.gameName === null), entries: [], failed: 0, savedAt: 1_700_000_000 };
    if (cmd === "last_scan") return { items: ITEMS.filter((d) => d.gameName !== null).map((dlc) => ({ gameAppid: 100, gameName: "Some Game", dlc })), failedGames: 0, failedItems: 0, scannedAt: 1_700_000_000, bundles: [] };
    if (cmd === "compare_prices") {
      const ids = (args as { ids: number[] }).ids;
      return { items: Object.fromEntries(ids.map((id) => [id, ANSWERS[id]])), hasGgdealsKey: true, hasItadKey: true, ggdealsError: null, itadError: null };
    }
    if (cmd === "is_scanning") return false;
    if (cmd === "get_muted" || cmd === "get_only_low" || cmd === "wishlist_bundles") return [];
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
  await act(async () => { root.unmount(); await setExtraCost(0); });
  host.remove();
  clearMocks();
});

describe("Store line under the name (item 117)", () => {
  it("says nothing before comparing; after it, the store, where the key activates and the coupon", async () => {
    await mount(Deals, { onGoTo: () => {} });
    expect(host.querySelector(".shop-line")).toBeNull();
    await click(button(/^Comparar todos$/));
    expect(line("Alpha")).toBe("Nuuvem ↗ · chave Steam · cupom ABC10");
    expect(line("Beta")).toBe("Epic Game Store ↗ · ativa em: Epic");
    expect(line("Gamma Pack")).toBe("Microsoft Store ↗ · R$ 15,00 · ativa em: Microsoft Store, não serve no jogo da Steam");
    expect(line("Delta")).toBe("GOG ↗ · sem chave Steam");
    expect(line("Epsilon")).toBe("Ver a loja no GG.deals ↗");
    expect(line("Zeta")).toBeNull();
  });

  it("the store name opens the offer and GG.deals opens the item's page", async () => {
    await mount(Deals, { onGoTo: () => {} });
    await click(button(/^Comparar todos$/));
    await click(host.querySelector('[aria-label="Abrir a oferta na Nuuvem: Alpha"]'));
    expect(openUrl).toHaveBeenLastCalledWith("https://example.test/Nuuvem");
    await click(host.querySelector('[aria-label="Ver a loja no GG.deals: Epsilon"]'));
    expect(openUrl).toHaveBeenLastCalledWith("https://gg.deals/game/x/");
  });

  it("is on the wishlist too", async () => {
    await mount(Wishlist);
    await click(button(/^Comparar todos$/));
    expect(line("Alpha")).toBe("Nuuvem ↗ · chave Steam · cupom ABC10");
    expect(line("Zeta")).toBeNull();
  });

  it("is on the missing DLCs, which are all DLCs", async () => {
    await mount(MissingDlcs);
    await click(button(/^Comparar todos$/));
    expect(line("Gamma Pack")).toBe("Microsoft Store ↗ · R$ 15,00 · ativa em: Microsoft Store, não serve no jogo da Steam");
  });

  it("the compare panel says the same about each store", async () => {
    await mount(Wishlist);
    await click(rowOf("Delta").querySelector('button[aria-expanded="false"]'));
    const cell = host.querySelector(".compare-row tbody td");
    expect(plain(cell?.textContent)).toBe("GOGsem chave Steam");
  });

  it("says a DLC does not work with the Steam game, whichever list it came from", async () => {
    await mount(Deals, { onGoTo: () => {} });
    await click(button(/^Comparar todos$/));
    expect(line("Eta Pack")).toBe("Epic Game Store ↗ · R$ 15,00 · ativa em: Epic, não serve no jogo da Steam");
    expect(line("Scan other")).toBe("GOG ↗ · R$ 15,00 · sem chave Steam, não serve no jogo da Steam");
    await mount(Wishlist);
    await click(button(/^Comparar todos$/));
    expect(line("Eta Pack")).toBe("Epic Game Store ↗ · R$ 15,00 · ativa em: Epic, não serve no jogo da Steam");
  });

  it("does not say it of a game, demo or soundtrack the scan lists: they work without the game", async () => {
    localStorage.setItem("dealscout_deals_filters", JSON.stringify({ showMusic: true }));
    localStorage.setItem("dealscout_dlc_filters", JSON.stringify({ showMusic: true, showApps: true }));
    for (const page of [Deals, MissingDlcs]) {
      await mount(page, { onGoTo: () => {} });
      await click(button(/^Comparar todos$/));
      for (const kind of ["game", "demo", "music"]) expect(line(`Scan ${kind}`), kind).toBe("GOG ↗ · sem chave Steam");
      for (const kind of ["other", "edition"]) expect(line(`Scan ${kind}`), kind).toBe("GOG ↗ · R$ 15,00 · sem chave Steam, não serve no jogo da Steam");
    }
  });

  it("the compare panel of a DLC warns too", async () => {
    for (const [page, name, text] of [
      [Deals, "Eta Pack", "Epic Game Storeativa em: Epic"], [Wishlist, "Eta Pack", "Epic Game Storeativa em: Epic"],
      [MissingDlcs, "Gamma Pack", "Microsoft Storeativa em: Microsoft Store"],
    ] as const) {
      await mount(page as FunctionComponent<any>, { onGoTo: () => {} });
      await click(rowOf(name).querySelector('.actions button[aria-expanded="false"]'));
      expect(plain(host.querySelector(".compare-row tbody td")?.textContent)).toBe(`${text}, não serve no jogo da Steam`);
    }
  });

  it("counts the extra cost, like the row's saving", async () => {
    for (const [page, name, cheaper] of [[Deals, "Kappa", "Alpha"], [Wishlist, "Kappa", "Alpha"], [MissingDlcs, "Kappa Pack", "Gamma Pack"]] as const) {
      await act(async () => { await setExtraCost(0); });
      await mount(page as FunctionComponent<any>, { onGoTo: () => {} });
      await click(button(/^Comparar todos$/));
      expect(line(name)).toBe("Nuuvem ↗ · chave Steam"); // 19,50 against 20,00
      await act(async () => { await setExtraCost(4); }); // 20,28; the other one, 15,60
      expect(line(name)).toBeNull();
      expect(line(cheaper)).not.toBeNull();
    }
  });

  it("without a link shows only the words; the warning stands out by more than color", async () => {
    await mount(Deals, { onGoTo: () => {} });
    await click(button(/^Comparar todos$/));
    expect(line("Theta")).toBe("Nuuvem · chave Steam");
    expect(line("Iota")).toBe("a loja só aparece no GG.deals");
    for (const name of ["Theta", "Iota"]) expect(rowOf(name).querySelector(".shop-line button"), name).toBeNull();
    expect(rowOf("Beta").querySelector(".shop-line strong.key-warn")?.textContent).toBe("ativa em: Epic");
    expect(rowOf("Alpha").querySelector(".shop-line strong")).toBeNull();
  });
});

describe("A store that does not activate on Steam is no saving for a DLC (item 119)", () => {
  // The official price and the saving cells of a row, in the wide layout.
  const cells = (name: string) => [...rowOf(name).querySelectorAll("td.out-w")].slice(0, 2).map((td) => plain(td.textContent));
  const compare = async (page: FunctionComponent<any>) => {
    await mount(page, { onGoTo: () => {} });
    await click(button(/^Comparar todos$/));
  };

  it("leaves the columns and the saving empty for a DLC, not for a full game, on every list", async () => {
    localStorage.setItem("dealscout_dlc_filters", JSON.stringify({ showApps: true })); // the scan's "game" entry
    for (const [page, dlc, game] of [[Deals, "Eta Pack", "Beta"], [Wishlist, "Eta Pack", "Beta"], [MissingDlcs, "Gamma Pack", "Scan game"]] as const) {
      await compare(page as FunctionComponent<any>);
      expect(cells(dlc), dlc).toEqual(["—", "—"]);
      expect(cells(game), game).toEqual(["R$ 15,00", "R$ 5,00 a menos (-25%)"]);
      expect(rowOf(dlc).querySelector(".shop-line")?.getAttribute("title")).toBe("Não entra na economia nem nos totais.");
      expect(rowOf(game).querySelector(".shop-line")?.getAttribute("title")).toBeNull();
    }
  });

  it("GG.deals at the price of the left-out store is that same offer", async () => {
    const before = ANSWERS[3];
    ANSWERS[3] = answer([offer("Microsoft Store", 1500, ["Microsoft Store"])], 1500);
    await compare(Deals);
    expect(cells("Gamma Pack")).toEqual(["—", "—"]);
    expect(line("Gamma Pack")).toBe("Microsoft Store ↗ · R$ 15,00 · ativa em: Microsoft Store, não serve no jogo da Steam");
    ANSWERS[3] = before;
  });

  it("the cheaper outside Steam filter drops those DLCs", async () => {
    localStorage.setItem("dealscout_dlc_only_outside", JSON.stringify({ on: true }));
    await compare(MissingDlcs);
    expect(rowOf("Gamma Pack")).toBeUndefined();
    expect(rowOf("Kappa Pack")).toBeTruthy();
  });

  it("says nothing about a left-out store before Compare all, even with that row compared", async () => {
    await mount(Wishlist);
    await click(rowOf("Eta Pack").querySelector('.actions button[aria-expanded="false"]'));
    expect(line("Eta Pack")).toBeNull();
  });

  it("the cost to complete a game says how many are only cheaper there", async () => {
    await mount(MissingDlcs);
    await click(button(/^Quanto custa completar$/));
    expect(plain(host.querySelector(".group")?.textContent)).toMatch(/\d+ itens só estão mais baratos, entre as lojas oficiais, em lojas que não ativam na Steam/);
  });
});
