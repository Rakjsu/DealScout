/**
 * Opens ONE GitHub issue when the hand-kept Steam sales calendar (src/lib/steamSales.ts) is about to
 * run out (item 114). Without it the seasonal reminders would just stop, and the app only says so
 * once the last date is past. It never looks the new dates up: it reminds a person to do it.
 *
 * Run by .github/workflows/sales-calendar.yml. By hand, without opening anything:
 *   DRY_RUN=true TODAY=2027-06-01 node scripts/calendarReminder.mjs
 * Needs Node 22.18+ (it imports the .ts calendar directly) and the `gh` CLI signed in.
 */
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { STEAM_SALES, pacificTenAm, saleEnd } from "../src/lib/steamSales.ts";

const DAY_MS = 86_400_000;
/** How long before the end of the last seasonal sale the issue opens (the job may skip a month or two). */
export const WARN_DAYS = 90;
export const LABEL = "sales-calendar";

/** The end of the last sale the app announces (seasonal and confirmed), or null when there is none. */
export function lastSale(events) {
  return events
    .filter((s) => s.kind === "seasonal_sale" && s.confirmed)
    .reduce((a, b) => (a && saleEnd(a) >= saleEnd(b) ? a : b), null);
}

/** The issue to open at `now` (ms), or null while the calendar still reaches far enough. */
export function reminder(events, now) {
  const last = lastSale(events);
  if (last && saleEnd(last) - now > WARN_DAYS * DAY_MS) return null;
  // One issue per end date: updating the calendar moves the date, so the next one is a new issue.
  const marker = `<!-- ${LABEL}:${last ? last.end : "empty"} -->`;
  const when = last ? last.end.split("-").reverse().join("/") : "";
  const over = !last || saleEnd(last) <= now;
  return {
    marker,
    title: !last ? "Calendário de promoções da Steam está vazio"
      : over ? `Calendário de promoções da Steam acabou em ${when}`
      : `Atualizar o calendário de promoções da Steam (acaba em ${when})`,
    body: [
      marker,
      last
        ? `A última promoção sazonal do calendário ${over ? "acabou" : "acaba"} em **${when}**. Sem datas novas, o DealScout para de avisar "começa amanhã", "começou" e "última chamada", e de checar os preços logo na virada.`
        : "Não há nenhuma promoção sazonal confirmada no calendário, então o DealScout não avisa de nenhuma.",
      "",
      "O que fazer:",
      "1. Abrir a lista da Valve: https://partner.steamgames.com/doc/marketing/upcoming_events",
      "2. Pôr as datas novas em `src/lib/steamSales.ts` (o começo do arquivo explica como) e os nomes em `src/i18n/en.ts` e `src/i18n/pt-BR.ts`.",
      "3. Lançar uma versão: o calendário vai dentro do app.",
      "",
      "Se a Valve ainda não publicou as datas, deixe este pedido aberto. Ele é aberto uma vez só para esta data; fechar sem atualizar não abre outro.",
      "",
      "_English: the hand-kept Steam sales calendar is about to run out; add the new dates and release. Opened by `sales-calendar.yml`._",
    ].join("\n"),
  };
}

/** The issue (open or closed) already opened for this end date. */
export function alreadyOpened(issues, marker) {
  return issues.find((i) => (i.body ?? "").includes(marker)) ?? null;
}

/** `gh` runs the GitHub CLI with these arguments and returns its output (replaced in the tests). */
export function run({ events, now, dryRun, gh, log }) {
  const r = reminder(events, now);
  if (!r) {
    log(`Calendar is fine: last seasonal sale ends on ${lastSale(events).end}, more than ${WARN_DAYS} days away.`);
    return "fine";
  }
  const issues = JSON.parse(gh(["issue", "list", "--label", LABEL, "--state", "all", "--limit", "200", "--json", "number,body"]));
  const old = alreadyOpened(issues, r.marker);
  if (old) {
    log(`Already opened as issue ${old.number}: nothing to do.`);
    return "exists";
  }
  if (dryRun) {
    log(`Dry run, would open:\n${r.title}\n\n${r.body}`);
    return "dry";
  }
  try {
    gh(["label", "create", LABEL, "--color", "FBCA04", "--description", "The Steam sales calendar needs new dates"]);
  } catch { /* It is there already (kept as it is); a real failure shows up in the next call. */ }
  log(`Opened ${gh(["issue", "create", "--title", r.title, "--body", r.body, "--label", LABEL]).trim()}`);
  return "opened";
}

/** The moment to judge: TODAY (YYYY-MM-DD, for tests) or now. A mistyped date is an error, not "now". */
export function momentOf(today, nowMs) {
  if (!today) return nowMs;
  const at = /^\d{4}-\d{2}-\d{2}$/.test(today) ? pacificTenAm(today) : NaN;
  if (Number.isNaN(at) || new Date(at).toISOString().slice(0, 10) !== today) throw new Error("TODAY must be a real date, YYYY-MM-DD");
  return at;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const dryRun = process.env.DRY_RUN === "true";
  // A pretended day would open the real, once-only issue for that end date.
  if (process.env.TODAY && !dryRun) throw new Error("TODAY only works together with DRY_RUN=true");
  run({
    events: STEAM_SALES,
    now: momentOf(process.env.TODAY, Date.now()),
    dryRun,
    gh: (args) => execFileSync("gh", args, { encoding: "utf8" }),
    log: console.log,
  });
}
