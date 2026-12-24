// @vitest-environment jsdom

import { expect, test } from "vitest";
import type { Profile } from "./api";
import { LearnerForm, sortSkills } from "./learner";

const stack = [{ name: "Rust", files: 78 }, { name: "Tauri", files: null }];
const profile: Profile = { skills: [{ name: "rust", level: "new" }, { name: "Java", level: "well" }], about: "" };
const open = (about = profile) => {
  const box = document.createElement("div");
  document.body.replaceChildren(box); // A radio button outside of a page says nothing when it is clicked.
  const aim = { familiarity: null, goal: "" };
  return { box, form: new LearnerForm(box, { profile: about, stack, project: "shop", aim }, false) };
};

test("shows what the project is built with first", () => {
  expect(sortSkills(stack, profile.skills)).toEqual({
    here: [{ name: "Rust", level: "new" }, { name: "Tauri", level: null }],
    other: [{ name: "Java", level: "well" }],
  });
});

test("keeps a level under the name that it had, and leaves out what nobody answered", () => {
  const { box, form } = open();
  box.querySelector<HTMLInputElement>("[aria-label=Rust] [value=bit]")!.click();
  expect(form.read().profile.skills).toEqual([{ name: "rust", level: "bit" }, { name: "Java", level: "well" }]);
});

test("takes what was typed without pressing Add", () => {
  const { box, form } = open();
  box.querySelector<HTMLInputElement>(".adder input")!.value = "Go, SQL";
  expect(form.read().profile.skills.slice(2)).toEqual([{ name: "Go", level: "well" }, { name: "SQL", level: "well" }]);
});

test("removes a skill and says what the project is to the learner", () => {
  const { box, form } = open();
  box.querySelector<HTMLButtonElement>("[aria-label='Remove Java']")!.click();
  box.querySelector<HTMLInputElement>("[value=steers]")!.click();
  const { profile: after, aim } = form.read();
  expect(after.skills.map(({ name }) => name)).toEqual(["rust"]);
  expect(aim?.familiarity).toBe("steers");
});
