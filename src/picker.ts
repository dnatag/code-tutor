import type { Choice } from "./api";
import { $, make, report } from "./dom";

const dialog = $<HTMLDialogElement>("picker");
const search = $<HTMLInputElement>("search");
const list = $("choices");

export type Choices = { current: string | null; choices: Choice[] };

/** Opens a list to search and choose from, beside the button that asked for it. */
export async function pick(near: HTMLElement, label: string, load: () => Promise<Choices>, use: (value: string) => void) {
  if (dialog.open) return;
  search.value = "";
  search.placeholder = label;
  search.setAttribute("aria-label", label);
  list.replaceChildren(make("p", "hint", "Loading…"));
  dialog.showModal();
  moveBeside(near);

  let choices: Choice[] = [];
  let current: string | null = null;
  let at = 0;
  const draw = () => {
    const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
    const shown = choices.filter(({ name }) => words.every((word) => name.toLowerCase().includes(word))).slice(0, 200);
    at = Math.max(0, Math.min(at, shown.length - 1));
    const items = shown.map((choice, index) => {
      const item = make("button", "choice", choice.name);
      item.tabIndex = -1;
      item.classList.toggle("at", index === at);
      item.classList.toggle("current", choice.value === current);
      item.onclick = () => {
        dialog.close();
        use(choice.value);
      };
      return item;
    });
    list.replaceChildren(...(items.length ? items : [make("p", "hint", "Nothing matches")]));
    list.querySelector(".at")?.scrollIntoView({ block: "nearest" });
  };
  search.oninput = () => {
    at = 0;
    draw();
  };
  search.onkeydown = (event) => {
    if (event.isComposing) return;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      at += event.key === "ArrowDown" ? 1 : -1;
      draw();
    } else if (event.key === "Enter") {
      event.preventDefault();
      list.querySelector<HTMLButtonElement>(".at")?.click();
    }
  };
  try {
    ({ current, choices } = await load());
    at = Math.max(0, choices.findIndex((choice) => choice.value === current));
    if (dialog.open) draw();
  } catch (error) {
    dialog.close();
    report(error);
  }
}

function moveBeside(near: HTMLElement) {
  const box = near.getBoundingClientRect();
  dialog.style.left = `${Math.max(8, Math.min(box.left, innerWidth - dialog.offsetWidth - 8))}px`;
  const below = box.top < innerHeight / 2;
  dialog.style.top = below ? `${box.bottom + 6}px` : "auto";
  dialog.style.bottom = below ? "auto" : `${innerHeight - box.top + 6}px`;
}

dialog.addEventListener("mousedown", (event) => {
  if (event.target === dialog) dialog.close(); // Outside the list, on the backdrop.
});
