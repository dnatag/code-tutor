export const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

export function make<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = "") {
  const node = document.createElement(tag);
  node.className = className;
  node.textContent = text;
  return node;
}

let problemTimer = 0;
/** Shows what went wrong for a few seconds. Errors from Rust arrive as plain text. */
export function report(error: unknown) {
  const problem = $("problem");
  problem.textContent = error instanceof Error ? error.message : String(error);
  problem.hidden = false;
  clearTimeout(problemTimer);
  problemTimer = window.setTimeout(() => (problem.hidden = true), 7000);
}

/** Enter sends and Shift+Enter starts a new line, but Enter that finishes an IME word does neither. */
export function sendOnEnter(box: HTMLTextAreaElement, form: HTMLFormElement) {
  box.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
    event.preventDefault();
    form.requestSubmit();
  });
}

/** Puts a dialog above or below the button that opened it, where there is more room. */
export function moveBeside(dialog: HTMLDialogElement, near: HTMLElement) {
  const box = near.getBoundingClientRect();
  dialog.style.left = `${Math.max(8, Math.min(box.left, innerWidth - dialog.offsetWidth - 8))}px`;
  const below = box.top < innerHeight / 2;
  dialog.style.top = below ? `${box.bottom + 6}px` : "auto";
  dialog.style.bottom = below ? "auto" : `${innerHeight - box.top + 6}px`;
}
