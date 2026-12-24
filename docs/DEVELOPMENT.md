# Development

You need Windows 10 or 11, Node 24, pnpm and Rust 1.90 or newer with the MSVC tools.

```powershell
pnpm install
pnpm tauri dev
```

## Checks

| Command | What it does |
|---|---|
| `pnpm lint`, `pnpm typecheck`, `pnpm test` | Biome, TypeScript, Vitest |
| `pnpm headers` | Every source file names its licence |
| `cargo clippy --all-targets -- -D warnings` in `src-tauri` | Rust lints |
| `cargo test --lib` in `src-tauri` | Rust tests. On Linux and macOS this covers the shared core |
| `cargo build` in `src-tauri`, then `pnpm e2e` | Drives the real app. Windows only. Needs `ffmpeg` and `ffprobe` on PATH to check files |
| `pnpm shots` | Photographs every screen into `.fixtures/shots` |
| `pnpm notices` | Collects the licences of all parts into `THIRD-PARTY.txt` and stops at one that does not fit AGPL-3.0. Run it on Windows after changing dependencies |
| `pnpm advisories` | Asks osv.dev about known problems in the crates. Sends crate names and versions only |
| `node e2e/perf.mjs` | Measures the release build, see [Performance](PERFORMANCE.md) |
| `cargo run --example proof` in `src-tauri` | Measures the timing of the recorder |
| `pnpm tauri build` | The installer, in `src-tauri/target/release/bundle/nsis` |

Ports: Vite 1431, debugging 9331.

## Tests never touch real data

Debug builds accept `LUMOTAKE_TEST_RIG=1`. It swaps in a generated window, sound, camera and pointer, and hides every other window and screen from the app. `LUMOTAKE_DATA_DIR` moves all data to a test folder. Release builds ignore the first one.

Use only invented data in tests and pictures.

## Notes

- Commands are typed by hand in `src/lib/ipc.ts` and `src/lib/types.ts`.
- `src-tauri/app.manifest` replaces Tauri's own, so that Windows allows the see-through child window that brings up snap layouts.
- The update check in `commands/system.rs` is off. It needs an address and a signing key.

## Files from elsewhere

| File | Source | Licence |
|---|---|---|
| `src-tauri/assets/hanken-grotesk/HankenGrotesk-SemiBold.ttf` | [marcologous/hanken-grotesk](https://github.com/marcologous/hanken-grotesk), commit `eff37d1`. SHA-256 `19ef1bdde3563a72e3a8387461f9e3eff33e6ae1ab3576e904db82fd99cf4f4a` | SIL OFL 1.1, beside it |
| `tools/texts/webview2-loader.txt` | [Microsoft.Web.WebView2](https://www.nuget.org/packages/Microsoft.Web.WebView2) | The licence text itself |
