// Browsers print pages in light colours but keep the pictures of a dark screen. So on a dark screen the light
// pictures are loaded in advance and take their places while the page is printed.

function lightVersion(picture) {
  const copy = picture.cloneNode(true);
  for (const source of copy.querySelectorAll("source")) source.remove();
  return copy;
}

function preparePictures() {
  const pairs = [...document.querySelectorAll(".slide picture")].map((dark) => ({ dark, light: lightVersion(dark) }));
  addEventListener("beforeprint", () => pairs.forEach(({ dark, light }) => dark.replaceWith(light)));
  addEventListener("afterprint", () => pairs.forEach(({ dark, light }) => light.replaceWith(dark)));
}

export function setUpPrinting() {
  if (matchMedia("(prefers-color-scheme: dark)").matches) preparePictures();
}
