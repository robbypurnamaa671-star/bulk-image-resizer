# Bulk Image Resizer & Optimizer

Offline Windows desktop app that resizes and optimizes thousands of images and
bundles them into a ZIP, keeping the original file names. No accounts, no cloud,
no network requests.

## Install

| File | Use |
|---|---|
| `BulkImageResizer-1.0.0-setup-x64.exe` | Per-user installer (no admin rights needed). |
| `BulkImageResizer-1.0.0-setup-x64-offline.exe` | Same installer with the WebView2 runtime inside (about 290 MB). For PCs without internet. |
| `BulkImageResizer-1.0.0-portable-x64.zip` | Unzip anywhere and run `bulk-image-resizer.exe`. Keep `WebView2Loader.dll` next to it. |

Requirements: 64-bit Windows 10 or 11 with the Microsoft Edge **WebView2
runtime**. It ships with Windows 11 and current Windows 10. If it is missing, the
small installer downloads it; the offline installer includes it.

The binaries are **not code-signed**, so SmartScreen shows "Windows protected
your PC". Choose *More info* then *Run anyway*, or sign them with your own
certificate.

## Use

1. Drop files or folders on the window, or use **Add images** / **Add folder**.
   Turn on *Include subfolders* first to scan recursively.
2. Choose size, mode and quality under **Resize Settings**.
3. **Process images**. Pause, resume, cancel or retry from **Processing Queue**.
4. **Export ZIP**, all processed images or the ones selected in the library.

### Resize modes

| Mode | Result |
|---|---|
| Fit inside | Fits the box, aspect kept. Leave a side empty to size by the other. |
| Exact dimensions | Exactly W × H, image centred and padded. |
| Fill and crop | Exactly W × H, overflow cropped from the centre. |
| Percentage | Scales by 1–400 % (slider). |
| Stretch | Exactly W × H, distorted. Only used when you pick it. |
| Keep size | Optimize or convert only. |

Small images are not enlarged unless *Allow enlarging* is on. With it off, *Fit*
and *Fill* can produce output smaller than the box; *Exact* pads.

## Guarantees about your files

* Source images are only ever read.
* File names are kept. When two inputs have the same name, the later one goes in
  a `duplicate-2/`, `duplicate-3/`, … folder inside the ZIP with its name intact.
  Names are compared without regard to case, as Windows does.
* Converting to another format changes only the extension.
* Exports never overwrite: an existing `name.zip` leads to `name (2).zip`.
* ZIP files are written to a temporary file, verified (CRC of every entry), then
  renamed into place.

## Image handling and limits

* Input: JPG/JPEG, PNG, WEBP, BMP, TIFF. Lanczos3 resampling.
* EXIF orientation is applied to the pixels and the tag reset.
* EXIF is kept for JPEG, PNG and WEBP output; ICC profiles for JPEG, PNG, WEBP
  and TIFF. **XMP and IPTC are not carried over** when an image is re-encoded.
* EXIF includes GPS data. Turn off *Keep EXIF metadata* before publishing photos.
* CMYK images are converted to RGB without color management (flagged per file).
* Animated PNG/WEBP and multi-page TIFF are skipped rather than flattened.
* Images over 250 megapixels are skipped.
* "Unnecessary recompression" is avoided when size and format would not change:
  the file is copied (PNG is still optimized losslessly).

## Where data lives

* Library, results, settings, history: `%LOCALAPPDATA%\com.bulkimageresizer.desktop`
* Processed files awaiting export and thumbnails: the `staging` and `thumbs`
  folders there. *Clear library* removes them. Allow free disk space for the
  processed images plus the ZIP.
* The portable build uses the same folder; it does not store data beside the exe.

If the app or the PC stops mid-batch, the queue offers **Resume batch** on the
next start and keeps what was finished.

See [docs/BUILD.md](docs/BUILD.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
