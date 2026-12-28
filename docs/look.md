# Look

About `crates/kotoba-app/src/look.rs`, `fonts.rs`, `assets.rs`, `widgets.rs`, `assets/`, `themes/kotoba.json`, and the app icon.

## Rules

- A button is `widgets::choice_pill` (or `widgets::small_pill` in a row, `widgets::drop_pill` for one that drops a list): a pill with an icon before its word. The toolkit's `Button` is not used for one. `Press` says how it is drawn: quiet, the danger's for what cannot be taken back, filled with the accent for what the page is for.
- Every key the window shows is drawn by `widgets::key_text`, on caps; a hover's label goes through `widgets::tip`, which does the same.
- Every icon is the studio's (`crates/icons`), asked for as `icons/<name>.svg`; one named in the code that nothing carries draws nothing, and nothing says so, so a test fails on it (`every_named_icon_is_carried`). Two more hold the set's rules: `no_icon_stands_still_among_the_moving` (a button's icon moves as the pointer comes, a choice's as it is chosen) and `a_name_has_one_icon`.
- Call `look::apply`, never `sync_system_appearance`, or a pinned appearance flips with the system.
- Paint the accent into both theme configs before the toolkit gets them (`look::install`), so `Theme::change` keeps it on every switch.
- Write settings through `Config::edit`, which writes a temp file and renames it.
- A clip in gpui is a rectangle: a ground that reaches a rounded card's corner is rounded there itself.
- A color that is not in the theme file or `look.rs` is a mistake.
- The faces the system has are found once, at launch (`fonts::install`), and kept. Listing every installed face takes about a tenth of a second on a Mac with many fonts. A hover draws the window whole, so asked as About drew it held each frame that long, 105 ms against 2, and with it every key and click the event tap sees, on the main thread, in every app.

## The palette

The studio's neutrals (`themes/kotoba.json`): near white with a trace of warmth in the light appearance, the darkest ground the page in the dark one. The file carries the accent too, in the same shades `look.rs` paints, so the file alone says what is drawn.

The accent is green, the leaf's hue (147 in OKLCH) at the studio's lightness for an accent: 0.52 in the light appearance and 0.74 in the dark, its chroma eased to 0.084 as the studio's greens are, since a green at the full chroma is loud. White is drawn on the light shade (5.3 to 1) and the ink on the dark one (7.4 to 1). It is the only accent (`look::GREEN`): a menu bar app's one window has no need of a choice. Tried and dropped: a lighter green, `#519F5C` in both appearances, on which white read at 3.3 to 1.

## Icons

The studio's set, `crates/icons`, the same crate in every product: Kubai's icons, and in its hand the ones it has none of (the standards' `docs/components.md`, The icons). `assets.rs` asks Kotoba's own `assets/` first, then the set, then the toolkit, so what the toolkit draws by itself is of the set too. A button's icon moves once as the pointer comes to the button (`widgets::lively`); one of a few to choose from is filled in and moves as it is chosen. A pill that drops a list has the list's own mark, which dips under the pointer and stands turned over while the list is open (`widgets::drop_pill`). A language wears its flag, a picture of the set.

What is Kotoba's own, in `assets/icons/`: the leaf in the menu bar, and the marks of the models' makers (Qwen's and Cohere's), LobeHub's, with `makers/LOBEHUB-LICENSE`, and the agents' marks (`agents/`, Claude's and OpenAI's), Simple Icons', the same files as Emaki's.

## The app icon

`scripts/icon/icon.html` is the source, drawn on a canvas in the studio's manner: navy lines, an amber stroke and the violet spark, with the leaf's green as the product's own color, on the Alkaline Software cream with a clear green in it (`ground()` on the page: each end of the cream mixed with `THEME`, `#3fac4a`, 34% at the top left and 48% at the bottom right, `#bcdeb6` to `#9cc990`), so the Dock tells the studio's icons apart by their grounds while the drawings stay one hand. The subject is a leaf (葉, the second character of 言葉) that is also a speech bubble: tilted up to the right, its outline built from two arcs, its tail at the lower left a short point whose lower edge curves back into the leaf, and the leaf's tip at the upper right rounded by a small arc. Its veins are six upright sound bars of the first drawing's lengths, the fourth amber. Upright bars land on whole pixels, so 32 px stays crisp; below 24 px across only the three middle bars are drawn, navy, amber, navy. It was picked from three rounds of candidates (`VARIANT` in the page; 15 is the one in use), after a symmetric upright leaf read as too stiff and a 45 degree one with slanted veins as too far from the first drawing.

`scripts/make-icon.sh` renders every size on its own pixels (`render.swift`, a windowless `WKWebView`) into `crates/kotoba-app/assets/icon`: the `.icns` as the full opaque square, since macOS 26 masks every app icon to its own rounded square and shows anything transparent as a gray border; the PNGs, for the window, as the rounded icon with its margin and shadow. The menu bar's template image comes from the same page, the bubble leaf in black with four bars cut out, which the system tints: `assets/icons/menubar.png` at 36 px (18 pt at 2x) and `menubar-1x.png` at 18. Open the page in a browser to see every size on one sheet. Change the drawing, run the script, rebuild, commit the assets.

## The faces

Words are the system's face. The app's name on About is in Optima, else Avenir Next (the Mac's own, never carried), else Belleza, carried under the SIL Open Font License (`fonts.rs`). 言葉 beside it is in Hiragino Mincho, the Mac's own, never carried.
