# TriViewer (RustDesk fork)

A personal, **viewer-only** RustDesk client for Windows. It connects out
through three ID servers: two private ones (host + key each) and the public
RustDesk server. It never hosts or accepts incoming connections. It is not
distributed; it is for the repo owner's use only.

- Base: upstream tag `1.5.5` (commit c8fcee5, hbb_common 4aa4ed2). Work on branch `triviewer`.
- **Never push to `master` or push tags** (tags trigger upstream release workflows). Push only `triviewer`. In a new clone, add a `pre-push` hook that refuses `refs/heads/master` and `refs/tags/*`.
- Full spec: `docs/triviewer/SPEC.md`. Status, phase plan, code map and build notes: `docs/triviewer/HANDOFF.md`.
- Read HANDOFF.md at the start of every session. At the end of a session, update its **Status** and **Log** sections.

## Working rules (token budget matters)
- Work one phase per session. Do not read whole large files: `client.rs` is about 6k lines and `desktop_setting_page.dart` about 3.5k lines. Grep, then read only the ranges you need. HANDOFF.md has line references.
- Prefer upstream's built-in switches (hard settings, buildin options) over deleting code. Do bulk deletions (language files) with the shell, not editor edits.
- Before pushing, run `cargo check` and/or `flutter analyze` locally where it works. CI (Windows x64 only) is slow, so push only when a phase compiles.
- When CI fails, read only the failing step's log: `gh run view <id> --log-failed | tail -200`.
- Commit messages use the prefix `triviewer: …`. Never commit server addresses or keys; they live in the app's settings.
- Do not touch upstream CI workflows except to disable them. Our build lives in `.github/workflows/triviewer-windows.yml`.
