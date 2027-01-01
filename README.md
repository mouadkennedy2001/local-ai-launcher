# Aster Agent

A GNOME/Libadwaita-inspired AI chat agent with an adaptive dark/light interface,
bilingual Arabic/English localization, a strict **4096-token context budget**, and
approval-gated workspace file tools.

The repository contains two deliverables:

1. **`index.html`** — a self-contained, cloud-first web UI (single file) with
   streaming chat, multi-session history, code copy buttons, OpenAI-compatible
   cloud API / Ollama / custom LAN endpoints, and RTL/LTR auto-switching.
2. **`crates/aster-desktop` + `ui/`** — a standalone Rust desktop application
   built on **Tauri 2 + GTK/WebKitGTK**, with SQLite history, offline bundled
   fonts, and an agentic file sandbox. All network and filesystem I/O lives in
   Rust; the WebView is presentation-only under a strict CSP.

Repository: <https://github.com/aster-ai/aster-agent> · License: MIT

---

## Features

### Web UI (`index.html`)

- Open `index.html` directly in a browser or serve it statically; no build step.
- Cloud-first provider selector: **Cloud API** (OpenAI-compatible SSE),
  **Ollama** (NDJSON), and **Custom / LAN** (any OpenAI-compatible base URL).
- API key field with show/hide toggle and session-only or remember-in-browser mode.
- Model discovery (`/models` or `/api/tags`) with editable model field.
- Streaming responses with deterministic client-side history compaction to stay
  within the 4096-token budget (3072 tokens for prompt + history, 1024 reserved
  for output).
- Multi-session history in `localStorage`, syntax-friendly code blocks with copy
  buttons, automatic RTL/LTR switching, system/dark/light theme, crisp inline
  SVG icons only (no emojis), IBM Plex Sans Arabic / Inter / JetBrains Mono.

### Desktop app (`aster-agent`)

- **Offline-capable Rust core** (`crates/aster-core`) with bundled SQLite
  (`rusqlite`), no external database service.
- **Strict 4096-token budget**: `tokenizer.rs`, `budget.rs`, and `context.rs`
  perform deterministic oldest-first pruning (stale tool results first), rolling
  summarization, and an `assert_turn_budget` hard gate immediately before every
  model/agent turn. Token estimates are computed before every turn.
- **Workspace-scoped file tools**: `inspect`, `read`, `write`, `search`,
  `analyze`. Every path is canonicalized and checked for symlink escape against
  the configured workspace root (`sandbox.rs`).
- **Approval-gated writes**: a write produces a unified diff (`diff.rs`) with a
  low/medium/high risk indicator. A one-time, non-replayable approval token must
  be approved in the UI before the atomic write runs; rejection is recorded in
  history.
- **Bilingual by design**: Arabic/English system prompt and notices (`i18n.rs`),
  RTL/LTR layout switching, and locally bundled woff2 fonts so the UI renders
  with zero network access.
- **Streaming**: Rust emits `chat-delta` events (`{ session_id, delta }`) while
  the model responds; the frontend never opens a network connection.

---

## Repository layout

```text
index.html                         # Standalone cloud-first web UI
Cargo.toml / Cargo.lock            # Rust workspace & lockfile
crates/
  aster-core/                      # Tokenizer, budget, SQLite, sandbox, tools, engine
    src/{lib,tokenizer,budget,context,db,diff,i18n,provider,sandbox,tools,engine}.rs
  aster-desktop/                   # Tauri 2 shell (16 commands, chat-delta events)
    src/{main,lib}.rs
    build.rs
    tauri.conf.json
    capabilities/default.json
    icons/                         # PNG + ICO + SVG application icons
ui/                                # Desktop frontend (no bundler required)
  index.html, styles.css, app.js
  fonts/                           # Bundled offline woff2 subsets
scripts/
  fetch-fonts.mjs                  # Download & normalize Google Fonts subsets
  generate-icons.ps1               # Generate PNG/ICO/SVG icons on Windows
  checksums.ps1 / checksums.sh     # SHA256SUMS.txt for release artifacts
packaging/
  windows/nsis/installer.nsi       # Optional standalone NSIS installer script
  linux/                           # .desktop, AppStream metainfo, AppImage notes
.github/workflows/
  ci.yml                           # fmt, clippy, test, frontend check
  release.yml                      # Windows NSIS + Linux AppImage + GitHub Release
LICENSE                            # MIT
```

---

## Development

Prerequisites: Rust stable (>= 1.82), Node.js >= 18 (only for the offline font
fetcher), and the [Tauri 2 system prerequisites](https://v2.tauri.app/start/prerequisites/)
(WebView2 on Windows; `webkit2gtk-4.1`, `gtk3`, `libsoup-3.0` on Linux).

```bash
# 1. Bundle offline fonts into ui/fonts/ (once; requires network)
node scripts/fetch-fonts.mjs

# 2. Run core tests and check the desktop shell
cargo test --workspace
cargo check -p aster-agent

# 3. Run the desktop application in development mode
cargo tauri dev
```

Local data locations:

- Windows: `%LOCALAPPDATA%\aster-agent\history.sqlite`
- Linux: `$XDG_DATA_HOME/aster-agent/history.sqlite` (default `~/.local/share/aster-agent`)

The workspace root defaults to the current working directory on first launch and
can be changed in **Settings → Workspace** using the native folder picker.

---

## Packaging & releases

### Windows (NSIS)

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\generate-icons.ps1
cargo tauri build --bundles nsis
```

The installer is written to `target/release/bundle/nsis/`. It supports English
and Arabic language selection and a per-user install mode. An optional
standalone NSIS script is available at `packaging/windows/nsis/installer.nsi`.

### Linux (AppImage)

```bash
cargo tauri build --bundles appimage
```

See `packaging/linux/README.md` for host WebKitGTK/GTK dependencies, FUSE tips,
and desktop integration files.

### Publishing a GitHub Release

1. Verify `ci.yml` passes on `main`.
2. Create and push a version tag: `git tag v0.1.0 && git push origin v0.1.0`.
3. `.github/workflows/release.yml` builds the Windows NSIS installer and Linux
   AppImage in parallel, generates `SHA256SUMS-windows.txt` and
   `SHA256SUMS-linux.txt`, merges a complete `SHA256SUMS.txt`, and attaches all
   artifacts to the GitHub Release with generated release notes.

To generate checksums locally:

```bash
bash scripts/checksums.sh dist
# or
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\checksums.ps1 -DistDir dist
```

---

## Security notes

- The desktop WebView CSP allows only `'self'` resources; external `connect-src`
  is blocked by design. All provider HTTP traffic originates in Rust
  (`crates/aster-core/src/provider.rs`).
- File tools cannot escape the workspace root; symlink targets are resolved and
  rejected if outside it. File size is capped at 2 MiB per read.
- Write approvals are single-use tokens; approving or rejecting consumes the
  token and appends the tool outcome to SQLite history.
- API keys are stored in local SQLite settings (`endpoint` key) for the desktop
  app, and only in browser storage when explicitly opted in for `index.html`.
  Never commit keys or `.sqlite` databases (covered by `.gitignore`).

## License

MIT — see [LICENSE](LICENSE).
"# local-ai-launcher" 
