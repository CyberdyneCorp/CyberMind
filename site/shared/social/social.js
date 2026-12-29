// Draws the lighthouse map in the colours of the stage. Also a small example of how to use forms.json.

const SVG = "http://www.w3.org/2000/svg";

function add(parent, name, attributes, text = "") {
  const element = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, value);
  element.textContent = text;
  parent.append(element);
}

const color = (topic) => (topic.branch === null ? "var(--on-stage)" : `var(--stage-${topic.branch + 1})`);

function drawTopic(svg, topic, [x, y, width, height]) {
  const leaf = topic.depth > 1;
  add(svg, "rect", { x, y, width, height, rx: 7, fill: leaf ? "var(--stage-deep)" : color(topic) });
  const style = `font: ${leaf ? 400 : 600} ${[24, 16, 14][topic.depth]}px var(--sans)`;
  const place = { x: x + width / 2, y: y + height / 2, "text-anchor": "middle", "dominant-baseline": "central" };
  add(svg, "text", { ...place, style, fill: leaf ? color(topic) : "var(--stage-ink)" }, topic.title);
}

const { topics, forms } = await (await fetch("../pictures/forms.json")).json();
const { view, boxes, lines } = forms["logic-right"];
const svg = document.getElementById("map");
svg.setAttribute("viewBox", view.join(" "));
// In this form there is one line for every topic but the first, in the same order.
lines.forEach(({ d, width }, index) =>
  add(svg, "path", { d, fill: "none", "stroke-width": width, stroke: color(topics[index + 1]) }),
);
topics.forEach((topic, index) => drawTopic(svg, topic, boxes[index]));
