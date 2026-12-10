# TriViewer – handoff

## Status
- **Phase 0 (scoping) – done.** The spec is agreed (`SPEC.md`). Code references below were verified against tag `1.5.5`.
- **Phase 1 (pipeline) – done.** Branch `triviewer` (from `master` = 1.5.5 + docs) adds `.github/workflows/triviewer-windows.yml`. First run (id 48378010228) was green in 54 min on a cold vcpkg cache. Artifacts: `triviewer-portable-windows-x86_64` (24 MB, self-extracting exe) and `triviewer-unsigned-windows-x86_64` (33 MB build dir). Later runs should be faster now that the vcpkg binary cache is saved.
- **Phase 2 (Rust core) – done.** Commit 04befbb, CI run 48405877089 green in 28 min (vcpkg cache hit). See "Phase 2 notes" below. Not yet tested on Windows: the UI is still upstream's, so slots can only be set once Phase 4 adds the Network cards (or by hand in `%APPDATA%\TriViewer\config\TriViewer_local.toml`, section `[options]`).
- **Phase 3 (main window) – done.** Commit 2467e41, CI run 48497653628 green in 24 min. See "Phase 3 notes". Not yet tested on Windows.
- **Phase 4 (settings, theme, languages) – done.** Commit f241f5e, CI run 48506712629 green in 24 min. See "Phase 4 notes". Not yet tested on Windows.
- **Phase 5 (owner testing) – in progress.** Probe and connect fixes confirmed by the owner. Extra features added on request: "Move to Server N" in the Server 1/2 card menu, and an Import button (right of search on Server 1/2/Public) that copies PCs from a stock RustDesk on the same PC (`%APPDATA%\RustDesk\config\peers`) into the current tab. Both work on whole peer files (`src/triviewer.rs`: `move_peer`, `list_stock_peers`, `import_stock_peers`; dialog in `flutter/lib/desktop/widgets/triviewer_import_dialog.dart`). Next: owner retests these; known polish items: dialogs/toolbars that still print the raw `id@srvN`; optional exe rename, icon, About text. The fork's `master` is protected by an active ruleset.

## Starting a new session
Owner prerequisites (one-time):
1. Link GitHub to Claude: claude.ai → Settings → Connectors → GitHub, and give access to `dpetropoulos-lemco/rustdesk-triviewer`.
2. On the fork, open the **Actions** tab and enable workflows. Then **disable** every upstream workflow, especially `flutter-nightly.yml`, which runs nightly on a cron and builds every platform. Only `triviewer-windows.yml` (added in Phase 1) should run.

Kickoff prompt for a new chat:
> Continue the TriViewer project in `dpetropoulos-lemco/rustdesk-triviewer`. Attach it with push access, read `CLAUDE.md` and `docs/triviewer/HANDOFF.md`, then do the next phase in the Status section. Keep to the token rules in CLAUDE.md.

## Phase plan
Each phase is one session. Before ending a phase, update **Status** and **Log**.

### Phase 1 – Repo and build pipeline
- Create branch `triviewer` from tag `1.5.5` (fetch tags from `https://github.com/rustdesk/rustdesk` if the fork lacks them). Commit `CLAUDE.md` and `docs/triviewer/*`.
- Add `.github/workflows/triviewer-windows.yml` (trigger: `workflow_dispatch` plus push to `triviewer`). Base it on `flutter-build.yml`, taking only:
  - `generate-bridge` (`uses: ./.github/workflows/bridge.yml`), which generates the flutter_rust_bridge files with Flutter 3.22.3;
  - `build-RustDeskTempTopMostWindow`, x64 matrix entry only;
  - `build-for-windows-flutter` (L185), **x86_64-pc-windows-msvc matrix entry only** (drop aarch64), with `upload-artifact: true`.
  - Drop `validate-update-metadata-keys`, signing, SBOM, update metadata and release-upload steps (they need upstream secrets). Remove `needs:` references to dropped jobs.
- Goal: a green run that produces an unsigned x64 artifact (the portable exe and/or the build dir zip) from unmodified 1.5.5. This proves the pipeline before any code change.
- Try a local check environment in the session sandbox: Rust toolchain + `cargo check` (the `hbb_common` package at minimum), and the Flutter SDK (git clone) + `flutter analyze`. Note in the Log what works, so later phases know whether they can check before pushing.

### Phase 2 – Rust core (viewer mode, server slots, probes)
1. **Hard settings at startup.** In `src/common.rs` near `load_custom_client()` (L2518), or early in `core_main()` (`src/core_main.rs` L45), write directly into `config::HARD_SETTINGS` / `BUILTIN_SETTINGS`. The signed `custom.txt` path (`read_custom_client`, L2616) needs RustDesk's private key, so it can't be used.
   - `conn-type=outgoing` → `is_outgoing_only()` (hbb_common `config.rs` L2929). The mediator idles (`rendezvous_mediator.rs` L317), no service is created (`platform/windows.rs` `get_create_service` L4132, `get_import_config` L4110), and the UI hides the hosting panes.
   - `disable-account=Y`, `disable-ab=Y` (`config.rs` L2957–2964), `disable-installation=Y` (L2967) as appropriate, plus `hide-remote-printer-setting` (Flutter `kOptionHideRemotePrinterSetting`).
   - Verify each key's exact spelling against `config.rs` `keys::` and Flutter `consts.dart`.
2. **App identity.** `APP_NAME` (`config.rs` L71) → `"TriViewer"`. Also `flutter/windows/runner/main.cpp` L87 (`app_name`) and `Runner.rc` L93/L98. Keep the exe name `rustdesk.exe` for now: `build.py` L885/L948/L954 reference it, and renaming is optional later. Confirm the config dir and IPC pipe names change.
3. **Server slots.** Store them in **LocalConfig** (no IPC needed in a viewer): keys `triviewer-srv1-host`, `triviewer-srv1-key`, `triviewer-srv2-host`, `triviewer-srv2-key`. Use `LocalConfig::get_option`/`set_option` (`config.rs` L2286/L2361); from Flutter, use `bind.mainGetLocalOption` / `mainSetLocalOption` (`flutter_ffi.rs` L1241/L1282).
4. **Alias resolution.** In `LoginConfigHandler::initialize` (`client.rs` L2921 block), when `server` is `srv1` or `srv2`, replace it with the configured host and key. If the host is empty, fail with "Server N is not configured". Keep `id = "{real_id}@{alias}"` so peer config, history and favorites are keyed by the alias. `other_server` handling in `Client::start` (L469–490) then works unchanged, but check `check_port`. `PUBLIC_SERVER` ("public", L178) already maps to `RENDEZVOUS_SERVERS[0]` + `RS_PUB_KEY`. Also check L2995 (`other-server-key` fallback) and L3706–3711 (it saves `other-server-key` per peer). For aliases, prefer always resolving the key from the slot, so a key change applies to old peers.
5. **Readiness probe.** New FFI in `flutter_ffi.rs`: `main_triviewer_probe(slot: String) -> String`. It returns `ready | unreachable | key_mismatch | not_configured` (non-Sync, so FRB runs it off the UI thread; use a small tokio runtime). Steps: `connect_tcp(check_port(host, RENDEZVOUS_PORT), timeout)`, then `secure_tcp_required(&mut conn, key)` (`common.rs` L2397). **Verify** how `key_exchange` reports a wrong key (an error vs `Ok(false)`) and map that to `key_mismatch`. Note that under WebSocket `secure_tcp_required` returns Ok without an exchange, so report `ready` with a "(ws)" note. For `public`, use `RENDEZVOUS_SERVERS[0]` + `RS_PUB_KEY`.
6. **Online status per server.** `query_onlines` (`flutter_ffi.rs` L2378) → `flutter::async_tasks::query_onlines` → `Client::query_online_states` (`client.rs` L5352). `create_online_stream()` (L5372) only uses the default server. Group IDs by suffix, strip the suffix, query each slot's host at port−1 (21115), and map results back to the suffixed IDs.
7. Run `cargo check`, push, get a green CI build.

### Phase 3 – Main window
- `flutter/lib/models/peer_tab_model.dart`: `PeerTabIndex` (L13), `maxTabCount = 5` (L25), `tabNames` (L26), `isEnabled` (L40). Visibility and order are persisted as fixed-length JSON lists (`kOptionPeerTabVisible` L73, `kOptionPeerTabOrder` L89, `kOptionPeerTabIndex` L113). New tab set: `srv1, srv2, pub, fav` (4). Drop `lan, ab, group`. Bump or reset the persisted options so old lengths don't break parsing.
- `flutter/lib/common/widgets/peers_view.dart`: `BasePeersView` (L413) takes an optional `PeerFilter` (L21). Make three `RecentPeersView` variants with a filter on the ID suffix (`endsWith('@srv1')`, etc.), backed by `gFFI.recentPeersModel` (loaded by `bind.mainLoadRecentPeers`, `flutter_ffi.rs` L1510). Keep `FavoritePeersView` (L473). Remove `DiscoveredPeersView` (L493), `AddressBookPeersView` (L514) and `MyGroupPeerView` (L557) from use.
- `flutter/lib/common/widgets/peer_tab_page.dart` (≈1.1k lines): tab bar rendering, per-tab status dot + count. Status comes from a small model polling `mainTriviewerProbe` for each slot (every 60 s, and on settings change).
- `flutter/lib/desktop/pages/connection_page.dart`: `onConnect` (L330) and `connect(context, id, …)` (L336/L351) append `@srvN` from the selected tab. Add the "via" chip, which becomes a dropdown on Favorites. Replace the old single-server status (`svcStatus` / `mainGetConnectStatus`, L84–181) with the three-server status strip.
- `flutter/lib/desktop/pages/desktop_home_page.dart`: with outgoing-only, `buildLeftPane` (L78) already hides the ID/password boards (L93–94). Remove or collapse the left pane entirely.
- Display IDs without the suffix: peer cards (`peer_card.dart`), tab and window titles (`remote_tab_page.dart` and friends). Grep for `peer.id` / `id` display sites.
- Favorites: card tag S1/S2/Public from the suffix.

### Phase 4 – Settings, theme, languages
- `desktop_setting_page.dart`: `SettingsTabKey` (L54) and `tabKeys` (L66–83). Remaining: general, network, display, about. With the Phase 2 hard settings, Safety, Account and Printer should already be gone; remove them from the enum if they're left over.
- `_Network` (L1809): replace the `'ID/Relay Server'` tile (L1939, `showServerSettings`) with two inline cards (ID server + Key + indicator + Test/Apply) and a read-only Public row. Validate the host with `bind.mainTestIfValidServer` (`flutter_ffi.rs` L1132). Save to LocalConfig keys (Phase 2.3). Drop the relay and API server fields, and drop the import/export server config widgets (`setting_widgets.dart` L181).
- `_General` (L399): remove the Language card (L420) and the Theme card (L477), plus any hosting, service or discovery items left over.
- Theme: `MyTheme.getThemeModePreference` / `currentThemeMode` (`common.dart` L579/L599) always return `ThemeMode.dark`.
- Languages: `supportedLocales` (`common.dart` L647) → English only. In `src/lang.rs`, keep `en` (and the `template` file if needed) in `mod` declarations, `LANGS` (L58) and the `translate_locale` match (L205+). Delete the other `src/lang/*.rs` with the shell. Force locale `en`.

### Phase 5 – Build, test, polish
- Green CI. The owner tests per SPEC §7 and sends one batched report per round. Fix, and repeat.
- Optional: rename the exe to `TriViewer.exe`, set an icon, set the About text.

## Key facts and decisions (don't re-research)
- Upstream still has multi-server *hosting* code (`RendezvousMediator::start_all`, L315), but comments mark it as no longer supported. It's irrelevant here, because the viewer doesn't register.
- `id@host?key=…` and `id@public` already carry server + key through the handshake, peer identity check (`secure_connection`, `client.rs` L1655) and relay (`request_relay`/`create_relay`, L1790/L1855). That's the backbone of the multi-server viewer.
- The viewer never reads the `relay-server` option. The relay comes from the ID server's punch-hole response or from the remote PC. That's why the relay field was dropped.
- LAN discovery is UDP broadcast and doesn't belong to any server (`src/lan.rs`). Dropped by the owner.
- Desktop UI options normally sync through IPC to the `--server` process (`ui_interface.rs` `get_option` L173, `try_set_options` L429). Our slot settings use LocalConfig to stay out of that.
- In outgoing-only mode, `core_main` L230 still starts `start_server(false, …)`, an in-process IPC for config sync. That's fine; the mediator idles.
- Upstream CI env pins: Rust 1.75 for Windows Flutter builds, LLVM 15.0.6, Flutter 3.22.3 for x64 bridge generation (see `flutter-build.yml` header and `bridge.yml`).
- GitHub Actions minutes are free for public repos on standard runners. The fork is public; never commit secrets.

## Risks / unknowns to check
- How `key_exchange` reports a wrong key (Phase 2.5).
- Whether `flutter analyze` / `cargo check` can run in the sandbox (Phase 1). If not, every compile check costs a CI run (~40–60 min); batch your changes.
- Persisted peer-tab options from upstream format (Phase 3). Reset them on first run.
- Remote windows read slot config in their own Flutter engine. LocalConfig is file-backed, so it should be visible to them, but verify a settings change applies without a restart.

## Budget
Estimate for Phases 1–5: ~20–40M input tokens (mostly cached re-reads) and ~150–250k output tokens. Use a lighter model for Phase 4's mechanical parts (languages, theme, tab trimming).

## Phase 2 notes (what was built)
- `src/common.rs`: `load_custom_client()` and `read_custom_client()` now call `triviewer_apply()` last, so it covers every entry point (core_main, flutter_ffi init, service). It sets `APP_NAME="TriViewer"`, hard settings `conn-type=outgoing`, `disable-account=Y`, `disable-ab=Y`, `disable-installation=Y`, and builtin `hide-remote-printer-settings`, `hide-security-settings`, `hide-stop-service`, `hide-help-cards` = `Y`. `hide-server-settings` is **not** set: Phase 4 replaces that tile itself.
- In 1.5.5 the option key constants live in **`libs/base/src/config/keys.rs`** (crate `base`), not in hbb_common.
- `APP_NAME != "RustDesk"` makes `is_custom_client()` true. Side effects: update checks and the updater are off (wanted). URI scheme becomes `triviewer://`. Config dir, logs and IPC pipe (`\\.\pipe\TriViewer\query…`) all derive from `APP_NAME`.
- `flutter/windows/runner/main.cpp` fallback name and `Runner.rc` FileDescription/ProductName → TriViewer. Exe is still `rustdesk.exe`.
- New `src/triviewer.rs`: LocalConfig keys `triviewer-srv1-host`, `triviewer-srv1-key`, `triviewer-srv2-host`, `triviewer-srv2-key` (trimmed on read). `resolve(slot)`, `slot_of_id(id)`, `online_target(id)`, `probe(slot)`, `probe_blocking(slot)`. A slot counts as configured when its host is non-empty.
- `client.rs` `LoginConfigHandler::initialize`: `@srv1`/`@srv2` resolve to the slot's host+key every time (so key changes apply to old peers); the stored ID stays `<id>@srvN`. Slot peers never save or read `other-server-key`. `Client::start` bails with "Server N is not configured. Set its ID server in Settings > Network." when the slot has no host.
- Probe mapping (revised in Phase 5, see Log): TCP connect fails → `unreachable`. Then the probe waits up to 3 s for the server's opening KeyExchange and checks its signature with the slot key itself (it does not complete the exchange): signature OK → `ready`; bad signature or malformed key → `key_mismatch`; no message in 3 s, or a non-KeyExchange message → `ready_unverified` (many hbbs never start an exchange; upstream's connect path tolerates that too, see `client.rs` around `secure_tcp_required`); connection closed → `unreachable`. Under WebSocket a connect gives `ready_unverified`. Flutter shows `ready_unverified` green as "Ready (key not checked)".
- FFI: `main_triviewer_probe(slot: String) -> String` (non-Sync, so FRB runs it on a worker thread). Dart: `bind.mainTriviewerProbe(slot: 'srv1')` once the bridge is regenerated (CI does it).
- `peer_online::query_online_states` groups IDs by `online_target`, strips the suffix, asks each server at port−1 in parallel, and maps answers back to the full IDs. IDs of an unconfigured slot report offline. IDs without a suffix still use the default server.
- Verification: `src/triviewer.rs` and the `peer_online` module were type-checked locally in a scratch crate against the real hbb_common with stubs (see Local checks). Everything else compiled in CI run 48405877089.

## Phase 3 notes (what was built)
- `PeerTabIndex` is now `srv1, srv2, pub, fav, lan, ab, group` (`maxTabCount = 7`). `lan/ab/group` stay only so upstream code naming them compiles; `isEnabled` is false for them. Helpers `peerTabSlot(index)` and `isServerPeerTab(index)` in `peer_tab_model.dart`. Upstream's persisted 5-long visible/order lists fail the length checks and are ignored, so no option bump was needed.
- `RecentPeersView(tab: …)` filters `gFFI.recentPeersModel` by `tvSlotOfId(peer.id) == peerTabSlot(tab)`. `RecentPeerCard` takes `tab` (default `srv1`). Peers without a slot suffix appear in no tab.
- New `flutter/lib/models/triviewer_model.dart`: slot constants and labels, `tvSlotOfId`, `tvDisplayId`, `tvSlotHost`, Favorites "via" option (`triviewer-fav-via` in LocalConfig), `TriviewerStatus` (RxMap of probe results; `start()` polls every 60 s, `refresh([slot])`), `TvStatusDot`, `TvStatusStrip`. Phase 4's Network cards should call `TriviewerStatus.refresh(slot)` after Apply/Test.
- `peer_tab_page.dart`: three `RecentPeersView` entries + Favorites; `initState` loads recent and favorite peers and starts the status polling. Tab label = dot (or star) + name + count; tooltip = label · host · state. Multi-select delete and "add to favorites" use the enum instead of raw indices.
- `connection_page.dart`: Connect appends `@<slot>` unless the ID already contains `@`. The slot is the picked autocomplete peer's or the last remote ID's (until the text is edited or the tab changes), else the current server tab's, else (Favorites) `tvFavVia()`. A "via Server N · host" chip sits under the ID box; on Favorites it is a dropdown. Bottom: `TvStatusStrip` replaces the single-server `OnlineStatusWidget` in outgoing-only mode; click an entry to re-probe.
- `desktop_home_page.dart`: no left pane in outgoing-only mode (Settings is the title-bar button).
- Suffix-free display: `formatID()` strips `@srv1|@srv2|@public` (`stripTvSlot()` in `id_formatter.dart`), and `getDesktopTabLabel()` uses `stripTvSlot`, which covers remote/file/terminal tab labels and window titles. Not yet covered: dialogs and toolbars that print the raw `id` (Phase 5 polish).
- Not handled: the mobile pages (unused), the tab visibility/reorder menu (still works over the 4 enabled tabs).

## Phase 4 notes (what was built)
- Settings tabs: Safety, Account and Printer were already filtered out by the Phase 2 hard/builtin settings, so `SettingsTabKey` was left as is.
- New `flutter/lib/desktop/widgets/triviewer_server_cards.dart` (`TvServerCards`): Server 1 / Server 2 cards (ID server, Key, status, detail line with "checked N s ago", Test, Apply) and a read-only Public row. Apply validates a non-empty host with `mainTestIfValidServer`, saves `triviewer-srvN-host/key` via `mainSetLocalOption`, then probes. Test probes the **saved** values (the detail line says "Not applied yet." while the fields differ). An empty host clears the slot (→ Not configured). Opening the page probes all slots.
- `_Network` shows `TvServerCards` in outgoing-only mode instead of the ID/Relay Server tile. Proxy, WebSocket and (non-public default server only) TLS fallback rows stay upstream. The relay/API fields and import/export widgets are simply unreachable now (they lived in the dialog).
- `_General`: Theme and Language cards removed from the list (their methods remain, unused). Hosting items there were already hidden by upstream in outgoing-only mode.
- Theme: `MyTheme.getThemeModePreference()` returns `ThemeMode.dark`, so `currentThemeMode()` and every window are dark.
- Languages: Flutter `supportedLocales` = `[en_US]`. `src/lang.rs` keeps `mod en`, `LANGS = [("en","English")]`, and `translate_locale` always uses `en::T`. The other `src/lang/*.rs` were deleted (`template.rs` and `README.md` kept). Four `lang.rs` tests that iterated other tables were removed. `res/lang.py` (upstream translation tool) is unused.

## Local checks (sandbox findings, Phase 1)
- **hbb_common**: `cargo +1.75 check` works when the crate is copied out of the workspace with the root `Cargo.lock` (≈1 min): `cp -r libs/hbb_common $SCRATCH/ && cp Cargo.lock $SCRATCH/hbb_common/ && cd $SCRATCH/hbb_common && cargo +1.75 check`. Inside the workspace `cargo check -p hbb_common` fails because resolving the workspace fetches rust-webm's `libwebm` submodule from `chromium.googlesource.com`, which the sandbox proxy blocks (403). Rewriting that URL to a mirror was refused by the session's permission policy, so don't retry it.
- **Main crate (`src/`)**: no local `cargo check` (same blocked host; also needs vcpkg libs). Rust changes in `src/` are verified only by CI, so batch them.
- **Flutter**: works. `git clone --depth 1 -b 3.24.5 https://github.com/flutter/flutter.git ~/flutter-sdk`, then in `flutter/`: `flutter pub get --enforce-lockfile && flutter analyze --no-fatal-infos --no-fatal-warnings` (≈35 s). Baseline on unmodified 1.5.5: 36 errors, all from the missing `generated_bridge.dart` (CI generates it). Compare error counts against that baseline, or drop the CI `bridge-artifact` into the tree to get a clean analyze. `pub get` touches `pubspec.lock`; revert it before committing.
- **Scratch type-check of our Rust modules** (works, seconds): a crate in the scratchpad with `hbb_common = { path = <copy of libs/hbb_common> }`, an empty `[workspace]`, the root `Cargo.lock`, a stub `mod common` (`check_port`, `secure_tcp_required`) and `#[path = ".../src/triviewer.rs"] mod triviewer;`. The same trick checked the `peer_online` module (extracted from client.rs, with stubs for `get_rendezvous_server` and `get_next_nonkeyexchange_msg`).
- `gh` in the sandbox had no valid token, and the GitHub MCP tools have no Actions endpoints. To read CI results, use the public API (`curl https://api.github.com/repos/<owner>/<repo>/actions/runs?branch=triviewer`) or ask the owner.

## Log
- 2026-12-09 – Scoping session. Spec agreed. Code references verified on 1.5.5. Mockup made: main window with 4 tabs; Settings › Network with 2 server cards + Public row. Its layout is reproduced in SPEC.md §3–4.
- 2026-12-09 – Phase 1. Branch `triviewer` created from `master` (1.5.5 + docs; submodule `hbb_common` at 4aa4ed2). Added `triviewer-windows.yml`: inline bridge job (Flutter 3.22.3 only; skips upstream's 3.44 bridge), TopMostWindow x64 via the upstream reusable workflow, Windows x64 build with vcpkg binary cache always on, uploads `triviewer-unsigned-windows-x86_64` (build dir) and `triviewer-portable-windows-x86_64` (self-extracting exe). No signing/MSI/SBOM/release. Upstream workflows untouched; push-triggered ones only fire on `master`, but the owner should still disable the scheduled ones (`flutter-nightly.yml`, `update-webpki-roots.yml`) in the Actions tab. Local check findings above. CI run 48378010228: all 3 jobs green, 54 min.
- 2026-12-09 – Phase 2. Viewer mode, TriViewer identity, slot aliases, probe FFI and per-server online query (details in "Phase 2 notes"). CI green (28 min). Owner added an active ruleset on the default branch (`master`); CLAUDE.md now forbids pushing `master` or tags, and the session clone had a pre-push hook for that.
- 2026-12-10 – Phase 3. Main window: Server 1 / Server 2 / Public / Favorites tabs with status dots and counts, via chip (dropdown on Favorites), bottom status strip, no left pane, suffix-free IDs. `flutter analyze` showed no new issues against the 36-error baseline; CI green (24 min).
- 2026-12-10 – Phase 4. Settings › Network server cards (Test/Apply, readiness, Public row), Theme/Language cards removed, dark theme forced, English only (other `src/lang/*.rs` deleted). `flutter analyze` no new issues; CI green (24 min). Phases 1–4 complete; ready for owner testing.
- 2026-12-10 – Phase 5, first owner report: a valid Server 1 showed "Not ready: unreachable" while stock RustDesk worked. Cause: the probe used `secure_tcp_required`, which waits up to READ_TIMEOUT (18 s) for a server-initiated KeyExchange, longer than the probe's 10 s budget, and this hbbs never sends one. Fix: own 3 s read of the first message plus signature check; new state `ready_unverified`.
- 2026-12-10 – Phase 5, second report: after the probe fix Server 1 shows "Ready (key not checked)"; of three known PCs on Server 1, two failed to connect, one connected. Suspected cause (not yet confirmed by logs): `common.rs` `get_local_option` defaults `enable-udp-punch`, `enable-ipv6-punch`, `enable-webrtc` to on when the *default* ID server is public, which in TriViewer (no default server) is always. Through a custom hbbs that means a WebRTC offer that first waits up to 18 s for a key exchange, plus UDP punching the OSS server doesn't support. Stock RustDesk with a custom server has all three off. Change: default them to "N" whenever unset (user can still enable them in Settings > General). Waiting for the owner's retest and error messages.
- 2026-12-10 – CI run 48531692853 failed in "Replace engine…" (transient download; the file's SHA-256 still matched). Added a 3-attempt retry to that step (4c217e8). Run 48532484571 green (32 min) with the punch/WebRTC default change; handed to the owner for retest.
- 2026-12-10 – Phase 5 features. Move between Server 1 and 2 (rename of the peer file, keeps mtime/history order, overwrites, favorites follow) and Import from stock RustDesk (lists the sibling `RustDesk\config\peers` folder with checkboxes; copies files keeping mtime; ids like `123@host?key=` become `123@<slot>`; stock favorites from `RustDesk_local.toml` become favorites; existing entries replaced). Saved passwords carry over because both apps encrypt with the same machine-id key. Tested on Linux in the scratch crate (list/import/move); `flutter analyze` at the 36-error baseline. Commit 77d2017, CI run 48550075000 green.
