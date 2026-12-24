# DealScout

A Windows desktop app that keeps an eye on the games you want on Steam.

- **Wishlist:** your Steam wishlist with current prices, discounts and the lowest price ever recorded; filter by discount, max price (free items always pass; unpriced ones do not) and hide "coming soon". A total line under the filters sums what is shown (search, filters and hidden muted items respected): the Steam total and, after "Compare all", the best combination of official stores (with your extra cost), how many are cheaper outside Steam and, separately, with key resellers. Before comparing it shows only the Steam total and makes no calls. Best deals has the same total, plus an "I'll buy" box on every row (see below).
- **Missing DLCs:** each game is one closed row (count, best discount, total) that opens with a click; "Expand all" / "Collapse all" is remembered, a search opens the games it finds, and the game's actions sit behind the "..." button. Every DLC row has the alerts menu (any sale, lowest price only, muted), inheriting its game's mode; muting a DLC hides it (while "hide muted" is on), keeps the keyboard focus on the next row and announces it, and the cost to complete ignores muted DLCs. Scans the games you own and lists their DLCs you do not have yet (season passes you already own the contents of are marked as covered). The scan is manual, so when the last one is more than 14 days old, Best deals and this tab say so in words (DLCs released since do not show up, bought ones may still be listed, and the DLC bundle alerts are paused); Best deals offers a shortcut here and "Remind me in 7 days". Nothing scans by itself and no notification is sent for it.
- **Best deals now:** everything on sale from both lists in one place, with "Compare all", the best price outside Steam, and a "cheaper outside Steam" filter. Prices from other stores are kept for 6 hours when asked for; a screen left open for days can still show older ones, so a price past that age shows how old it is ("2 d ago") under it, a line under the list counts them, and "Compare all" fetches again just those (it still skips the ones that are fresh).
- **I'll buy and a budget:** every row has an "I'll buy" box. The marks are saved at once (they survive a restart, a price check, clearing the cache and switching account or region; only you change them). A bar stays at the top of the list with how many items you marked on sale, what they cost and what they save; it always counts every mark, also the ones a filter or the search hides. "See the list" opens them (items that left the sale are dimmed, with the reason: "not on sale now", or "left your list (bought or removed)"). Type what you have and press "Choose for me": it picks, among the items shown (the wishlist, or the missing DLCs too if you turn that option on under "More filters"), what fits, keeping what you ticked by hand, and opens the list so you see it. It looks first at the ones at their lowest price ever, then at your Steam wishlist order when there is one, then at the biggest discount, then the biggest saving; it takes each one that still fits. It does not look for the best combination, never picks a pass together with a DLC it already includes, and leaves out DLCs whose game it cannot find in your library (from the last saved library, no network). Items you remove after it chose them are not chosen again until you press "Consider again". "Mark all shown", "Clear", "Choose for me" and "Remove the ones not on sale" can be undone once. It buys nothing: it only ticks boxes.
- **Real cost outside Steam:** Settings has an optional "extra cost when paying outside Steam" (0 to 20%, off by default; around 4% is typical for a Brazilian card in a foreign currency, but it changes by law and by bank). It is added to the price of every store other than Steam in the comparison columns, the saving, the "cheaper outside Steam" filter and sort, the cost of completing a game's DLCs and the "cheaper than Steam" alert. Steam prices are never changed, and only prices in the same currency are compared.
- **Compare:** prices in other official stores and key shops for any item, through [GG.deals](https://gg.deals/) (and [IsThereAnyDeal](https://isthereanydeal.com/) when you have a key; without a key you can opt in to the temporary Augmented Steam source, see below). After "Compare all", a row that is cheaper outside Steam names the store under the item (with a link, whether the key is a Steam key or where it activates, and the coupon the price needs); the name comes from the per-store offers (IsThereAnyDeal or Augmented Steam), and when only GG.deals has that price the row just links to its page, because GG.deals does not say which store it is. "Does not work with the game on Steam" means a DLC bought there is not added to the game you own on Steam.
- **Alert rules:** Settings has "Alert on sales from" (any discount, 25, 50 or 75%): ordinary sales below it are still tracked but do not notify, while the lowest price ever and "Free now" always do (the default is any discount, as before). Lowering or raising it never alerts about a discount that already existed, only a later increase does. Each item also has an alerts menu in the lists: any sale (follows the minimum), lowest price only (a small badge marks it) or muted. "Always alert my first items" makes the first 10, 25, 50 or 100 of your Steam wishlist order alert on any sale, whatever the minimum (not for items set to lowest price only or muted).
- **Steam wishlist order:** the wishlist can be sorted by "My Steam order" (your own priority on Steam) or "Waiting the longest" (date added), and shows since when each item is on your list.
- **Steam bundles:** official bundles that complete a game's missing DLCs, and (also for the wishlist) bundles that hold items from your wishlist for less than buying them separately. The Wishlist tab shows a one-line "N bundles cheaper than buying separately" strip (closed by default) with the bundle, the wishlist items it holds, the separate and bundle prices, the saving, how many extra items come along and whether it is sold only whole; items inside one get an "in a bundle" badge. The same percentage of "Cheaper outside Steam" in Settings raises one alert per bundle (the first sight only records). Steam works out the final price in the cart; ownership is only checked by the DLC scan you start, an app not known counts as not owned.
- **Price alerts:** a background check (every few hours, also from the tray) notifies you when something goes on sale, its discount grows, or it reaches its lowest price ever (also when a game you just added is already at its lowest, up to 10 such alerts per check, never on the very first check). With more than 500 sales at once, the lowest-price lookups rotate between checks so every sale is reached, and Settings shows how many were skipped in the last round. The "cheaper outside Steam" alert reaches the whole wishlist, not only the sales: of the 500 lookups per check, up to 100 are reserved for wishlist items waiting to be compared (the longest without a comparison first; whatever the sales do not use goes to them too, and an answer GG.deals gave in the last 6 hours costs no place), so a long wishlist takes a few checks to be compared once, Settings says how many are still waiting, and the first comparison of an item only records its price gap, never alerts. The check also keeps your saved wishlist up to date (the Wishlist tab, Best deals and the bundles use that copy), so a game added or removed on Steam shows up after the next check without reopening the app or pressing refresh. The "cheaper outside Steam" notification says when that store price was fetched ("price from 22/12 14:30"; in a list of several, only for prices more than an hour old). A paid item that drops to 100% off gets its own "Free now" notification (and a badge in the lists) instead of the plain sale one. A plain sale also says how far it is from the lowest price ever (needs a GG.deals key; only for items looked up in that check). If checks keep failing (3 in a row, or no new price for over a day), one notification says since when and opens Settings; the Steam pause has its own message. Clicking a notification brings the app to the front on the matching offer (on Windows this works while the notification is on screen, not after it moves to the Action Center).
- English and Brazilian Portuguese.

DealScout is not affiliated with or endorsed by Valve, GG.deals, IsThereAnyDeal or Augmented Steam.

![Best deals now: wishlist games and missing DLCs on sale, with lowest-price badges](docs/images/best-deals.png)

<sub>Screenshot with sample data.</sub>

## Install

Download `DealScout_x.y.z_x64-setup.exe` from the [Releases](../../releases) page and run it. It installs to `C:\Program Files\DealScout` and asks for administrator rights. The installer is not code-signed yet, so Windows SmartScreen may warn: choose **More info → Run anyway**.

Requirements: Windows 10 or 11 (64-bit), with the Steam client installed for the DLC scan.

## Setup

Open **Settings** (the index on the left jumps between its sections) and fill in the **Account and keys** card, then click **Save account and keys** (everything else on that screen saves as soon as you change it):

| What | Where to get it | Needed for |
|---|---|---|
| SteamID64 (17 digits) | Your profile link on [steamid.io](https://steamid.io/) | Everything |
| Steam Web API key | [steamcommunity.com/dev/apikey](https://steamcommunity.com/dev/apikey) | Missing DLCs (reads your library) |
| GG.deals API key | gg.deals → account settings → API (free, personal use) | Compare, lowest-ever badge and alerts |
| IsThereAnyDeal API key | isthereanydeal.com → apps (new keys are currently paused) | Optional: per-store prices and store coupons |

Your Steam profile and **game details** must be public for the wishlist and library to be readable. The DLC scan also needs the Steam client running: it asks Steam which DLCs you own, in a short-lived helper process.

Keys are tested when you click **Save account and keys** and are kept in the **Windows Credential Manager** (service "DealScout"), never in files. Each key can be removed from Settings. Everything else (saved lists, price cache, alert history) lives in `%APPDATA%\com.dealscout.desktop\dealscout.db`.

## Updates

Once a signed release is published, the app checks GitHub Releases a few seconds after it starts and once a day, tells you when a new version exists, and updates only when you click **Update and restart** (Settings > Updates). It backs up the database first (see Database backups). Maintainers: see [docs/release.md](docs/release.md) (Portuguese) for the signing key and the release steps.

## Build from source

Prerequisites: [Node.js](https://nodejs.org/) 22, [Rust](https://rustup.rs/) (stable) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS. On Windows that is the Visual Studio C++ Build Tools and WebView2 (already part of Windows 11); some crypto dependencies may also want CMake and NASM. On Linux: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev pkg-config`.

```
npm install
npm run tauri dev        # run in development
npm test                 # UI tests
cargo test --manifest-path src-tauri/Cargo.toml
npx tauri build          # Windows installer in src-tauri/target/release/bundle/nsis/
```

Pushing a tag such as `v0.2.0` makes GitHub Actions build the installer and attach it to a draft release.

## Data sources and limits

- Steam Store and Web APIs: wishlist, library, prices (at most one store call every 1.5 s, to respect Steam's rate limit).
- **Steam's limit is respected:** if Steam answers "too many requests" (HTTP 429), DealScout reads the wait it asks for (`Retry-After`, at most 15 minutes, one minute when none is given) and makes no Steam call until then, even after a restart. The price check keeps what it already got and says "Steam limited the requests; resuming at 14:30"; the automatic check is rescheduled for just after that time, and a DLC scan stops at that point (what it read is kept, so the next scan continues from it). Nothing to do: it resumes by itself.
- Prices outside Steam: data provided by [GG.deals](https://gg.deals/); optional [IsThereAnyDeal](https://isthereanydeal.com/).
- Augmented Steam (temporary, off by default, unofficial): an opt-in setting that, while you have no IsThereAnyDeal key, asks `api.augmentedsteam.com` for per-store prices and the all-time low. The data is IsThereAnyDeal's, served by the Augmented Steam extension's server; it may stop working at any time and will be removed once an IsThereAnyDeal key is in use. Never used when you have an IsThereAnyDeal key.

## Troubleshooting

DealScout writes a small rotating log (about 1 MB per file, a few kept) to `%LOCALAPPDATA%\com.dealscout.desktop\logs`. In Settings, **Open log folder** opens it and **Copy diagnostics** copies a report (version, last check, last error, the last log lines) to paste in a bug report. The log and the report hide your API keys, your SteamID and your user folder.

### Database backups

Your muted items, alert history and price history live in a local SQLite database (`dealscout.db` in the app data folder, `%APPDATA%\com.dealscout.desktop` on Windows). DealScout copies it once a day to a `backups` folder beside it, as `dealscout-YYYYMMDD-HHMMSS.db` (UTC), and keeps the last 5. **Back up now** in Settings makes `dealscout-YYYYMMDD-HHMMSS-manual.db` copies, kept apart (the last 3), so they never push out the daily ones. Right before an update is installed (and before the database layout is changed by a new version) it also makes `dealscout-YYYYMMDD-HHMMSS-update.db`, kept apart too (the last 3), unless a valid backup less than an hour old exists; if that backup fails, the update is not installed unless you choose **Update anyway**. Every copy is checked before it is kept. **Open backups folder** in Settings opens it.

On every start the database is checked before use. A database written by a newer DealScout is never touched: this version refuses to open it and asks you to install the newest one. If it is damaged, it is renamed to `dealscout.db.corrupt-<date>` (kept, not deleted), the newest backup that passes the check is restored, and a notice is shown once. With no good backup, DealScout starts with an empty database.

To restore by hand: quit DealScout (also from the tray), delete `dealscout.db-wal` and `dealscout.db-shm` if present, copy the backup you want over `dealscout.db` (or rename it to that), and start the app again.

**Second folder.** In Settings > Backup, **Choose folder...** opens the system folder picker. Every good backup (daily, **Back up now**, before an update, before a database change) is then also copied there, checked and kept with the same limits per group. The copy runs after the local backup, on its own thread, so a share that is slow or offline never delays the local backup, an update or closing the app; if it fails the card says so (with the time) and DealScout tries again on its next pass, copying what was missed. You can use the same folder on two PCs: each writes to its own subfolder, `DealScout - <computer name>`, and the cleanup only touches that subfolder and only files with DealScout's exact backup names. The folder must exist, be writable, and be neither the backups folder nor inside the app data folder. **Stop copying** forgets the folder and deletes nothing there. The folder path is personal data: it is shown only on the card, and never written to the log or the diagnostics (which only say whether the second folder is off, ok or failing).

**Restore from the app.** **Restore a backup...** lists the backups of this PC, of the second folder and of the other PCs' `DealScout - *` subfolders (date, kind, where, size; damaged ones and ones from a newer DealScout are shown but cannot be chosen). After a confirmation that says what is replaced (muted items, alert history, price history, settings; the API keys stay in the Windows credential vault), DealScout saves the current state as a backup, prepares the chosen one next to the database (checked, keeping this PC's own second folder setting) and restarts. On the next start, before the database is opened, the current database and its `-wal`/`-shm`/`-journal` files are renamed to `*.replaced-<date>` and the prepared file takes its place; if that fails the previous database is put back and a notice says so, and a power cut at any moment leaves either the old or the new database. The renamed files are deleted on a later start that opens fine. It does not run while a scan, a price check, a cache cleanup or a backup is running. If the backup is more than a day old, the first price check after restoring only records prices and raises no alerts for discounts that already existed.

### Cache cleanup and sales calendar

Once a day DealScout deletes cache entries (store data) not refreshed for 120 days, longer than any of its own expiry times. Muted items, alert history, price history, alert baselines and settings are never touched, nor is the data the app shows offline (last prices, lists and Augmented Steam data are kept). **Clean old cache now** in Settings does it on demand and shows the database size; it never runs during a backup.

The Best deals tab shows the running or next Steam seasonal sale and a calendar of Steam events. The dates are kept by hand in `src/lib/steamSales.ts` (source: Valve's list of upcoming events, linked in the file); nothing is fetched at run time, so the file needs an update when the calendar runs out. A GitHub job (`sales-calendar.yml`, monthly and on every push to `main`) opens one issue 90 days before the last seasonal sale ends, as a reminder.

**Tray tip:** hover the tray icon to see the last check at a glance ("12 on sale · 3 at lowest price · checked: 14:30"; it also says when nothing was checked yet or the last check failed). The tray menu has "Best deals", which brings the window to the front on that tab. The counts leave out muted items. "Lowest price" uses the same lowest price the lists show (stored answers plus the lookups of that check), so it matches the tags; items never looked up make it "at least N", and without a GG.deals key or stored history that part is left out. At the top of Best deals, "Prices from 14:30 (2 h ago)" tells how old the prices are; past twice the check interval it is marked "outdated". Next to it, "Refresh prices" runs a check (disabled while one is already running, including the automatic one), and "N items without an updated price" appears when Steam did not return some of them.

With "Warn when a seasonal Steam sale starts" on (the default, and only while notifications are on), DealScout also sends a notification the day before, when a seasonal sale starts and in its last 24 hours ("last call", with the local date and time it ends and, when the last check has the data from the last 24 hours, how many wishlist items are on sale and, when above zero, how many of them are at their lowest price ever, "at least" if some were never looked up; right after the first sentence it says how many of the items you marked "I'll buy" are still on sale, or just how many you marked when the last check is too old to trust), even with the window hidden in the tray. A start you missed (computer off) gets a single "on until..." notice, never a repeat, the last call replaces any pending "started"/"on" notice, and ended sales are never announced. Clicking it opens Best deals. Independently of that switch, the background check runs once more about 12 minutes after a confirmed seasonal sale starts, with fresh prices (not the up to 1 h old cache), so the numbers do not lag behind the start; "Next check" in Settings already shows that time.

## Third-party

`steam_api64.dll` is Valve's Steamworks redistributable, shipped with the installer under the Steamworks SDK license. It is not kept in this repository: the build copies it from the [`steamworks-sys`](https://crates.io/crates/steamworks-sys) crate.

## License

[MIT](LICENSE)
