# AniZen

**Your Anime. Your Way.**

Version 0.1.0 — Windows-first native desktop companion foundation, inspired by Stream Tube Desktop's Rust, GPUI and SQLite architecture. ReAnime is the only web content source. This is an original starter implementation, not a fork or a complete native ReAnime client.

## What is implemented in source

- Native dark GPUI interface with Discover, Watchlist, Favorites, History, Local Player and Settings.
- Open ReAnime in the system browser to access its website features as available.
- Save a title by pasting a ReAnime link; filter saved titles, mark favorites and manually track episode progress.
- Store data locally in SQLite; record when saved links are opened and clear that history.
- Open existing local video files with installed mpv (hardware decoding and resume enabled).
- Validate ReAnime URLs and restrict local player inputs to existing video files. No stream extraction, decryption, account scraping or ad bypass.

## Windows setup

1. Install Rust stable via https://rustup.rs/ and Visual Studio Build Tools with Desktop development with C++ and the Windows SDK. Install any additional GPUI prerequisites documented at https://gpui-kit.com/docs/installation/.
2. Extract this archive. Open PowerShell in the `AniZen` directory.
3. Run:

```powershell
cargo test
cargo run
```

For a release executable:

```powershell
cargo build --release
.\target\release\anizen.exe
```

Optional: install mpv from https://mpv.io/installation/ and add its directory to PATH. The local player opens mpv in a separate window. No bundled mpv binaries are included.

The local database is created in the OS local application data directory, typically `%LOCALAPPDATA%\AniZen\library.sqlite3` on Windows. No account or AniZen telemetry is required. ReAnime itself and your browser have their own policies and network behavior.

## How to use

Open ReAnime using Discover. Copy a title's ReAnime URL and enter its name and link in Watchlist. Open saved titles in your browser and manually increment watched episode progress. Favorites and History are views of your saved library. To play a local video, paste its full file path in Local Player and press Play local video.

## Important limitations / next milestone

A direct ReAnime catalog, search, schedules, in-app episode selection, automatic watch progress and libmpv streaming are **not implemented**. ReAnime was inaccessible to the research environment and no official authorized API contract was verified. Do not treat the browser handoff as a native playback integration. Once an authorized integration is available, implement a provider adapter for home, search, titles, episodes, schedules and playback; keep its network requests separate from UI state and avoid assuming website content licenses. No other catalog provider is used.

This package was authored without a Rust toolchain or network-enabled build environment. Rust compilation, UI rendering and mpv playback have not been tested. SQL lifecycle was tested separately in Python SQLite. GitHub Actions is provided to run Rust checks on Windows after you create a repository and push this source; no repository or installer was published.

## Architecture / credits

- `src/main.rs`: GPUI native interface and application state.
- `src/store.rs`, `src/schema.sql`: URL validation and SQLite library.
- `src/player.rs`: local mpv launcher.
- `.github/workflows/windows.yml`: Windows build/test workflow.

Architecture reference: https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop (MIT, Avaneesh Inamdar). No upstream application source is bundled in this original implementation. GPUI Kit: https://github.com/longbridge/gpui-kit. ReAnime: https://reanime.cz/ (independent third-party site; AniZen is not affiliated).
