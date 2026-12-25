// Chooses who answers, in one panel: the agent, its model, and how long it thinks.
import { type AgentOptions, api, type Overview } from "./api";
import { $, make, moveBeside, report } from "./dom";
import { explain, t } from "./text";

type Model = { agent: string; value: string | null; name: string };

const FAVORITES = "";
const MOST = 200;

/** Some agents write a name as "provider/model", and others have the provider only in the id. */
function parts(name: string, id = "") {
  const split = (text: string) => [text.slice(0, Math.max(0, text.lastIndexOf("/"))), text.slice(text.lastIndexOf("/") + 1)];
  const [from = "", own = name] = split(name).map((part) => part.trim());
  return { name: own, from: from || split(id)[0] || "" };
}

/** "low" and "Thinking: low" are both "Low" in English. */
function levelName(name: string) {
  const level = name.replace(/^thinking:\s*/i, "");
  return t.thinkingLevel(level.charAt(0).toUpperCase() + level.slice(1));
}

/** What the button says. The agent tells the names only after it has started, so these may be plain ids. */
export function nameOf({ agents, agent, model, thinking }: Pick<Overview, "agents" | "agent" | "model" | "thinking">) {
  const name = agents.find(({ value }) => value === agent)?.name ?? agent;
  const level = thinking && !/^default/i.test(thinking) && t.thinkingInUse(levelName(thinking));
  return [name, model ? parts(model).name : t.defaultModel, level].filter(Boolean).join(" · ");
}

/** The models that match every word, by name or by agent. */
export function matching(models: Model[], text: string, agentName: (agent: string) => string) {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  return models.filter(({ agent, value, name }) => {
    const all = `${name} ${value ?? ""} ${agentName(agent)}`.toLowerCase();
    return words.every((word) => all.includes(word));
  });
}

function favorites(): Model[] {
  try {
    return JSON.parse(localStorage.getItem("favorites") ?? "[]");
  } catch {
    return [];
  }
}

export function connectAssistants(overview: () => Overview, reload: () => Promise<void>) {
  const dialog = $<HTMLDialogElement>("assistants");
  const search = $<HTMLInputElement>("find-model");
  const [rail, list, levels] = [$("agents"), $("models"), $("levels")];
  const near = $("assistant");
  const options = new Map<string, AgentOptions | Error>();
  /** Agents that are being asked, which can take a while when one has to start. */
  const loading = new Set<string>();
  /** The agent whose models are shown, which needn't be the one in use. */
  let shown = FAVORITES;
  let at = 0;
  let busy = false;

  const agentName = (agent: string) => overview().agents.find(({ value }) => value === agent)?.name ?? agent;
  const offered = (agent: string) => {
    const known = options.get(agent);
    return known instanceof Error ? undefined : known;
  };
  const inUse = ({ agent, value }: Model) =>
    agent === overview().agent && value === (offered(agent)?.model?.current ?? null);
  const isFavorite = (model: Model) => favorites().some(({ agent, value }) => agent === model.agent && value === model.value);

  const models = (): Model[] => {
    if (shown === FAVORITES) return favorites().filter(({ agent }) => overview().agents.some(({ value }) => value === agent));
    const choices = offered(shown)?.model?.choices ?? [];
    if (!choices.length) return [{ agent: shown, value: null, name: t.ownModel }];
    return choices.map((choice) => ({ agent: shown, ...choice }));
  };

  async function load(agent: string) {
    if (options.has(agent) || loading.has(agent)) return;
    loading.add(agent);
    try {
      options.set(agent, await api.agentOptions(agent));
      if (agent === overview().agent) await reload(); // Now the names are known.
    } catch (error) {
      options.set(agent, new Error(explain(error)));
    }
    loading.delete(agent);
    if (dialog.open) {
      if (shown === agent) at = Math.max(0, models().findIndex(inUse));
      draw();
    }
  }

  function show(agent: string) {
    shown = agent;
    search.value = "";
    at = Math.max(0, models().findIndex(inUse));
    draw();
    if (agent !== FAVORITES) void load(agent);
  }

  async function choose(agent: string, model: string | null, thinking: string | null) {
    if (busy) return;
    busy = true;
    dialog.classList.add("busy");
    try {
      await api.chooseAgent(agent, model, thinking);
      options.set(agent, await api.agentOptions(agent)); // The levels can be others for another model.
      await reload();
    } catch (error) {
      dialog.close(); // The message would be hidden behind it.
      report(error);
    }
    busy = false;
    dialog.classList.remove("busy");
    if (dialog.open) draw();
  }

  function toggleFavorite(model: Model) {
    const others = favorites().filter(({ agent, value }) => agent !== model.agent || value !== model.value);
    localStorage.setItem("favorites", JSON.stringify(isFavorite(model) ? others : [...others, model]));
    draw();
  }

  function modelRow(model: Model, index: number) {
    const row = make("div", "offer");
    const pick = make("button", "choice");
    const { name, from } = parts(model.name, model.value ?? "");
    pick.append(make("span", "", name), make("small", "", shown === FAVORITES ? agentName(model.agent) : from));
    pick.tabIndex = -1;
    pick.id = `model-${index}`;
    pick.setAttribute("role", "option");
    pick.setAttribute("aria-selected", String(inUse(model)));
    pick.onclick = () => {
      at = index;
      if (inUse(model)) dialog.close();
      else void choose(model.agent, model.value, null);
    };
    row.classList.toggle("at", index === at);
    row.append(pick);
    if (model.value !== null) {
      const star = make("button", "star", isFavorite(model) ? "★" : "☆");
      star.tabIndex = index === at ? 0 : -1; // Tab leads from the search to the star of the marked model.
      star.setAttribute("aria-label", t.isFavorite(name));
      star.setAttribute("aria-pressed", String(isFavorite(model)));
      star.onclick = () => {
        at = index;
        toggleFavorite(model);
      };
      row.append(star);
    }
    return row;
  }

  function tab(text: string, pressed: boolean, use: () => void) {
    const button = make("button", "choice", text);
    button.setAttribute("aria-pressed", String(pressed));
    button.tabIndex = pressed ? 0 : -1;
    button.onclick = use;
    return button;
  }

  function draw() {
    // A choice counts at once, so the panel says what is in use now.
    $("in-use").textContent = t.inUse(nameOf(overview()));
    // The rail and the levels are made again, so the focus goes to what took the place of the focused button.
    const column = [rail, levels].find((one) => one.contains(document.activeElement));
    const onStar = document.activeElement?.classList.contains("star");
    const inList = list.contains(document.activeElement);
    const place = column ? [...column.querySelectorAll("button")].indexOf(document.activeElement as HTMLButtonElement) : -1;

    const agents = overview().agents.map(({ value, name }) => {
      const button = tab(name, value === shown, () => show(value));
      button.classList.toggle("used", value === overview().agent);
      return button;
    });
    if (favorites().length || shown === FAVORITES) agents.unshift(tab(`★ ${t.favorites}`, shown === FAVORITES, () => show(FAVORITES)));
    rail.replaceChildren(...agents);

    const known = options.get(shown);
    search.placeholder = shown === FAVORITES ? t.searchFavorites : t.searchModels(agentName(shown));
    search.setAttribute("aria-label", search.placeholder);
    if (shown !== FAVORITES && !known) {
      list.replaceChildren(make("p", "hint", t.askingAgent(agentName(shown))));
    } else if (known instanceof Error) {
      list.replaceChildren(make("p", "hint", known.message));
    } else {
      const found = matching(models(), search.value, agentName);
      at = Math.max(0, Math.min(at, found.length - 1, MOST - 1));
      const rows: HTMLElement[] = found.slice(0, MOST).map(modelRow);
      if (!found.length) rows.push(make("p", "hint", shown === FAVORITES && !search.value ? t.starModel : t.nothingMatches));
      if (found.length > MOST) rows.push(make("p", "hint", t.moreModels(found.length - MOST)));
      list.replaceChildren(...rows);
      list.querySelector(".at")?.scrollIntoView({ block: "nearest" });
    }

    const agent = shown === FAVORITES ? overview().agent : shown;
    const thinking = offered(agent)?.thinking;
    levels.hidden = !thinking?.choices.length;
    levels.replaceChildren(
      make("p", "", t.thinking),
      ...(thinking?.choices ?? []).map(({ value, name }) =>
        tab(levelName(name), value === thinking?.current, () => choose(agent, null, value)),
      ),
    );
    search.setAttribute("aria-activedescendant", list.querySelector(".at .choice")?.id ?? "");
    if (inList) ((onStar && list.querySelector<HTMLElement>(".at .star")) || search).focus();
    if (column && place >= 0) {
      const buttons = column.querySelectorAll("button");
      (buttons[Math.min(place, buttons.length - 1)] ?? search).focus();
    }
  }

  search.oninput = () => {
    at = 0;
    draw();
  };
  // Up and down move in a column, left and right between the columns.
  dialog.onkeydown = (event) => {
    if (busy) return event.preventDefault();
    if (event.isComposing) return;
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    const side = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    const column = [rail, levels].find((one) => one.contains(document.activeElement));
    if (step && column) {
      const buttons = [...column.querySelectorAll("button")];
      const next = buttons.indexOf(document.activeElement as HTMLButtonElement) + step;
      buttons[Math.max(0, Math.min(next, buttons.length - 1))]?.focus();
    } else if (step) {
      at += step;
      draw();
    } else if (side && !(document.activeElement === search && search.value)) {
      const columns = [rail, search, levels].filter((one) => !one.hidden);
      const to = columns[columns.indexOf(column ?? search) + side];
      (to?.querySelector<HTMLElement>('[aria-pressed="true"]') ?? to?.querySelector<HTMLElement>("button") ?? to)?.focus();
    } else if (event.key === "Enter" && document.activeElement === search) {
      list.querySelector<HTMLButtonElement>(".at .choice")?.click();
    } else {
      return;
    }
    event.preventDefault();
  };
  dialog.addEventListener("mousedown", (event) => {
    if (event.target === dialog && !busy) dialog.close(); // Outside the panel, on the backdrop.
  });
  $("done-assistants").onclick = () => dialog.close();
  // Or a smaller window would cut off the way out.
  addEventListener("resize", () => dialog.open && moveBeside(dialog, near));
  dialog.oncancel = (event) => busy && event.preventDefault();
  near.onclick = () => {
    options.clear();
    dialog.showModal();
    show(overview().agent);
    moveBeside(dialog, near);
    search.focus();
  };
}
