# DealScout
Tauri 2 + React 19 + Rust. Spec: docs/specs/. Plans: docs/plans/.
- Dev: `npm run tauri dev` · Tests: `npm test` and `cargo test --manifest-path src-tauri/Cargo.toml`
- Repo will be PUBLIC: never commit personal data (names, emails, paths, SteamIDs, keys). Fixtures use fake IDs.
- No `Co-Authored-By` in commits.
- Every UI string goes through `src/i18n` (en + pt-BR). Keys in keyring, never in files.
- Store API: `filters=basic,price_overview`, ≥1.5 s between calls.
