---
name: visuals
description: Show a chart, diagram, sortable table, report or mock-up right inside your answer, as a page the person can point at and press. Use it when seeing something would explain more than words would. It is drawn in Moonship's chat of this conversation.
user-invocable: false
---

# A page in your answer

Moonship draws an HTML page where your answer names it. Use one when it makes the answer clearer than words alone: numbers to compare, a flow, a table to sort, a mock-up of a screen.

## Write it

- Save it with the Write tool directly in `MOONSHIP_VISUALS`, the folder for the pages of this conversation. Nobody is asked for a file there. If you cannot write there, leave the page out and use words. What is meant for the project belongs in the project.
- One complete HTML file for each page, under 512 KB, with a new name each time, such as `latency-by-region-7c1e.html`: letters, digits, `.`, `_` and `-`, ending in `.html`.
- Put its styles, scripts and data into the file. Scripts, styles, fonts and images may also come from cdn.jsdelivr.net, unpkg.com, cdnjs.cloudflare.com, esm.sh, fonts.googleapis.com and fonts.gstatic.com. It can fetch nothing else, and keeps nothing.
- Name an image on this computer by its path: `<img src="/path/to/shot.png">`, or `url('shot.png')` for one beside the page. Moonship puts its bytes in when it draws the page, so never encode one yourself. PNG, JPEG, GIF, WebP, AVIF, BMP and SVG, up to 8 MB each, 32 images and 16 MB a page. A page with such an image runs no script and loads nothing from the web: use HTML and CSS alone, with `<details>` for what opens.
- Sound and video do not play in it: name such a file in your answer instead.
- The page is as wide as your answer and as tall as what is in it. Give `html`, `body` and the outermost element no side padding, greatest width, centring, border or card, and size nothing by the height of the window (`100vh`).
- A part with a background of its own, such as a mock-up of a screen, gets at least 16px of padding and `border-radius: var(--radius, 8px)`.

## Colours

Use these variables, which follow the person's theme, also when it changes while the page is open: `--background`, `--foreground`, `--card`, `--card-foreground`, `--popover`, `--popover-foreground`, `--primary`, `--primary-foreground`, `--secondary`, `--secondary-foreground`, `--muted`, `--muted-foreground`, `--accent`, `--accent-foreground`, `--destructive`, `--destructive-foreground`, `--success`, `--warning`, `--info`, `--border`, `--input`, `--ring`, `--code-background`, `--chart-1` to `--chart-6`, and `--radius`, `--font-sans`, `--font-mono`.

- Give each a fallback, so that the file reads well in any browser: `background: var(--background, #fff); color: var(--foreground, #171717)`. Never set these names yourself.
- Charts use `--chart-1` to `--chart-6`. A script reads one with `getComputedStyle(document.documentElement).getPropertyValue('--chart-1').trim() || '#2563eb'`.
- Lines, arrows and axes of a drawing use `--muted-foreground`: `--border` is so faint that it only suits the edge of a box.
- A mock-up with colours of its own keeps them inside its own element.

## Show it

Once the file is written, put this into your answer, alone on its line and outside any code block, list or quote:

::moonship-visual{file="latency-by-region-7c1e.html" title="Latency by region"}

`file` is the name alone, never a path. `title` stands over the page. At most eight in one answer. Say in words too what matters most in it: the answer is also read where no page can be drawn.
