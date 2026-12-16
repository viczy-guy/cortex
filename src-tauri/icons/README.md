# App icon

The Sticker, without its bandana (#196): dark body, white outline and eyes
in the brand's color, on the brand's color. One icon, whatever mascot the
user picks. Before it: the eyes (#116), and the dot that expands (#101). The
SVGs are the sources; every file here is generated from them.

- `source.svg` — full bleed, for Windows and Linux.
- `source-macos.svg` — the same on Apple's grid (824 of 1024), with eyes a
  shade deeper (`#2dd4bf`): macOS's dark icon style darkens whatever has the
  background's color, and eyes of that color vanished from the Dock.
- `source-small.svg` — the Sticker upright and bigger, without its shadow,
  for `32x32.png` and the 16, 24 and 32 px frames of `icon.ico`.
- `source.png` — `source.svg` rendered at 1024 px, the input of `npx tauri icon`.

To regenerate: render each SVG to a 1024 px PNG, run `npx tauri icon -o
<a scratch folder>` on the full-bleed one (it also writes Android and iOS
sets, which are not kept), take `icon.icns` from a run on the macOS one,
replace `32x32.png` with the small one rendered at 32 px, and put the small
one, rendered at 16, 24 and 32 px, in place of those frames of `icon.ico`
(its frames are PNG files behind a 6-byte header and one 16-byte entry
each). `Square30x30Logo.png` comes from the full-bleed run.

The menu-bar item on macOS is not a file: its two eyes are drawn in
`src-tauri/src/macos.rs`, and they are the Sticker's too.

`lab/` is Ferlo Lab's: `source-macos.svg` in violet, so the two are told
apart (macOS only).
