# Mousse on phones

The older Mousse Client's `src/ui/theme/tokens.css` mirrors desktop's Light and
Mousse Dark themes. The native apps use those as their starting point.

| Role | Light | Dark |
| --- | --- | --- |
| Canvas | `#F4EEF8` | `#000000` |
| Composer and prompt card | `#EBE3F2` | `#121212` |
| Your message | `#FFFFFF` | `#1C1C1C` |
| Accent | `#63448B` | `#C5A7D9` |

The deeper purple in light mode keeps text controls legible. Use system fonts and
scaling. Native body text carries messages, headlines carry row titles, and
captions carry secondary status. Use 8 units for compact gaps, 16 for screen
insets and message corners, and 12 for request cards. Lists use native scrolling
and the composer moves with the keyboard.

Launcher and launch marks are from the MIT-licensed Mousse Client. See
[mousse-client-asset-license.txt](mousse-client-asset-license.txt) for its notice.
Android uses the client's mipmap foreground, background and legacy round and
square icons. The themed icon uses the foreground alpha. iOS uses the client's
1024-pixel universal AppIcon and compiles platform icon sizes with actool.
No fonts are bundled.

The palette and dimensions live in `design/mobile-tokens.json`. Run
`python3 scripts/generate-mobile-tokens.py` after changing them.

Bot faces use the older client's MIT-licensed `public/bot-faces/head` layers.
The phone stacks the selected character, colour, eyes and accessory in native
views, using the reported bot state. A saved desktop face picture takes
precedence. The asset license above also covers the baked face layers.
