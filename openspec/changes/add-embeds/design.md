## Context

CyberArche shows any HTTPS address in an iframe with the sandbox options `allow-scripts allow-same-origin allow-popups allow-presentation`. Browsers block cookies of other sites in iframes. The web app of CyberMind is a download of about 21 MB, too much for a picture in a document.

`cybermind-core` draws every sheet as SVG without a screen, so the server can do it.

## Goals / Non-Goals

**Goals:** small, quick pages that are safe to put on any site.

**Non-Goals:** the editor in an iframe.

## Decisions

### D1. The server sends SVG, not the app
The page is an SVG with a small script for moving, zooming and updates. It uses the same drawing code as the exports.
*Rejected:* the web app in read-only mode, because of its size.

### D2. The link is the permission
An embed link holds 128 random bits. The server stores only a hash. It gives read access to one sheet, or to the whole map if the owner says so. Notes and attached files are left out unless the owner includes them. The owner can set an end date and withdraw it.

### D3. Where a page may be embedded
The owner can limit a link to certain sites, which the server sends as `frame-ancestors`. This keeps other sites from showing the page. It does not keep a person who has the link from opening it.

### D4. Maps for signed-in people only (step two)
A CyberMind block in CyberArche asks our server for a short-lived ticket with the reader's own sign-in, and hands it to the frame by `postMessage` to our exact origin. No cookie of another site is needed. The reader's access to the map decides, not their access to the document.
This needs a token that our server accepts from CyberArche's web app, to be settled with the audience check in `add-cloud-storage` task 1.1.

### D5. Untrusted content
Titles, notes and links come from users. The page has a strict content policy with no inline script, text is escaped, and only `https`, `http` and `mailto` links work. They open in a new tab.

## Risks / Trade-offs

- Links leak through copied documents → they are read-only, can end and can be withdrawn; the dialog says that anyone with the link can see the sheet.
- Many readers of one document → pages are cached until the map changes, and updates are combined.
