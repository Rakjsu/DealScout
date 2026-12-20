import { describe, expect, it } from "vitest";
import { alertNotification, type Alert } from "./alerts";
import { translate } from "../i18n";

const t = (k: Parameters<typeof translate>[1], p?: Record<string, string | number>) => translate("en", k, p);
const a = (name: string, kind: Alert["kind"] = "sale"): Alert => ({ appid: 1, name, kind, discount: 50, price: 1999, currency: "USD" });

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
  it("is nothing without alerts", () => {
    expect(alertNotification([], t, "en")).toBeNull();
  });
});
