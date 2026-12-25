// The numbered steps of a lesson. They stand in the text and beside the code that they are about.
import { make } from "./dom";
import { type Place, placeOf } from "./links";
import { t } from "./text";

export type Waypoint = { number: number; place: Place };

let root = "";
let waypoints: Waypoint[] = [];
let here = 0;
let onChange = () => {};

/** Says where the project is, and what to do when there are other steps or another one is the current one. */
export function followJourney(folder: string, changed: () => void) {
  root = folder;
  onChange = changed;
}

export const currentWaypoint = () => here;

/** The path as the code pane names it. Agents link with the full path. */
function inProject(link: string) {
  const path = link.replaceAll("\\", "/").replace(/^(\.\/)+/, "");
  return path.startsWith(`${root}/`) ? path.slice(root.length + 1) : path;
}

/** The steps that lead into a file. */
export const waypointsIn = (path: string) => waypoints.filter(({ place }) => inProject(place.path) === path);

export const firstWaypoint = () => waypoints[0];

/** Makes a step the current one, in the text and beside the code. 0 is none of them. */
export function goTo(number: number) {
  here = number;
  for (const item of document.querySelectorAll<HTMLElement>(".journey > li")) {
    item.classList.toggle("here", Number(item.dataset.waypoint) === here);
  }
  onChange();
}

/** The number of the step that a link in the lesson belongs to, or 0. */
export const waypointOf = (link: Element) => Number(link.closest<HTMLElement>(".journey > li")?.dataset.waypoint ?? 0);

/** Finds the steps in a lesson, which are its first numbered list with links to code, and numbers them for the eye. */
export function drawJourney(lesson: HTMLElement) {
  const placeIn = (item: Element) => {
    const link = item.querySelector("a.file");
    return link && placeOf(link.getAttribute("href") ?? "");
  };
  const list = [...lesson.querySelectorAll(":scope > ol")].find((list) => [...list.children].some(placeIn));
  waypoints = [];
  if (list) {
    list.className = "journey";
    [...list.children].forEach((item, index) => {
      const number = index + 1;
      const place = placeIn(item);
      const body = make("div");
      body.append(...item.childNodes);
      (item as HTMLElement).dataset.waypoint = String(number);
      item.classList.toggle("here", number === here && place !== null);
      if (place) waypoints.push({ number, place });
      item.append(place ? buttonTo(number, item) : make("span", "waypoint", String(number)), body);
      titleOf(body);
    });
  }
  onChange();
}

function buttonTo(number: number, item: Element) {
  const button = make("button", "waypoint", String(number));
  button.setAttribute("aria-label", t.showStep(number));
  button.onclick = () => item.querySelector<HTMLElement>("a.file")?.click();
  return button;
}

/** The bold words that a step begins with stand on a line of their own. */
function titleOf(body: HTMLElement) {
  const from = body.firstElementChild?.localName === "p" ? body.firstElementChild : body;
  const first = [...from.childNodes].find((node) => node.textContent?.trim());
  if (first instanceof HTMLElement && first.localName === "strong") first.classList.add("title");
}

export function forgetJourney() {
  waypoints = [];
  here = 0;
  onChange();
}
