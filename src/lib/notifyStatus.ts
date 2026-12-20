import type { TranslationKey } from "../i18n/en";

export type NotifyState = "granted" | "denied" | "unasked";

/**
 * `granted` comes from the plugin's isPermissionGranted; `webview` is the webview's own
 * Notification.permission ("default" | "denied" | "granted"), which is the only place a refusal shows.
 */
export function notifyState(granted: boolean, webview: string | undefined): NotifyState {
  if (granted) return "granted";
  return webview === "denied" ? "denied" : "unasked";
}

/** i18n key for the permission line. */
export const notifyStateKey = (s: NotifyState): TranslationKey => `watch.test.state.${s}`;

/**
 * Outcome of the test button: the state after asking, and whether sending failed.
 * Returns the i18n key of the inline message and whether it is an error.
 */
export function notifyTestResult(after: NotifyState, sendFailed: boolean): { key: TranslationKey; error: boolean } {
  if (sendFailed) return { key: "watch.test.failed", error: true };
  if (after !== "granted") return { key: "watch.test.denied", error: true };
  return { key: "watch.test.sent", error: false };
}
