import type { TranslationKey } from "../i18n/en";

type T = (k: TranslationKey, p?: Record<string, string | number>) => string;

/** Structured error from the backend (see error.rs): a stable code, optional params, and an English message for logs. */
export type ErrorInfo = { code: string; params?: { source?: string; status?: number; until?: number }; message?: string };

/** Code (from the backend `code`) to the i18n key of its sentence. Params: source, status. */
const CODE_KEYS: Record<string, TranslationKey> = {
  missingKey: "error.missingKey",
  steamNotRunning: "dlc.needSteam",
  scanInProgress: "error.scanInProgress",
  invalidSteamId: "error.invalidSteamId",
  invalidInput: "error.invalidInput",
  checkInProgress: "error.checkInProgress",
  cancelled: "scan.cancelled",
  db: "error.db",
  timeout: "error.timeout",
  connect: "error.connect",
  status: "error.status",
  decode: "error.decode",
  network: "error.network",
  rateLimited: "error.rateLimited",
  unauthorized: "error.unauthorized",
  badResponse: "error.badResponse",
  refused: "error.refused",
  steamBlocked: "error.steamBlocked",
  steamRateLimited: "error.steamRateLimited",
  ownershipTimeout: "error.ownershipTimeout",
  ownershipFailed: "error.ownershipFailed",
  keychain: "error.keychain",
  internal: "error.internal",
};

const SOURCE_KEYS: Record<string, TranslationKey> = {
  steam: "source.steam",
  ggdeals: "source.ggdeals",
  itad: "source.itad",
  // Augmented Steam (temporary, remove when the ITAD key exists — item 66)
  augmented: "source.augmented",
};

/** Every code the backend can send (the tests check each has a sentence in both languages). */
export const ERROR_CODES = Object.keys(CODE_KEYS);

/** Local "HH:MM" of a unix time in seconds (24 h, so it reads the same in both languages). */
export function clockText(unix: number): string {
  const d = new Date(unix * 1000);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Translated sentence for a backend error. Unknown codes get the generic sentence with the technical detail as a short suffix. */
export function errorInfoText(info: ErrorInfo, t: T): string {
  const key = CODE_KEYS[info.code];
  if (!key) return t("error.unknown", { detail: info.message || info.code });
  const src = info.params?.source;
  return t(key, {
    source: t(src && SOURCE_KEYS[src] ? SOURCE_KEYS[src] : "source.generic"),
    status: info.params?.status ?? 0,
    time: info.params?.until ? clockText(info.params.until) : "--:--",
  });
}

/** Like errorInfoText, naming `source` when the backend did not (a failure of one price source). */
export function sourceErrorText(info: ErrorInfo, source: "steam" | "ggdeals" | "itad" | "augmented", t: T): string {
  return errorInfoText({ ...info, params: { ...info.params, source: info.params?.source ?? source } }, t);
}

/** The backend refused because the service's quota ran out. */
export const isRateLimit = (info: ErrorInfo | null | undefined): boolean => info?.code === "rateLimited";
