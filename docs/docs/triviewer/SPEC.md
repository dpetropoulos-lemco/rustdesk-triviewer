# TriViewer – functional spec

Status: agreed with the owner, 9 Dec 2026. Base: RustDesk 1.5.5.

## 1. Purpose
A Windows desktop client for **viewing and controlling remote PCs only**. It
can reach PCs registered on any of three ID (rendezvous) servers:

| Slot | Name in UI | Config | Peer ID suffix |
|---|---|---|---|
| 1 | Server 1 | ID server host + key (user-entered) | `@srv1` |
| 2 | Server 2 | ID server host + key (user-entered) | `@srv2` |
| 3 | Public | none: rs-ny.rustdesk.com + built-in `RS_PUB_KEY` | `@public` (upstream's built-in alias) |

Not distributed. Personal use by the repo owner (AGPL obligations are not triggered).

## 2. Removed or disabled
- **Hosting entirely**: no Windows service, no incoming connections, no ID/password panel ("Your Desktop"), no Security settings tab. Use upstream's hard setting `conn-type=outgoing`; the hosting code may stay in the binary, unused.
- Main-window tabs: **Address book**, **Accessible devices**, **Discovered** (LAN discovery), and upstream's single **Recent sessions** tab, which the three server tabs replace.
- Settings tabs: **Account** (with login/OIDC), **Printer** (no printer driver install).
- **Relay server** field (the viewer never uses it; the relay is chosen by the remote PC and the ID server).
- **All UI languages except English**; the language picker.
- **Light theme / follow-system**; the theme picker. Dark only.
- Installer/service creation paths (portable or plain install, no service).

## 3. Main window

```
┌ TriViewer ─────────────────────────────────────── [⚙] [–][□][×] ┐
│ Control Remote Desktop                                           │
│ [ Enter Remote ID ............ (via Server 1 · 10.0.0.5) ] [Connect][▾] │
│                                                                  │
│  ● Server 1 (4) │ ● Server 2 (3) │ ● Public (2) │ ★ Favorites (3)   [search][grid|list] │
│ ──────────────────────────────────────────────────────────────── │
│ [peer card] [peer card] [peer card] [peer card]                  │
│                                                                  │
│ ● Server 1 · host · Ready   ● Server 2 · host · Ready   ● Public · Ready │
└──────────────────────────────────────────────────────────────────┘
```

- **Four tabs, in this order: Server 1, Server 2, Public, Favorites.** Each tab label has a status dot (green = ready, orange = not ready, grey = not configured) and a count.
- **Server tabs** list the PCs already connected through that server (that server's recent sessions), with online dots that come from that server, and the usual peer-card menu (connect, file transfer, rename, remove, add to favorites…).
- **Favorites** keeps upstream behaviour. Each favorite remembers its server (its ID carries the suffix), and the card shows a small server tag (S1 / S2 / Public).
- **ID box**: typing an ID and clicking Connect connects through the **selected tab's server**. A chip in the box shows "via <server>". On the Favorites tab the chip is a dropdown (Server 1 / Server 2 / Public), defaulting to the last one used. *(Default decision; the owner may change it.)*
- IDs display **without** the `@srvN` suffix everywhere (cards, window titles, tab titles).
- A status strip at the bottom shows each server's state. The left "Your Desktop" pane is gone.

## 4. Settings
Tabs remaining: **General, Network, Display, About**.

- **General**: upstream contents minus Language, Theme, and anything about hosting/service/installation/LAN discovery.
- **Network** (replaces the ID/Relay Server dialog):

```
ID servers
┌ Server 1 ─────────────────────────────── (● Ready) ┐
│ ID server [10.0.0.5        ]   Key [Xq3N9…kT0=     ] │
│ Reachable, key verified 12 s ago.     [Test] [Apply] │
└──────────────────────────────────────────────────────┘
┌ Server 2 ──────────────────── (● Not ready: key mismatch) ┐
│ ID server [203.0.113.20    ]   Key [b7Lm2…Qe8=     ] │
│ The server answered, but its signature does not match. [Test] [Apply] │
└──────────────────────────────────────────────────────┘
┌ Public server: rs-ny.rustdesk.com, built-in key. Nothing to set. (● Ready) ┐
Socks5/Http(s) Proxy  ›
Use WebSocket         [ ]
```

  - Two independent sets of inputs: **ID server** (host[:port], default port 21116) and **Key**. No relay field and no API server field.
  - Each set has its **own readiness indicator**: *Ready* / *Not ready: unreachable* / *Not ready: key mismatch* / *Not configured*. The check is a TCP connect to the ID server plus a completed secure key exchange using that key, which proves both reachability and the right key. It reruns on Apply, on Test, on window open, and every ~60 s while the app runs.
  - Public: read-only row with its own indicator, no inputs.
  - Proxy and WebSocket settings stay as upstream.
- **Display**, **About**: upstream (About may show "TriViewer" and the base version).

## 5. Behaviour details
- Peer IDs are stored as `<id>@srv1` / `<id>@srv2` / `<id>@public` (upstream already keys per-peer config this way). Changing Server 1's host keeps its history because the suffix is the slot, not the host.
- At connect time, `@srv1` and `@srv2` resolve to the configured host and key. If a slot is not configured, show a clear error instead of trying to connect.
- Online status for each tab is queried **from that tab's server** (port = ID port − 1, i.e. 21115).
- App identity is **TriViewer** (`APP_NAME`), so its config folder and IPC pipe never collide with a stock RustDesk installed on the same PC.
- Dark theme forced; English forced.

## 6. Out of scope
LAN discovery, hosting, address book / groups / accounts, printing, other OSes, auto-update, code signing, upstreaming.

## 7. Acceptance
1. A fresh install on Windows 10/11 creates no service, and the system tray has no hosting options.
2. With valid settings, all three indicators show Ready. A wrong key shows *key mismatch*; a wrong host shows *unreachable*.
3. Connecting by ID from each server tab reaches a PC registered on that server, both direct (P2P) and relayed.
4. Each tab's history and online dots are per server. Favorites work across servers.
5. No language or theme pickers; no Account/Printer/Security tabs; no Address book/Accessible/Discovered tabs.
6. Running next to a stock RustDesk on the same PC: neither affects the other's config.
