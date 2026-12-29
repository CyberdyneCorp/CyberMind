// The scripts of the landing page: the 3D map, the themes and the Mermaid examples. The page works without them.

import { showDiagrams } from "./diagrams.js";
import { showThemes } from "./themes.js";

const root = document.documentElement;
const story = document.querySelector(".story");

/** Goes back to the still pictures. */
function showStills() {
  root.classList.remove("live");
}

async function startScene() {
  const fonts = ["400 14px", "600 24px"].map((font) => document.fonts.load(`${font} "IBM Plex Sans"`));
  const [{ StoryScene }] = await Promise.all([import("./scene/scene.js"), ...fonts]);
  const scene = new StoryScene(story, stop);
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  function stop() {
    calm.removeEventListener("change", stop);
    scene.dispose();
    showStills();
  }
  calm.addEventListener("change", stop);
}

showThemes(document.querySelector(".themes"));
showDiagrams(document.querySelector(".diagrams"));
if (root.classList.contains("live")) {
  startScene().catch((error) => {
    console.warn("The 3D map could not start, so still pictures are shown.", error);
    showStills();
  });
}
