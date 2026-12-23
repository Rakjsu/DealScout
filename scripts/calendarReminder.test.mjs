import { execFileSync } from "node:child_process";
import { describe, expect, it, vi } from "vitest";
import { STEAM_SALES, saleEnd } from "../src/lib/steamSales.ts";
import { LABEL, WARN_DAYS, alreadyOpened, lastSale, momentOf, reminder, run } from "./calendarReminder.mjs";

const DAY = 86_400_000;
const sale = (id, start, end, over = {}) => ({ id, nameKey: "x", start, end, kind: "seasonal_sale", confirmed: true, source: "", ...over });
const A = sale("a", "2027-03-18", "2027-03-25");
const B = sale("b", "2027-06-24", "2027-07-08");
const events = [B, A, sale("fest", "2027-09-01", "2027-09-08", { kind: "fest" }), sale("rumour", "2027-11-20", "2027-12-01", { confirmed: false })];

/** A fake `gh` that keeps the issues it opened. */
function fakeGh(issues = []) {
  const calls = [];
  const gh = (args) => {
    calls.push(args);
    if (args[1] === "list") return JSON.stringify(issues);
    if (args[0] === "issue" && args[1] === "create") {
      issues.push({ number: issues.length + 1, body: args[args.indexOf("--body") + 1] });
      return "https://example.test/issues/1\n";
    }
    return "";
  };
  return { gh, calls, issues, opened: () => calls.filter((c) => c[0] === "issue" && c[1] === "create") };
}

describe("sales calendar reminder", () => {
  it("looks at the last sale the app announces: not fests, not unconfirmed dates, whatever the order", () => {
    expect(lastSale(events).id).toBe("b");
    expect(lastSale([])).toBeNull();
  });

  it("stays quiet until 90 days before the end, exactly", () => {
    const end = saleEnd(B);
    expect(reminder(events, end - WARN_DAYS * DAY - 1)).toBeNull();
    expect(reminder(events, end - WARN_DAYS * DAY)?.title).toBe("Atualizar o calendário de promoções da Steam (acaba em 08/07/2027)");
    expect(reminder(events, end)?.title).toBe("Calendário de promoções da Steam acabou em 08/07/2027");
    expect(reminder([], end)?.title).toBe("Calendário de promoções da Steam está vazio");
  });

  it("opens one issue only, also after it was closed, and a new one for a new end date", () => {
    const g = fakeGh();
    const log = vi.fn();
    const at = saleEnd(B) - 30 * DAY;
    expect(run({ events, now: at, dryRun: false, gh: g.gh, log })).toBe("opened");
    expect(run({ events, now: at + 30 * DAY, dryRun: false, gh: g.gh, log })).toBe("exists");
    expect(g.opened().length).toBe(1);
    expect(g.calls.find((c) => c[1] === "list")).toEqual(expect.arrayContaining(["--state", "all", "--label", LABEL]));
    const more = [...events, sale("c", "2027-10-01", "2027-10-10")];
    expect(run({ events: more, now: at, dryRun: false, gh: g.gh, log })).toBe("fine");
    expect(run({ events: more, now: at + 100 * DAY, dryRun: false, gh: g.gh, log })).toBe("opened");
    expect(g.opened().length).toBe(2);
  });

  it("opens nothing in a dry run and does not touch GitHub while the calendar is fine", () => {
    const g = fakeGh();
    expect(run({ events, now: saleEnd(B) - DAY, dryRun: true, gh: g.gh, log: () => {} })).toBe("dry");
    expect(g.calls.map((c) => c.slice(0, 2).join(" "))).toEqual(["issue list"]); // reads, writes nothing
    const quiet = fakeGh();
    expect(run({ events, now: saleEnd(B) - 200 * DAY, dryRun: false, gh: quiet.gh, log: () => {} })).toBe("fine");
    expect(quiet.calls).toEqual([]);
  });

  it("opens the issue also when the label is there already", () => {
    const g = fakeGh();
    const gh = (args) => { if (args[0] === "label") throw new Error("already exists"); return g.gh(args); };
    expect(run({ events, now: saleEnd(B) - DAY, dryRun: false, gh, log: () => {} })).toBe("opened");
  });

  it("loads with plain Node, as the job runs it (vitest alone would hide an enum or a bad import)", () => {
    execFileSync(process.execPath, ["--input-type=module", "-e", "await import('./scripts/calendarReminder.mjs')"], { stdio: "pipe" });
  });

  it("survives issues without a body", () => {
    expect(alreadyOpened([{ number: 1, body: null }, { number: 2 }], "m")).toBeNull();
  });

  it("never mentions anyone (an @name in an issue notifies that person)", () => {
    for (const now of [saleEnd(B) - DAY, saleEnd(B) + DAY]) {
      const r = reminder(events, now);
      expect(r.title + r.body).not.toMatch(/(^|[^\w])@\w/);
    }
  });

  it("reads the test date strictly", () => {
    expect(momentOf("", 5)).toBe(5);
    expect(momentOf(undefined, 5)).toBe(5);
    expect(new Date(momentOf("2027-06-01", 5)).toISOString().slice(0, 10)).toBe("2027-06-01");
    for (const bad of ["2027-02-30", "2027-13-01", "tomorrow", "2027-6-1", "2027-06-01; ls"]) expect(() => momentOf(bad, 5), bad).toThrow();
  });

  it("the real calendar has an end the job can read", () => {
    expect(lastSale(STEAM_SALES)?.end).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });
});
