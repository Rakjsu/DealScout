import { useState } from "react";

const HOSTS = [/(^|\.)steamstatic\.com$/, /(^|\.)akamaihd\.net$/];

/** Only hosts the CSP allows; anything else is skipped. */
function allowed(url: string | null | undefined): url is string {
  if (!url) return false;
  try {
    const u = new URL(url);
    return u.protocol === "https:" && HOSTS.some((h) => h.test(u.hostname));
  } catch { return false; }
}

const BASE = "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/";

export function capsuleUrl(appid: number): string {
  return `${BASE}${appid}/capsule_184x69.jpg`;
}

/** Candidates in order: the item's own image, the capsule, then the store header. */
function candidates(appid: number, src?: string | null): string[] {
  const list = allowed(src) ? [src] : [];
  list.push(capsuleUrl(appid), `${BASE}${appid}/header.jpg`);
  return list;
}

/** Small decorative cover next to a name; each failure tries the next URL, then a same-size placeholder. */
export function Cover({ appid, src }: { appid: number; src?: string | null }) {
  const urls = candidates(appid, src);
  const key = urls.join("|");
  const [state, setState] = useState({ key, i: 0 });
  // A new appid or src starts over from the first candidate.
  const i = state.key === key ? state.i : 0;
  if (i >= urls.length) return <span className="cover cover-empty" aria-hidden="true" />;
  return (
    <img
      className="cover" src={urls[i]} alt="" width={92} height={43}
      loading="lazy" decoding="async" onError={() => setState({ key, i: i + 1 })}
    />
  );
}
