# Build instructions

## On Windows (recommended for releases)

Needs: [Node.js 20+](https://nodejs.org), [Rust stable](https://rustup.rs), and
Visual Studio Build Tools with *Desktop development with C++*.

```powershell
npm ci
npm run tauri build
```

Output:

* `src-tauri\target\release\bundle\nsis\Bulk Image Resizer_1.0.0_x64-setup.exe`
* `src-tauri\target\release\bulk-image-resizer.exe` (portable)

For an installer that also works on a PC with no WebView2 runtime and no
internet, set `bundle.windows.webviewInstallMode.type` to `offlineInstaller` in
`src-tauri/tauri.conf.json` (adds well over 100 MB).

## Cross-compiling from Linux (how the shipped binaries were made)

```bash
sudo apt install gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 nsis
rustup target add x86_64-pc-windows-gnu
npm ci
npm run tauri build -- --target x86_64-pc-windows-gnu
```

The GNU build needs `WebView2Loader.dll` beside the exe (the installer does this).

## Development

```bash
npm ci
npm run tauri dev
```

## Tests

```bash
npm test
```

`BATCH=10000 npm test` enlarges the batch-engine test. The tests cover every
input format, resize modes, transparency, EXIF orientation and metadata,
corrupted files, file names and collisions, ZIP integrity, CSV escaping, large
batches, pause/cancel, crash recovery and thumbnails.
