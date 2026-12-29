// Small additions to mdBook. The pages work without them.

// mdBook calls its dark theme "Navy"; the site has only a light and a dark one.
document.getElementById("mdbook-theme-navy").textContent = "Dark";

// The list of pages comes before the text, so the keyboard needs a way past it.
const skip = document.createElement("a");
skip.className = "skip";
skip.href = "#mdbook-content";
skip.textContent = "Skip to content";
document.body.prepend(skip);
document.getElementById("mdbook-content").tabIndex = -1;

/** Wide code and tables scroll sideways. To do that with the keyboard, they have to take the focus. */
function reachScrolling() {
  for (const box of document.querySelectorAll(".content :is(pre, pre > code, .table-wrapper)")) {
    if (box.scrollWidth > box.clientWidth) box.tabIndex = 0;
    else box.removeAttribute("tabindex");
  }
}
addEventListener("resize", reachScrolling);
document.fonts.ready.then(reachScrolling);
