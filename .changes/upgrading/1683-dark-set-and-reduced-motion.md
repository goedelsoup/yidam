### An exported web page follows the reader's dark preference

**`export --format web` writes a page that turns dark when the reader's system asks for it (#1683).**

Before, the page was light for every reader.
It now uses the design system's dark set under `prefers-color-scheme: dark`.
It also stops animating under `prefers-reduced-motion: reduce`.
Re-export a published page to pick this up; the command and its flags are unchanged.
A page you embed or restyle can set `data-theme="light"` on `<html>` to stay light.
