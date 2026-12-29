// Turns the list of Mermaid examples into tabs and lets visitors copy the texts.

function makeTab(example, index) {
  const heading = example.querySelector("h3");
  const tab = document.createElement("button");
  tab.type = "button";
  tab.role = "tab";
  tab.id = `${example.id}-tab`;
  tab.textContent = heading.textContent;
  tab.setAttribute("aria-controls", example.id);
  example.setAttribute("aria-labelledby", tab.id);
  example.role = "tabpanel";
  heading.hidden = true;
  tab.dataset.index = index;
  return tab;
}

function addCopyButton(example, status) {
  if (!navigator.clipboard) return;
  const button = document.createElement("button");
  button.type = "button";
  button.className = "button outline copy";
  button.textContent = "Copy the text";
  button.addEventListener("click", async () => {
    const text = example.querySelector("pre").textContent;
    const copied = await navigator.clipboard.writeText(text).then(() => true, () => false);
    status.textContent = copied ? "Copied. Paste it into the app." : "The browser did not allow copying. Select the text instead.";
  });
  example.querySelector(".source").append(button);
}

const STEPS = { ArrowRight: 1, ArrowLeft: -1 };

export function showDiagrams(section) {
  const examples = [...section.querySelectorAll(".example")];
  const bar = section.querySelector(".tabs");
  const status = section.querySelector(".copied");
  const tabs = examples.map(makeTab);
  bar.append(...tabs);
  bar.role = "tablist";
  bar.hidden = false;
  examples.forEach((example) => addCopyButton(example, status));

  function select(index) {
    tabs.forEach((tab, each) => {
      tab.setAttribute("aria-selected", String(each === index));
      tab.tabIndex = each === index ? 0 : -1;
      examples[each].hidden = each !== index;
    });
    status.textContent = "";
  }

  bar.addEventListener("click", (event) => {
    const tab = event.target.closest("button");
    if (tab) select(Number(tab.dataset.index));
  });
  bar.addEventListener("keydown", (event) => {
    const step = STEPS[event.key];
    if (!step) return;
    const next = (Number(event.target.dataset.index) + step + tabs.length) % tabs.length;
    select(next);
    tabs[next].focus();
  });
  select(0);
}
