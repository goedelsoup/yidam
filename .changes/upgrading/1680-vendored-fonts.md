### An exported web page carries its own fonts

**`export --format web` writes the design system's four font families into `assets/fonts/` (#1680).**

Before, the first rule of `assets/main.css` imported four font families from Google Fonts.
Every reader of a published page made that request on open, and no config named it.
The families are now vendored as woff2 files under `yidam/design/tokens/fonts/`, each with its OFL licence.
`tokens/fonts.css` is `@font-face` rules over those files, in place of the Google Fonts `@import`.
An exported page renders in the brand typography offline, and requests no font host.
Re-export a published page to pick this up; the command and its flags are unchanged.
The module URLs under `cdn` in `web.config.json` are unchanged, and are still the page's only remote loads.
The docs site loads the same files, and no longer asks Google for fonts either.
DM Sans is the static cut, so it has no optical-size axis.
