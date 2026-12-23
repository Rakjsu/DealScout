import { describe, expect, it } from "vitest";
import { alertNotification, lowGapText, type Alert } from "./alerts";
import { translate } from "../i18n";

const t = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
const a = (name: string, kind: Alert["kind"] = "sale"): Alert => ({ appid: 1, name, kind, discount: 50, price: 1999, currency: "USD" });

describe("free now alert", () => {
  const free: Alert = { appid: 7, name: "Gift", kind: "free", discount: 100, price: 0, currency: "USD" };
  it("has its own wording, in both languages", () => {
    const n = alertNotification([free], t, "en")!;
    expect(n.title).toBe("Free now: Gift");
    expect(n.body).toBe("-100% · free for now");
    expect(alertNotification([free], (k, p) => translate("pt-BR", k, p), "pt-BR")!.title).toBe("Grátis agora: Gift");
  });
  it("is listed with the others", () => {
    const n = alertNotification([free, a("Sale")], t, "en")!;
    expect(n.body.split("\n")[0]).toBe("🎁 Gift: free now");
  });
});

describe("alertNotification", () => {
  it("names a single item", () => {
    const n = alertNotification([a("Game", "low")], t, "en")!;
    expect(n.title).toContain("Game");
    expect(n.body).toBe("-50% · $19.99");
  });
  it("groups several and counts the rest", () => {
    const n = alertNotification(["A", "B", "C", "D", "E", "F"].map((x) => a(x)), t, "en")!;
    expect(n.title).toContain("6");
    expect(n.body.split("\n")).toHaveLength(5);
    expect(n.body).toContain("2");
  });
  it("words a cheaper-outside-Steam alert", () => {
    const c: Alert = { ...a("Game", "cheaper"), discount: 30, price: 7000, steamPrice: 10000, url: "https://gg.deals/game/x/" };
    const n = alertNotification([c], t, "en")!;
    expect(n.title).toBe("Game is 30% cheaper outside Steam");
    expect(n.body).toBe("$70.00 (Steam: $100.00)");
    const pt = alertNotification([c], (k, p) => translate("pt-BR", k, p), "pt-BR")!;
    expect(pt.title).toBe("Game está 30% mais barato fora da Steam");
  });
  it("marks cheaper items in a list", () => {
    const c: Alert = { ...a("Cheap", "cheaper"), steamPrice: 3000, price: 2000, discount: 33 };
    const n = alertNotification([c, a("Sale")], t, "en")!;
    const lines = n.body.split("\n");
    expect(lines[0]).toBe("↓ Cheap: $20.00 (Steam: $30.00)");
    expect(lines[1]).toBe("Sale (-50% · $19.99)");
    expect(n.title).toContain("2");
  });
  it("words a cheaper alert without the Steam price", () => {
    const c: Alert = { ...a("Cheap", "cheaper"), steamPrice: null, price: 2000, discount: 33 };
    expect(alertNotification([c], t, "en")!.body).toBe("-33% vs Steam · $20.00");
  });
  it("words a bundle alert", () => {
    const b: Alert = { ...a("Base Game", "bundle"), bundleName: "Big Pack", discount: 30, price: 7000, steamPrice: 10000, url: "https://store.steampowered.com/bundle/500/" };
    const n = alertNotification([b], t, "en")!;
    expect(n.title).toBe("Bundle Big Pack completes Base Game");
    expect(n.body).toBe("$70.00 (30% less than buying separately)");
    const pt = alertNotification([b], (k, p) => translate("pt-BR", k, p), "pt-BR")!;
    expect(pt.title).toBe("Pacote Big Pack completa Base Game");
    expect(pt.body).toContain("economia de 30% sobre comprar separado");
    const lines = alertNotification([b, a("Sale")], t, "en")!.body.split("\n");
    expect(lines[0]).toBe("▣ Base Game via Big Pack: $70.00 (-30%)");
  });
  it("words a wishlist bundle alert, singular and plural, in both languages", () => {
    const pt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);
    const w: Alert = { ...a("Top Game", "bundle"), bundleName: "Big Pack", discount: 25, price: 6000, steamPrice: 8000, bundleItems: 3 };
    const n = alertNotification([w], t, "en")!;
    expect(n.title).toBe("Bundle Big Pack: 3 items from your wishlist");
    expect(n.body).toBe("$60.00 (25% less than buying separately)");
    expect(alertNotification([w], pt, "pt-BR")!.title).toBe("Pacote Big Pack: 3 itens da sua lista");
    const one = { ...w, bundleItems: 1 };
    expect(alertNotification([one], t, "en")!.title).toBe("Bundle Big Pack: 1 item from your wishlist");
    expect(alertNotification([one], pt, "pt-BR")!.title).toBe("Pacote Big Pack: 1 item da sua lista");
    expect(alertNotification([w, a("Sale")], pt, "pt-BR")!.body.split("\n")[0].replace(/\s/g, " ")).toBe("▣ Big Pack: 3 itens da lista por US$ 60,00 (-25%)");
    // An old alert without the field keeps the game wording.
    expect(alertNotification([{ ...w, bundleItems: undefined }], t, "en")!.title).toBe("Bundle Big Pack completes Top Game");
  });
  it("is nothing without alerts", () => {
    expect(alertNotification([], t, "en")).toBeNull();
  });
});

describe("released alerts", () => {
  const r = (currency: string, price: number): Alert => ({ ...a("Pack", "released"), discount: 0, price, currency });
  it("names the item and its price", () => {
    const n = alertNotification([r("USD", 1999)], t, "en")!;
    expect(n.title).toBe("Released: Pack");
    expect(n.body).toBe("$19.99");
    expect(alertNotification([r("", 0)], (k, p) => translate("pt-BR", k, p), "pt-BR")!.body).toBe("já está disponível");
  });
  it("lists several without a discount", () => {
    const n = alertNotification([r("USD", 1999), a("Other")], t, "en")!;
    expect(n.body).toContain("Pack: out now ($19.99)");
  });
});

describe("distance to the lowest price (item 88)", () => {
  const pt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);
  it("adds the gap to a sale notification", () => {
    const n = alertNotification([{ ...a("Game"), lowPrice: 1499 }], t, "en")!;
    expect(n.body).toBe("-50% · $19.99 · $5.00 above the lowest price");
    expect(alertNotification([{ ...a("Game"), lowPrice: 1499 }], pt, "pt-BR")!.body).toContain("a ");
    expect(lowGapText({ ...a("Game"), lowPrice: 1499 }, pt, "pt-BR")).toMatch(/^a .*5,00 do menor preço$/);
  });
  it("keeps the current text without the data or when it does not apply", () => {
    expect(alertNotification([a("Game")], t, "en")!.body).toBe("-50% · $19.99");
    expect(alertNotification([{ ...a("Game"), lowPrice: null }], t, "en")!.body).toBe("-50% · $19.99");
    expect(lowGapText({ ...a("Game"), lowPrice: 1999 }, t, "en")).toBe("");
    expect(lowGapText({ ...a("Game", "low"), lowPrice: 1000 }, t, "en")).toBe("");
  });
  it("shows it per line in a grouped notification", () => {
    const n = alertNotification([{ ...a("A"), lowPrice: 1499 }, a("B")], t, "en")!;
    expect(n.body.split("\n")[0]).toBe("A (-50% · $19.99 · $5.00 above the lowest price)");
  });
});

describe("age of the outside price in a notification (item 111)", () => {
  const nowMs = Date.UTC(2026, 11, 22, 18, 0);
  const at = nowMs / 1000 - 3 * 3600;
  const c = (name: string, outsideAt?: number): Alert => ({ ...a(name, "cheaper"), steamPrice: 4000, price: 2000, discount: 50, outsideAt });
  const when = (secs: number) => {
    const d = new Date(secs * 1000);
    return `${d.toLocaleDateString("pt-BR", { day: "2-digit", month: "2-digit" })} ${d.toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" })}`;
  };
  const pt = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("pt-BR", k, p);
  it("a single item always says when its price was fetched, in absolute day and time", () => {
    const n = alertNotification([{ ...c("Game", at), currency: "BRL" }], pt, "pt-BR", nowMs)!;
    expect(n.body.replace(/\s/g, " ")).toBe(`R$ 20,00 (Steam: R$ 40,00) · preço de ${when(at)}`.replace(/\s/g, " "));
    expect(when(at)).toMatch(/^\d{2}\/\d{2} \d{2}:\d{2}$/);
    // even a price fetched a minute ago
    expect(alertNotification([c("Game", nowMs / 1000 - 60)], t, "en", nowMs)!.body).toContain("price from");
  });
  it("a list marks only the lines whose price was older than an hour when the notice went out", () => {
    const lines = alertNotification([c("Old", at), c("Fresh", nowMs / 1000 - 600), c("Unknown")], t, "en", nowMs)!.body.split("\n");
    expect(lines[0]).toContain("price from");
    expect(lines[1]).not.toContain("price from");
    expect(lines[2]).not.toContain("price from");
  });
  it("is the old text without the field, and never touches other kinds", () => {
    expect(alertNotification([c("Game")], t, "en", nowMs)!.body).toBe("$20.00 (Steam: $40.00)");
    expect(alertNotification([{ ...a("Game", "sale"), outsideAt: at }], t, "en", nowMs)!.body).toBe("-50% · $19.99");
  });
});
