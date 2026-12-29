# Design

The subject is one document that takes many forms. So the site has one idea: the same map, "Restore the
lighthouse", redrawn as mind map, org chart, fishbone, timeline, flowchart and so on. That is the bold part and
it lives on the **stage**. Everything else is plain text, real pictures of the app and space.

## Colour

All values are in `tokens.css`. Light and dark follow the system; `data-theme="light"` or `"dark"` on `<html>`
overrides it.

- **Ground and ink** are those of the app's themes Aurora (light) and Midnight (dark). Pictures in those themes
  have the same background as the page. Maps need no frame there; pictures of a whole app window get a thin line and
  the corner of a topic, so one sees where the window ends.
- **Stage** (`.stage`): flat cobalt from the app icon, white text, the same in light and dark. At most one per page,
  apart from the header of the landing page, which stays at the top. The 3D map lights it: a pool of light on a fine
  grid, soft shadows, and the beam of the lighthouse on the branch that is being read. Nothing else has a gradient.
- **Branch colours** (`--branch-1` to `--branch-5`): the app's branch colours, for lines, shapes and fills. A colour
  stands for a branch, never for decoration. They are not for text on the ground. On filled branch shapes use
  `--stage-ink` for text on the stage.
- **Link and action**: one blue. There is no second accent.

## Type

- **IBM Plex Sans Condensed Bold** (`--display`): `h1`, `h2`, the site name. Large and tight, never in capitals.
- **IBM Plex Sans** 400 and 600 (`--sans`): everything else. It is the app's own font.
- **IBM Plex Mono** (`--mono`): code and shortcuts only, not for labels.

Text lines are at most `--measure` wide. Headings are sentence case. No small label above headings.

## Shapes and space

- Topics are rounded rectangles with `--corner` (8 px), as in the app. Buttons are topics.
- Connectors are curves that leave a topic horizontally. Use one where it joins two things that belong together,
  and nowhere else.
- Left-aligned columns of uneven width. No rows of equal cards: show a list as a list, or as a map.
- `--gutter` at the sides, `--space-7` between sections.

## Motion

- One thing moves: topics that travel from one form to the next (`--move`, `--ease`). Hover is `--quick`.
- With `prefers-reduced-motion` both are 0 and forms change at once. Scripts check it too.
- Scrolling chooses the form of the 3D map, but time plays the change, so the map never rests half way. It is drawn only
  while something moves.
- Nothing appears only through scrolling, and nothing loops without a way to stop it.

## Tone

Direct and specific, sentence case, no exclamation marks, no em dashes. Name what a thing does: "Open the app",
not "Get started". Say what is missing as plainly as what is there.

## Head of a page

`../` is the way from the page to the site root; the landing page uses `./`.

```html
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Page title | CyberMind</title>
  <meta name="description" content="...">
  <meta name="theme-color" content="#fbfbfd" media="(prefers-color-scheme: light)">
  <meta name="theme-color" content="#14161f" media="(prefers-color-scheme: dark)">
  <link rel="icon" href="../shared/logo/favicon.svg" type="image/svg+xml">
  <link rel="icon" href="../shared/logo/favicon-32.png" sizes="32x32" type="image/png">
  <link rel="apple-touch-icon" href="../shared/logo/apple-touch-icon.png">
  <link rel="preload" href="../shared/fonts/IBMPlexSans-Regular-Latin1.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="preload" href="../shared/fonts/IBMPlexSansCondensed-Bold-Latin1.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="stylesheet" href="../shared/tokens.css">
  <link rel="stylesheet" href="../shared/base.css">
  <meta property="og:title" content="...">
  <meta property="og:description" content="...">
  <meta property="og:type" content="website">
  <meta property="og:image" content="https://cyberdynecorp.github.io/CyberMind/shared/social/social.png">
  <meta property="og:image:alt" content="CyberMind: one map, many forms. A map about restoring a lighthouse.">
  <meta name="twitter:card" content="summary_large_image">
</head>
```

The `og:image` address is the only absolute one: previews need it.

## Header and footer

Mark the current page with `aria-current="page"`. To put the header on the stage, wrap it in `.stage` and use
`mark-white.svg`.

```html
<a class="skip" href="#main">Skip to content</a>
<header class="site-header">
  <div class="wrap">
    <a class="site-name" href="../"><img src="../shared/logo/logo.svg" alt="" width="32" height="32">CyberMind</a>
    <nav class="site-links" aria-label="Site">
      <a href="../docs/">Docs</a>
      <a href="../presentation/">Presentation</a>
      <a href="https://github.com/CyberdyneCorp/CyberMind">GitHub</a>
    </nav>
    <a class="button" href="../app/">Open the app</a>
  </div>
</header>
<main id="main" tabindex="-1">...</main>
<footer class="site-footer">
  <div class="wrap">
    <p>CyberMind is open source under the MIT License.</p>
    <ul>
      <li><a href="../app/">App</a></li>
      <li><a href="../docs/">Docs</a></li>
      <li><a href="../presentation/">Presentation</a></li>
      <li><a href="https://github.com/CyberdyneCorp/CyberMind">Source code</a></li>
      <li><a href="../shared/licences.html">Licences of fonts, icons and scripts</a></li>
    </ul>
  </div>
</footer>
```

## Classes in base.css

`wrap` (page width), `section` (space above and below), `stage`, `lead`, `quiet`, `button`, `button outline`,
`actions` (row of buttons), `visually-hidden`, `skip`.

## Pictures

See `pictures/README.md`. Show the picture that fits the mode:

```html
<picture>
  <source srcset="../shared/pictures/maps/reef-dark.svg" media="(prefers-color-scheme: dark)">
  <img src="../shared/pictures/maps/reef-light.svg" width="1569" height="367" alt="..." loading="lazy">
</picture>
```

Some maps use other themes than Aurora and Midnight. Their backgrounds show as a colour field: give those
`border-radius: var(--corner)`. The `alt` text says what the map contains, not that it is a picture.
