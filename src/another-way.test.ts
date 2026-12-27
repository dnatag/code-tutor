// @vitest-environment jsdom
import { beforeEach, expect, test, vi } from "vitest";
import { AnotherWay, comparisonIn, fenced } from "./another-way";
import { api, type Conversation } from "./api";
import { make } from "./dom";
import { languages } from "./text";

type Messages = Conversation["messages"];
const you = (text: string): Messages[number] => ({ from: "you", text });
const tutor = (text: string): Messages[number] => ({ from: "tutor", text });
const asked: Messages[number] = { from: "you", text: "I want an error", note: { type: "anotherWay" } };
const diff = "**Two ways**\n\n```diff\n-a\n+b\n```\n";

const explained = [you("Summarize"), tutor("It adds.")];
let number = 0;
let id = "";
beforeEach(() => {
  id = String(number++);
  Element.prototype.scrollIntoView = () => {}; // jsdom has no layout.
});

/** A box under some lines, as `code.ts` makes it. `draw` does what the conversation does before each `follow`. */
function box(place = "src/lib.rs, Lines 2–3", quote = "a + b\n}") {
  const talk = make("div");
  const reply = make("form");
  const way = new AnotherWay(id, place, quote, talk, reply);
  document.body.replaceChildren(talk, way.node, reply);
  const draw = (messages: Messages, answering = false) => {
    const nodes = messages.map(({ from, text }) => {
      const node = make("div", from, text);
      if (text.includes("```diff")) node.innerHTML = '<p>Two ways</p><pre><code class="language-diff">-a</code></pre>';
      return node;
    });
    talk.replaceChildren(...nodes);
    way.follow(messages, answering);
  };
  const all = () => [...way.node.querySelectorAll("button")].filter((one) => !one.closest("[hidden]"));
  return {
    talk,
    reply,
    draw,
    buttons: () => all().map((one) => one.textContent),
    click: (name: string) => all().find((one) => one.textContent === name)!.click(),
    wish: way.node.querySelector<HTMLTextAreaElement>(".wish textarea")!,
    reason: way.node.querySelector<HTMLTextAreaElement>(".reason")!,
    prompt: way.node.querySelector("pre")!,
    older: way.node.querySelector<HTMLElement>(".older")!,
    folded: () => [...talk.querySelectorAll("details")].filter((one) => !one.open).map((one) => one.firstChild!.textContent),
  };
}
const write = (input: HTMLTextAreaElement, text: string) => {
  input.value = text;
  input.dispatchEvent(new Event("input"));
};
const WAYS = ["Keep A", "Choose B", "Try a different one"];

test("finds the newest whole comparison, and nothing in other questions", () => {
  expect(comparisonIn([you("Why?"), tutor(diff)])).toBeNull();
  expect(comparisonIn([asked, tutor("It does that already.")])).toBeNull();
  expect(comparisonIn([asked, tutor(diff.replace("diff\n", "diff \n"))])).not.toBeNull();
  const problem = { type: "noAnswer" } as const;
  expect(comparisonIn([asked, tutor(diff), { ...tutor(""), note: { type: "notSaved", about: problem } }])!.isOlder).toBe(false);
  expect(comparisonIn([asked, { ...tutor(diff), note: { type: "stopped" } }])).toBeNull();
  expect(comparisonIn([asked, tutor(diff), you("Thanks"), tutor("Sure.")])).toEqual({ request: 0, from: 0, at: 1, text: diff.trim(), asked: "I want an error", later: "Thanks", isOlder: false });
  const newer = comparisonIn([asked, tutor(diff), you("Log it too"), tutor(`Again. ${diff}`)]);
  expect(newer).toEqual({ request: 0, from: 2, at: 3, text: `Again. ${diff.trim()}`, asked: "I want an error\n\nLog it too", later: "", isOlder: false });
});

test("another way is offered once the lines are explained, and asks what they want", async () => {
  const send = vi.spyOn(api, "anotherWay").mockResolvedValue(undefined);
  const { draw, buttons, click, wish, reply } = box();
  draw([explained[0]!], true);
  expect(buttons()).toEqual([]);
  draw(explained);
  expect(buttons()).toEqual(["Another way"]);
  click("Another way");
  expect(buttons()).toEqual(["Compare", "Suggest one", "Cancel"]);
  expect(reply.hidden).toBe(true); // One box, so that they needn't choose where to type.
  click("Compare");
  expect(send).not.toHaveBeenCalled(); // There is nothing to compare with yet.
  write(wish, " Cut it ");
  click("Compare");
  expect(send).toHaveBeenLastCalledWith(id, "Cut it");
  expect(buttons()).toEqual([]);
  expect(reply.hidden).toBe(false);
  draw(explained);
  click("Another way");
  click("Suggest one");
  expect(send).toHaveBeenLastCalledWith(id, "");
  send.mockRestore();
});

test("a wish that couldn't be sent isn't lost", async () => {
  const { draw, buttons, click, wish } = box();
  document.body.append(Object.assign(make("div"), { id: "problem" }));
  const send = vi.spyOn(api, "anotherWay").mockRejectedValue(new Error("no"));
  draw(explained);
  click("Another way");
  write(wish, "Cut it");
  click("Compare");
  await vi.waitFor(() => expect(buttons()).toContain("Compare"));
  expect(wish.value).toBe("Cut it");
  send.mockRestore();
});

test("the explanation folds once the comparison is there, and the diff is folded", () => {
  const { draw, folded, buttons } = box();
  draw([...explained, asked], true);
  expect(folded()).toEqual([]); // They can go on reading while they wait.
  draw([...explained, asked, tutor("Two")], true);
  expect(folded()).toEqual([]);
  draw([...explained, asked, tutor(diff)]);
  expect(folded()).toEqual(["What these lines do", "Show the diff"]);
  expect(buttons()).toEqual(WAYS);
  draw([...explained, asked, tutor(diff), asked], true);
  expect(folded()).toEqual(["What these lines do", "Show the diff"]); // Not everything again while they wait.
  expect(buttons()).toEqual([]);
  draw([...explained, asked, tutor(diff), asked, tutor(diff)]);
  expect(folded()).toEqual(["What came before", "Show the diff", "Show the diff"]);
});

test("a new comparison is shown from its beginning, and later news leaves them where they read", () => {
  const { draw, talk } = box();
  draw([...explained, asked, tutor("Two")], true);
  talk.scrollTop = 500;
  draw([...explained, asked, tutor(diff)]);
  expect(talk.scrollTop).toBe(0);
  talk.scrollTop = 200;
  draw([...explained, asked, tutor(diff)]);
  expect(talk.scrollTop).toBe(200);
});

test("a follow-up that changes B takes the place of the comparison before it", () => {
  const { draw, talk, folded, click, prompt } = box();
  const first = [...explained, asked, tutor(diff)];
  draw(first);
  draw([...first, you("Log it too")], true);
  draw([...first, you("Log it too"), tutor(`Again. ${diff}`)]);
  expect([...talk.querySelectorAll(".compared > div")].map((node) => node.className)).toEqual(["you", "tutor"]);
  expect(talk.querySelector(".compared")!.textContent).toContain("Log it too");
  expect(folded()).toEqual(["What came before", "Show the diff", "Show the diff"]);
  click("Choose B");
  expect(prompt.textContent).toContain("Again.");
});

test("a second request that brings nothing leaves the first comparison", () => {
  const { draw, buttons, folded, talk, older } = box();
  const first = [...explained, asked, tutor(diff)];
  const stopped: Messages[number] = { ...tutor(diff), note: { type: "stopped" } };
  for (const nothing of [stopped, tutor("No other way is reasonable.")]) {
    draw(first);
    expect(older.hidden).toBe(true);
    draw([...first, asked, nothing]);
    expect(buttons()).toEqual(WAYS);
    expect(older.hidden).toBe(false); // Or they would take the buttons for the newer one.
    expect(folded()).toContain("What these lines do");
    expect(talk.lastElementChild!.closest("details")).toBeNull(); // They see why there is no other one.
  }
});

test("the prompt has what they said after the comparison, but not for a different way", () => {
  const { draw, click, prompt, older } = box();
  const first = [...explained, asked, tutor(diff), you("It must also log"), tutor("Then B logs it.")];
  draw(first);
  expect(older.hidden).toBe(true);
  click("Choose B");
  expect(prompt.textContent).toContain("It must also log");
  draw([...first, { ...asked, text: "Retry it" }, tutor("It does that already.")]);
  expect(prompt.textContent).toContain("It must also log");
  expect(prompt.textContent).not.toContain("Retry it");
  draw([...first.slice(0, 5), { ...tutor(diff), note: { type: "stopped" } }]);
  expect(older.hidden).toBe(false);
});

test("Enter sends the wish, and the keys of an unfinished word do nothing", () => {
  const send = vi.spyOn(api, "anotherWay").mockResolvedValue(undefined);
  HTMLFormElement.prototype.requestSubmit = function () {
    this.dispatchEvent(new Event("submit", { cancelable: true }));
  };
  const { draw, click, wish, buttons } = box();
  draw(explained);
  click("Another way");
  write(wish, "报错");
  const press = (key: string, isComposing: boolean) => wish.dispatchEvent(new KeyboardEvent("keydown", { key, isComposing, cancelable: true }));
  press("Escape", true);
  press("Enter", true);
  expect(buttons()).toContain("Compare");
  expect(send).not.toHaveBeenCalled();
  press("Enter", false);
  expect(send).toHaveBeenCalledWith(id, "报错");
  send.mockRestore();
});

test("keeping A folds what they had opened, and a new comparison begins folded", async () => {
  const { draw, click, talk, folded, buttons } = box();
  const first = [...explained, asked, tutor(diff)];
  draw(first);
  click("Keep A");
  expect(document.activeElement).toBe(talk.querySelector(".compared summary"));
  const line = talk.querySelector<HTMLDetailsElement>(".compared")!;
  line.open = true;
  await vi.waitFor(() => expect(buttons()).toEqual(WAYS));
  click("Keep A");
  expect(line.open).toBe(false);
  const open = talk.querySelector<HTMLDetailsElement>(".before")!;
  const opened = new Promise((resolve) => open.addEventListener("toggle", resolve));
  open.open = true;
  await opened;
  draw(first);
  expect(folded()).not.toContain("What these lines do");
  draw([...first, asked, tutor(`Other. ${diff}`)]);
  expect(folded()).toEqual(["What came before", "Show the diff", "Show the diff"]);
});

test("a comparison that was there already opens at its beginning, unless they talked about it since", () => {
  const all = [...explained, asked, tutor(diff)];
  const first = box();
  first.talk.scrollTop = 200; // The conversation goes to its end when it is opened.
  first.draw(all);
  expect(first.talk.scrollTop).toBe(0);
  const again = box();
  again.talk.scrollTop = 200;
  again.draw([...all, you("Thanks"), tutor("Sure.")]);
  expect(again.talk.scrollTop).toBe(200);
});

test("the reason stays when B is changed, and goes when they ask for a different one", () => {
  const { draw, click, reason, prompt } = box();
  const first = [...explained, asked, tutor(diff)];
  draw(first);
  click("Choose B");
  write(reason, "Faster");
  const changed = [...first, you("Log it"), tutor(`Again. ${diff}`)];
  draw(changed);
  expect(reason.value).toBe("Faster");
  draw([...changed, asked, tutor(`Other. ${diff}`)]);
  click("Choose B");
  expect(reason.value).toBe("");
  expect(prompt.textContent).not.toContain("Faster");
});

test("nothing can be compared before there is an explanation", () => {
  const { draw, buttons } = box();
  const problem = { type: "noAnswer" } as const;
  for (const note of [{ type: "stopped" }, { type: "failed", about: problem }, { type: "unanswered" }] as Messages[number]["note"][]) {
    draw([explained[0]!, { ...tutor(""), note }]);
    expect(buttons()).toEqual([]);
  }
});

test("the focus stays here when the form closes", () => {
  const send = vi.spyOn(api, "anotherWay").mockResolvedValue(undefined);
  const { draw, click, wish, talk } = box();
  draw(explained);
  click("Another way");
  wish.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
  expect(document.activeElement!.textContent).toBe("Another way");
  click("Another way");
  click("Suggest one");
  expect(document.activeElement).toBe(talk);
  draw([...explained, asked, tutor(diff)]);
  click("Try a different one");
  click("Cancel");
  expect(document.activeElement!.textContent).toBe("Try a different one");
  send.mockRestore();
});

test("they can try again when there was nothing to compare", () => {
  const { draw, buttons } = box();
  draw([...explained, asked, tutor("It does that already.")]);
  expect(buttons()).toEqual(["Another way"]);
  draw([...explained, asked, { ...tutor(diff), note: { type: "stopped" } }]);
  expect(buttons()).toEqual(["Another way"]);
});

test("choosing B gives a prompt that says where, what and why", () => {
  const { draw, click, buttons, reason, prompt } = box();
  draw([...explained, asked, tutor(diff)]);
  click("Choose B");
  expect(buttons()).toEqual([...WAYS, "Copy prompt"]);
  write(reason, "Nobody should wait");
  for (const part of ["I choose B", "src/lib.rs, Lines 2–3", "```\na + b\n}\n```", "I want an error", "Nobody should wait", diff.trim(), "Don’t commit"]) {
    expect(prompt.textContent).toContain(part);
  }
});

test("keeping A ends it, and leaves what they said afterwards", async () => {
  const { draw, click, buttons, folded, talk } = box();
  const all = [...explained, asked, tutor(diff), you("Thanks"), tutor("Sure.")];
  draw(all);
  click("Choose B");
  click("Keep A");
  expect(buttons()).toEqual([]);
  expect(folded()).toContain("You kept today’s code");
  expect([...talk.children].slice(-2).map((node) => node.textContent)).toEqual(["Thanks", "Sure."]);
  draw([...all, you("Why?")], true);
  expect(folded()).toContain("You kept today’s code");
  draw(all);
  expect(buttons()).toEqual([]);

  // They can look at it again, and change their mind.
  const line = talk.querySelector<HTMLDetailsElement>(".compared")!;
  line.open = true;
  await vi.waitFor(() => expect(buttons()).toEqual(WAYS));
  click("Choose B");
  expect(buttons()).toContain("Copy prompt");
  expect(line.open).toBe(true);
});

test("the choice is still there when the file is shown again, until the comparison changes", () => {
  const first = box("a.rs, Line 1");
  first.draw([...explained, asked, tutor(diff)]);
  first.click("Choose B");
  write(first.reason, "Faster");
  const again = box("a.rs, Line 5");
  again.draw([...explained, asked, tutor(diff)]);
  expect(again.buttons()).toContain("Copy prompt");
  expect(again.reason.value).toBe("Faster");
  expect(again.prompt.textContent).toContain("a.rs, Line 5");
  again.draw([...explained, asked, tutor(diff), you("Log it"), tutor(`Again. ${diff}`)]);
  expect(again.buttons()).toEqual(WAYS);
});

test("copies exactly what it shows, or opens and selects it when that isn't allowed", async () => {
  const { draw, click, buttons, prompt, reason } = box();
  draw([...explained, asked, tutor(diff)]);
  click("Choose B");
  const writeText = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error("no"));
  vi.stubGlobal("navigator", { clipboard: { writeText } });
  click("Copy prompt");
  await vi.waitFor(() => expect(buttons()).toContain("Copied"));
  expect(writeText).toHaveBeenCalledWith(prompt.textContent);
  expect(prompt.closest("details")!.open).toBe(false);
  write(reason, "Faster");
  expect(buttons()).toContain("Copy prompt"); // What they copied is out of date.
  click("Copy prompt");
  await vi.waitFor(() => expect(buttons()).toContain("Selected, now copy it"));
  expect(prompt.closest("details")!.open).toBe(true); // Nothing in a closed one can be selected.
  expect(getSelection()!.toString()).toBe(prompt.textContent);
  vi.unstubAllGlobals();
});

test("code can't close its fence", () => {
  expect(fenced("a")).toBe("```\na\n```");
  expect(fenced("````js")).toBe("`````\n````js\n`````");
});

test("every language says the same parts, and leaves out what is empty", () => {
  const parts = { place: "PLACE", quote: "QUOTE", asked: "ASKED", later: "LATER", reason: "REASON", comparison: "COMPARISON" };
  for (const { anotherWayPrompt } of Object.values(languages)) {
    const full = anotherWayPrompt(parts);
    for (const part of ["PLACE", "QUOTE", "ASKED", "LATER", "REASON", "COMPARISON"]) expect(full).toContain(part);
    const short = anotherWayPrompt({ ...parts, asked: "", later: "", reason: "" });
    expect(full.split("\n\n").length - short.split("\n\n").length).toBe(3);
  }
});
