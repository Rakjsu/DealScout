# DealScout

Desktop app (Tauri 2 + React) that compares game and DLC prices across stores.

## Development

```
npm install
npm run tauri dev
cargo test --manifest-path src-tauri/Cargo.toml
```

## Third-party

`steam_api64.dll` is Valve's Steamworks redistributable, distributed under the Steamworks SDK license. It is used only to check DLC ownership in a short-lived child process.
