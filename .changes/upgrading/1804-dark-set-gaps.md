### The design components and the exported minimap follow the dark set

**The design components and an exported page's link minimap now change colour in dark (#1804).**

Before, eight components and the minimap read colours that the dark set does not change.
Badge, Tag, Tabs, Toast and Tooltip kept their light grounds, and some drew light text on them.
They now read the semantic tokens, so they follow `prefers-color-scheme: dark` and `data-theme="dark"`.
A component of your own that copies one of these should read the same tokens.
Re-export a published page to pick up the minimap.
The new `--tone-gold-*`, `--tone-rigpa-*` and `--tone-ma-*` tokens carry the brand-hue chip colours.
