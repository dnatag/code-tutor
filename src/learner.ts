// The form about the learner: how well they know what a project is built with, what else they know, and what they want
// from the project. The start page and the dialog behind "You" both use it.
import type { Aim, Familiarity, Level, Profile, Skill, Technology } from "./api";
import { make } from "./dom";

const levels: [Level, string][] = [["well", "Know well"], ["bit", "Know a bit"], ["new", "New to me"]];
const relations: [Familiarity, string][] = [
  ["new", "New to me"],
  ["steers", "I steer it, agents wrote it"],
  ["parts", "I know parts of it"],
];

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** The project's technologies with their levels, and then everything else that the learner knows. */
export function sortSkills(stack: Technology[], skills: Skill[]): { here: { name: string; level: Level | null }[]; other: Skill[] } {
  return {
    here: stack.map(({ name }) => ({ name, level: skills.find((skill) => same(skill.name, name))?.level ?? null })),
    other: skills.filter((skill) => !stack.some(({ name }) => same(name, skill.name))),
  };
}

let groups = 0;
/** Buttons of which one can be chosen. */
function choice<T extends string>(label: string, options: [T, string][], chosen: T | null, change: (value: T) => void) {
  const box = make("div", "options");
  box.setAttribute("role", "radiogroup");
  box.setAttribute("aria-label", label);
  const group = `choice-${++groups}`;
  for (const [value, text] of options) {
    const option = make("label");
    const input = make("input");
    Object.assign(input, { type: "radio", name: group, value, checked: value === chosen });
    input.onchange = () => change(value);
    option.append(input, make("span", "", text));
    box.append(option);
  }
  return box;
}

export type About = { profile: Profile; stack: Technology[]; project: string | null; aim: Aim | null };

export class LearnerForm {
  private readonly skills: Map<string, Level>;
  private readonly aim: Aim | null;
  private readonly rows = make("div", "skills");
  private readonly other = make("input");
  private readonly words = make("textarea");
  private readonly goal = make("textarea");

  constructor(box: HTMLElement, private readonly about: About, everything: boolean) {
    const { profile, aim, stack, project } = about;
    this.skills = new Map(profile.skills.map(({ name, level }) => [name, level]));
    this.aim = aim && { ...aim };
    this.words.value = profile.about;
    this.goal.value = aim?.goal ?? "";

    const parts: HTMLElement[] = [];
    if (stack.length) {
      parts.push(make("h2", "", `How well do you know what ${project} is built with?`), make("div", "skills"));
      this.drawStack(parts[1]!);
    }
    parts.push(make("h2", "", stack.length ? "What else do you know?" : "What do you know?"), this.rows, this.adder());
    if (everything || profile.about) {
      this.words.rows = 2;
      this.words.placeholder = "For example: give me the reasons, not the syntax";
      parts.push(this.field("Anything else the tutor should know", this.words));
    }
    if (this.aim) {
      const relation = choice("This project", relations, this.aim.familiarity, (value) => (this.aim!.familiarity = value));
      this.goal.rows = 1;
      this.goal.placeholder = "For example: enough to decide what to build next";
      parts.push(make("h2", "", `And ${project} itself?`), relation, this.field("What do you want from it?", this.goal));
    }
    this.drawOther();
    box.replaceChildren(...parts);
  }

  /** What the learner has said, also what they typed without pressing Add. */
  read(): { profile: Profile; aim: Aim | null } {
    this.add();
    const skills = [...this.skills].map(([name, level]) => ({ name, level }));
    return {
      profile: { skills, about: this.words.value },
      aim: this.aim && { ...this.aim, goal: this.goal.value },
    };
  }

  private field(text: string, input: HTMLTextAreaElement) {
    const label = make("label", "field", text);
    label.append(input);
    return label;
  }

  private list = () => [...this.skills].map(([name, level]) => ({ name, level }));

  private set(name: string, level: Level) {
    const known = [...this.skills.keys()].find((key) => same(key, name));
    this.skills.set(known ?? name, level);
  }

  private drawStack(rows: HTMLElement) {
    for (const [index, { name, level }] of sortSkills(this.about.stack, this.list()).here.entries()) {
      const files = this.about.stack[index]!.files;
      const row = make("div", "skill");
      const label = make("span", "", name);
      if (files) label.append(make("small", "", files === 1 ? "1 file" : `${files} files`));
      row.append(label, choice(name, levels, level, (value) => this.set(name, value)));
      rows.append(row);
    }
  }

  private drawOther() {
    const rows = sortSkills(this.about.stack, this.list()).other.map(({ name, level }) => {
      const row = make("div", "skill");
      const remove = make("button", "quiet icon", "×");
      remove.type = "button";
      remove.setAttribute("aria-label", `Remove ${name}`);
      remove.onclick = () => {
        this.skills.delete(name);
        this.drawOther();
        this.other.focus();
      };
      row.append(make("span", "", name), choice(name, levels, level, (value) => this.set(name, value)), remove);
      return row;
    });
    this.rows.replaceChildren(...rows);
  }

  private adder() {
    const row = make("div", "adder");
    this.other.maxLength = 200;
    this.other.autocomplete = "off";
    this.other.placeholder = "For example: Java, Go, SQL";
    this.other.setAttribute("aria-label", "Add a language, tool or idea");
    this.other.onkeydown = (event) => {
      if (event.key !== "Enter" || event.isComposing || !this.other.value.trim()) return;
      event.preventDefault(); // An empty box sends the form, as anywhere else.
      this.add();
    };
    const button = make("button", "", "Add");
    button.type = "button";
    button.onclick = () => {
      this.add();
      this.other.focus();
    };
    row.append(this.other, button);
    return row;
  }

  private add() {
    for (const name of this.other.value.split(",").map((part) => part.trim())) if (name) this.set(name, "well");
    this.other.value = "";
    this.drawOther();
  }
}
