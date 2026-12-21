import type { TranslationKey } from "../i18n/en";
import { formatWhen } from "./format";
import type { NotifyExtra } from "./openTarget";

type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

/** The "checks are stalled" notification (item 89): since when, and a click that opens Settings. */
export function stalledNotification(since: unknown, t: T, lang: string): { title: string; body: string; extra: NotifyExtra } | null {
  if (typeof since !== "number" || !Number.isFinite(since) || since <= 0) return null;
  return {
    title: t("stalled.title"),
    body: t("stalled.body", { when: formatWhen(since, lang) }),
    extra: { tab: "settings" },
  };
}
