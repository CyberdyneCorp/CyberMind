// Shows the lighthouse map in one of the ten themes. Every picture is an export of the app.

const THEMES = [
  ["aurora", "Aurora", "#fbfbfd"],
  ["midnight", "Midnight", "#14161f"],
  ["neon", "Cyber Neon", "#0a0b14"],
  ["paper", "Paper", "#f7f3ea"],
  ["mono", "Monochrome", "#ffffff"],
  ["ocean", "Ocean", "#f1f8fb"],
  ["sunset", "Sunset", "#fff8f3"],
  ["forest", "Forest", "#16201b"],
  ["blueprint", "Blueprint", "#123a63"],
  ["candy", "Candy", "#fffafd"],
];
const FIRST = "blueprint";

function choice([id, name]) {
  const label = document.createElement("label");
  const input = document.createElement("input");
  Object.assign(input, { type: "radio", name: "theme", value: id, checked: id === FIRST });
  label.append(input, name);
  return label;
}

export function showThemes(section) {
  const picture = section.querySelector("img");
  const panel = section.querySelector(".theme-panel");
  const choices = section.querySelector(".theme-choices");
  choices.append(...THEMES.map(choice));
  choices.hidden = false;

  async function show(id) {
    const [, name, ground] = THEMES.find(([each]) => each === id);
    const next = new Image();
    next.src = `./shared/pictures/themes/${id}.svg`;
    await next.decode().catch(() => {});
    if (choices.querySelector(":checked").value !== id) return;
    picture.src = next.src;
    picture.alt = `The lighthouse map in the theme ${name}`;
    panel.style.backgroundColor = ground;
  }

  choices.addEventListener("change", (event) => show(event.target.value));
}
