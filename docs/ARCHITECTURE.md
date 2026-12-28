# Architecture

```
React + TypeScript UI (src/)
        │  Tauri commands ▼   ▲ batched events
src-tauri/src      commands, state, settings, history
        │
src-tauri/core     platform-independent library (all file work, unit tested)
```

## Core modules

| Module | Role |
|---|---|
| `scan` | Folder walk and header-only inspection. |
| `geometry` | Pure sizing math. |
| `pipeline` | Decode → orient → resample → pad → encode → atomic write. |
| `metadata` | EXIF/ICC handling, truncation and multi-page checks, WebP container. |
| `engine` | Worker threads, pause/resume/cancel, retries, memory budget, panic isolation. |
| `names` | Output names and collision folders. |
| `export` | ZIP writing and verification, CSV. |
| `session` | Library snapshot plus append-only result journal for crash recovery. |
| `thumbs` | Cached thumbnails, decoded on demand. |

## Commands

`get_state`, `take_launch_paths`, `add_paths`, `remove_items`, `clear_library`,
`save_settings`, `preview_size`, `get_thumbnail`, `start_processing`,
`set_paused`, `cancel_processing`, `dismiss_interrupted`, `export_zip`,
`clear_history`, `reveal`. TypeScript shapes are in `src/lib/types.ts`.

Events: `batch` (results, run status, active ids; every 150 ms),
`import-progress`, `export-progress`, `open-paths`.

## Data flow

Originals are read one per worker. Each result goes to `staging/<id>.out`, never
next to the source. Export streams those files into the ZIP under their original
names. The UI holds only metadata, lists are virtualized, and thumbnails are
requested for visible rows.

## Dependency choices and risks

* **Rust codecs instead of libvips** (`image`, `fast_image_resize`,
  `jpeg-encoder`, `libwebp`, `oxipng`): no DLL bundle to ship and a small
  binary. Trade-off: images are decoded whole, so memory is bounded by the
  budget scheduler rather than by streaming.
* **WebView2** must exist on the target PC.
* **GNU cross-build** is less common than MSVC for Tauri; build releases on
  Windows when possible.
* Images already compressed are *stored* in the ZIP, not deflated.
