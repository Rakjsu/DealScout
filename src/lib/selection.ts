/** Helpers for lists of items to total or fetch (the "I'll buy" marks live in budget.ts). */

/** The items that are not muted (a muted DLC is neither fetched nor counted in a cost line). */
export function withoutMuted<T extends { appid: number }>(items: readonly T[], isMuted: (appid: number) => boolean): T[] {
  return items.filter((d) => !isMuted(d.appid));
}
