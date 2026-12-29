// Slide 3: the topics of the lighthouse map travel from one form to the next.

const SVG = "http://www.w3.org/2000/svg";
const CHOICES = {
  "mind-map": "Mind map",
  "logic-right": "Logic chart",
  "org-down": "Org chart",
  timeline: "Timeline",
  fishbone: "Fishbone",
};
const FONT_SIZES = [24, 16, 14];
const STRENGTH = ["100%", "100%", "18%"];
// Lines carry the colours of the theme Aurora; the page has its own names for them.
const BRANCH_COLORS = ["#5b5bd6", "#0d9b8a", "#e5702a", "#d6409f", "#2f7fe0"];

const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const ease = (t) => 1 - (1 - t) ** 3;
const between = (from, to, t) => from.map((value, i) => value + (to[i] - value) * t);

function element(parent, name, attributes = {}) {
  const node = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
  parent.append(node);
  return node;
}

function addTopic(parent, { title, depth, branch }) {
  const group = element(parent, "g", { "data-branch": branch, class: depth < 2 ? "solid" : "" });
  element(group, "rect", { rx: 7, style: `--strength: ${STRENGTH[depth]}` });
  element(group, "text", { "font-size": FONT_SIZES[depth] }).textContent = title;
  return group;
}

function placeTopic(group, [x, y, width, height]) {
  const [rect, text] = group.children;
  for (const [key, value] of Object.entries({ x, y, width, height })) rect.setAttribute(key, value);
  text.setAttribute("x", x + width / 2);
  text.setAttribute("y", y + height / 2);
}

class FormMap {
  constructor({ topics, forms }) {
    this.forms = forms;
    this.svg = document.createElementNS(SVG, "svg");
    this.svg.setAttribute("class", "form-map");
    this.svg.setAttribute("role", "img");
    this.lines = element(this.svg, "g");
    this.topics = topics.map((topic) => addTopic(this.svg, topic));
    this.name = "mind-map";
    this.arrive(this.name);
  }

  place(view, boxes) {
    this.view = view;
    this.boxes = boxes;
    this.svg.setAttribute("viewBox", view.join(" "));
    this.topics.forEach((topic, i) => placeTopic(topic, boxes[i]));
  }

  arrive(name) {
    const { view, boxes, lines } = this.forms[name];
    this.place(view, boxes);
    this.lines.replaceChildren();
    for (const { d, width, color } of lines) {
      const branch = BRANCH_COLORS.indexOf(color);
      element(this.lines, "path", { d, "stroke-width": width, "data-branch": branch < 0 ? "null" : branch });
    }
    this.svg.setAttribute("aria-label", `The map “Restore the lighthouse” as: ${CHOICES[name]}`);
  }

  change(name) {
    cancelAnimationFrame(this.frame);
    if (reduced.matches) return this.arrive(name);
    const from = { view: this.view, boxes: this.boxes };
    const to = this.forms[name];
    const start = performance.now();
    this.lines.replaceChildren();
    const step = (now) => {
      const t = Math.min(1, Math.max(0, now - start) / 900);
      if (t === 1) return this.arrive(name);
      this.place(
        between(from.view, to.view, ease(t)),
        from.boxes.map((box, i) => between(box, to.boxes[i], ease(t))),
      );
      this.frame = requestAnimationFrame(step);
    };
    this.frame = requestAnimationFrame(step);
  }
}

function addChoices(figure, map) {
  const group = document.createElement("div");
  group.className = "choices";
  group.setAttribute("role", "group");
  group.setAttribute("aria-label", "Form of the map");
  for (const [name, title] of Object.entries(CHOICES)) {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = title;
    button.setAttribute("aria-pressed", name === map.name);
    button.addEventListener("click", () => {
      for (const other of group.children) other.setAttribute("aria-pressed", other === button);
      map.change(name);
    });
    group.append(button);
  }
  figure.append(group);
}

export async function setUpForms(figure) {
  const response = await fetch("../shared/pictures/forms.json");
  if (!response.ok) return; // the picture in the page stays
  const map = new FormMap(await response.json());
  figure.querySelector("picture").replaceWith(map.svg);
  addChoices(figure, map);
}
