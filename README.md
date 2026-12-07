# AniZen 0.2 — native client preview

This branch replaces browser handoffs with an original native GPUI catalog and an embedded libmpv player based on Stream Tube Desktop's MIT-licensed engine. It is **not a finished release**.

## Implemented in source
- Native discovery/search grid, title details and episode selection.
- Experimental ReAnime metadata requests: `/api/v1/search`, `/api/v1/anime/{slug}`, `/api/v1/anime/{slug}/episodes`, and `/api/v1/search?sort=popularity_desc` and `/api/v1/home/latest-aired`. These are community-observed routes, not a verified official .cz contract. Errors are shown in the app; no fallback browser tab.
- Existing SQLite library schema and watchlist, favorite, history and manual episode progress preserved. New per-media resume table.
- Embedded libmpv video surface for local files and authorized direct HTTPS media URLs; hardware decoding requested, pause, seek, speed, subtitle cycling and fullscreen controls.
- Periodic local playback position saving and resume.

## Not complete
ReAnime live API compatibility is not verified. Selecting an episode does not automatically resolve a stream; a permitted direct media URL is required. Adaptive quality selection, full history/completion synchronization, native player GUI smoke tests, and self-contained runtime packaging remain outstanding. The current package does not bundle libmpv: a compatible libmpv-2.dll must be installed beside the executable, with its own dependencies and licensing. Do not publish as a finished app.

## Build
Windows x64: Rust stable MSVC, Visual Studio C++ build tools and Windows SDK. Run `cargo test --release` and `cargo build --release`. GitHub Actions builds and uploads a preview ZIP; an explicitly pushed v* tag publishes a prerelease only.

Existing database: %LOCALAPPDATA%\\AniZen\\library.sqlite3. No existing library tables are deleted.

## Credits
Original AniZen code: MIT, see LICENSE. The embedded libmpv binding is adapted from [Stream Tube Desktop](https://github.com/Avaneesh-Inamdar/Stream-Tube-Desktop), copyright Avaneesh Inamdar, MIT (see LICENSE-StreamTube). libmpv is an independent runtime with its own license; no libmpv binaries are distributed in this preview. ReAnime is independent and AniZen is unaffiliated.

## Catalog UI revision
Dark green-accented native shell, featured title, poster cards, latest episodes and popularity-ranked catalog. The older `/api/top/anime` route returned 404 in CI and was replaced. Search succeeded in the prior live smoke test. Latest and popularity routes remain subject to the live smoke test; no fake titles or alternate catalog providers are used.

## Movies & TV tab (Windows)

Select **Movies & TV** in the sidebar to open the actual PopcornMovies website inside an isolated WebView2 panel. It is a combined website tab, not a native movie catalog or a libmpv playback provider. No API key is required. Install the Microsoft Edge WebView2 Runtime if it is missing. The site may fail to load or play content because of site-side availability, restrictions, or browser compatibility; AniZen does not bypass these restrictions. No native IPC handler, stream extraction, custom script injection, external pop-up window, or automatic download is provided. The panel uses an incognito browser profile and is destroyed when leaving the tab. Website history, favorites and playback progress do not sync to AniZen's local library. The native anime catalog and player remain separate.
