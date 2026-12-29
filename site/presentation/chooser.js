// Slides with several drawings: the deck shows one at a time, as large as the slide allows, with a button for each.
// Without scripts and on paper all of them are there.

export function setUpChooser(list) {
  const items = [...list.children];
  const group = document.createElement("div");
  group.className = "choices";
  group.setAttribute("role", "group");
  group.setAttribute("aria-label", list.dataset.chooser);
  const buttons = items.map((item) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = item.dataset.choice;
    button.addEventListener("click", () => choose(item));
    return button;
  });

  function choose(chosen) {
    items.forEach((item, index) => {
      item.classList.toggle("unchosen", item !== chosen);
      buttons[index].setAttribute("aria-pressed", item === chosen);
    });
  }

  group.append(...buttons);
  list.after(group);
  choose(items[0]);
}
