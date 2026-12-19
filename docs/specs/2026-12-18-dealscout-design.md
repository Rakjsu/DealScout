# DealScout — Design

Date: 2026-12-18 · Status: approved design, pre-implementation

## Goal

A desktop app that tracks the Steam games and DLCs a user wants, finds the DLCs they are
missing for games they already own, and compares prices across stores — official stores and,
separately marked, key resellers — including discount %, historical low and coupons.

## Constraints

- **Private repository until there is a working prototype, then public.** Written as public
  from day one, so the switch needs no history rewrite: no personal data anywhere in code, fixtures, docs or commit history:
  no names, emails, local paths, SteamIDs, API keys. Test fixtures use made-up IDs.
  Commits use a GitHub noreply address.
- **Multi-language UI.** English default, Portuguese (Brazil) included; adding a language is
  one new dictionary file.
- **Region/currency chosen in the app** (first run), changeable in Settings.
- Own desktop app (window + system tray + notifications), not a browser tab.

## Stack

Tauri 2 · React 19 + TypeScript · Vite · Rust · SQLite (`rusqlite`) for cache and user data ·
Vitest (frontend) · `cargo test` (backend).

## Data sources

| Source | Gives | Auth |
|---|---|---|
| Steam Web API `IPlayerService/GetOwnedGames` | owned games | user's Steam Web API key + SteamID64 |
| Steam `IWishlistService/GetWishlist` | wishlist | SteamID64 (public wishlist) or key |
| Steam Store `appdetails` | DLC list per game, Steam price for region | none; ~200 req / 5 min per IP |
| Steamworks `ISteamApps::BIsSubscribedApp` (local, Steam client running) | which DLCs the user owns — no public Web API reports owned DLC | none; runs as AppID 480 in a short-lived child process |
| IsThereAnyDeal API | price per official store, discount %, historical low, voucher flag | free API key |
| GG.deals Prices API | lowest keyshop price + lowest official price per region | free API key; attribution link required |

Known limits, accepted:
- `appdetails` needs `filters=basic` to include `dlc` (`filters=dlc` alone returns empty).
- GG.deals does not expose per-store keyshop prices, only the lowest.
- ITAD may fall back to USD for some countries; the UI shows the returned currency, never assumes.
- No public API provides coupon codes reliably → coupons are user-managed (see below).

## Features (screens)

1. **Wishlist** — Steam wishlist + items added by hand (search by name/appid).
2. **Missing DLCs** — for each owned game, the DLCs not owned, with Steam price. Scan is
   throttled (~1.5 s between Store calls), resumable, shows progress, cached.
3. **Compare** (per item) — table of official stores: current price, discount %, historical
   low, "needs voucher" flag, final price after the user's applicable coupons. A separate row,
   with a warning label, shows the cheapest keyshop price (GG.deals). Buy button opens the
   store link in the default browser.
4. **Coupons** — user-managed: store, % or fixed amount, minimum purchase, expiry, note.
   Applied automatically to the "final price" column when rules match.
5. **Settings** — language, region/currency, API keys, SteamID, refresh interval, price alerts.

**Alerts:** per item, a target price and/or "notify at historical low". A background refresh
(default every 6 h, while the app/tray is running) updates prices and fires a tray notification.

## Out of scope

Buying/checkout inside the app, scraping coupon sites, console stores, accounts/sync between
devices, mobile app.

## Architecture

```
src/                      React UI
  i18n/                   en.ts, pt-BR.ts, provider + useI18n()
  pages/                  Wishlist, MissingDlcs, Compare, Coupons, Settings
  lib/api.ts              typed wrappers over Tauri invoke
src-tauri/src/
  sources/steam.rs        owned games, wishlist, appdetails (DLC + price)
  sources/itad.rs         store prices, historical low, voucher flag
  sources/ggdeals.rs      lowest keyshop / official price
  ratelimit.rs            per-source token bucket
  db.rs                   SQLite: cache (TTL per source), wishlist, coupons, alerts, settings
  pricing.rs              coupon application + best-offer selection (pure, unit-tested)
  secrets.rs              API keys in Windows Credential Manager (`keyring` crate)
  scheduler.rs            periodic refresh + notifications
  commands.rs             Tauri commands exposed to the UI
```

Each source module is pure parsing + HTTP behind a small trait, so parsers are tested against
saved, anonymized JSON fixtures without network.

## Data & secrets

- SQLite file in the app data dir (`%APPDATA%/DealScout`), never in the repo.
- API keys stored in the OS credential store; SteamID in settings (local only).
- Logs never print keys or SteamID.

## Error handling

- Missing key for a source → that source is skipped and the UI says which key is missing.
- HTTP 429 / rate limit → back off and resume; partial results are kept.
- Item not found on a source (delisted, no match) → row shows "not listed", not an error.

## Testing

- Rust: parsers per source (fixtures), `pricing.rs` (coupon rules, best offer), rate limiter.
- Frontend: i18n completeness (every key present in every language), price formatting per
  currency, Compare table rendering.
- Pre-commit/CI: secret scan (gitleaks) to keep the public repo clean.

## Phases

1. **Foundation + Steam** — scaffold, i18n, settings + keyring, SQLite, owned games, wishlist,
   missing DLCs with Steam price.
2. **Compare** — ITAD + GG.deals, Compare screen, historical low.
3. **Coupons + alerts** — coupons CRUD, final price, background refresh, tray notifications.
4. **Release** — CI, signed updater, README with attribution (GG.deals link).
