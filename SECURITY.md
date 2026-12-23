# Security

## Which version gets fixes

Only the latest release. DealScout looks for updates by itself and installs them when you click.

## Reporting a problem

Please do not put the details in a public issue.

- If the repository's **Security** tab shows **Report a vulnerability**, use it: only the maintainer sees the report.
- If it does not, open an issue saying only "I found a security problem", without the version, the steps or an example. The maintainer then opens a private report on GitHub and invites you to it.

What helps: the version (Settings, "Updates"), what someone could do with the problem, and the steps to see it. Never send your API keys or your SteamID; the diagnostics text the app copies leaves both out.

This is a hobby project kept by one person, so there is no promised response time.

## What the app does with your data

- API keys are kept in the Windows Credential Manager, never in files, logs or backups.
- Lists, prices, alerts, settings and your SteamID are kept in a local database on your PC. The app has no server of its own and no telemetry.
- To work, it talks directly to these services, and only sends what each one needs:
  - Steam: your SteamID and your Steam key (your games and your wishlist), and the ids of the items it looks up.
  - GG.deals and IsThereAnyDeal, when you add a key: that key, your region and the ids of the items.
  - Augmented Steam, only if you turn it on: your region and the ids of the items.
  - GitHub: the check for a new version and its download.
- Backups are copies of that database, so they hold your SteamID (never your keys). Keep that in mind when you pick a second backup folder that is shared or synced.
- Updates are signed; the app refuses an installer whose signature does not match the key built into it.
