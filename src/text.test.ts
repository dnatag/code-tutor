// @vitest-environment jsdom
import { afterEach, expect, test } from "vitest";
import page from "../index.html?raw";
import type { Language } from "./api";
import { tutorSaid } from "./conversation";
import { followJourney, waypointsIn } from "./journey";
import { layOut } from "./lesson";
import { explain, languages, noteText, speak, t } from "./text";

const each = Object.keys(languages) as Language[];
afterEach(() => speak("en"));

test("index.html has no words of its own, and its texts exist in every language", () => {
  document.body.innerHTML = page.slice(page.indexOf("<body>"), page.indexOf("</body>"));
  const words = /\p{L}{2}/u;
  expect([...document.querySelectorAll("*")].flatMap(({ childNodes }) => [...childNodes]).filter((node) => node instanceof Text && words.test(node.data))).toEqual([]);
  for (const name of ["title", "aria-label", "placeholder"]) expect(document.querySelectorAll(`[${name}]`)).toHaveLength(0);
  for (const language of each) {
    speak(language);
    expect(document.documentElement.lang).toBe(language);
    expect(document.getElementById("changes-title")!.textContent).toBe(t.teachWhatChanged);
    expect(document.getElementById("reply")!.getAttribute("placeholder")).toBe(t.replyExample);
  }
});

test("no language misses an entry inside a group", () => {
  const shape = (value: unknown): unknown =>
    value && typeof value === "object" && !Array.isArray(value)
      ? Object.fromEntries(Object.entries(value).sort(([a], [b]) => a.localeCompare(b)).map(([key, inner]) => [key, shape(inner)]))
      : typeof value;
  for (const language of each) expect(shape(languages[language])).toEqual(shape(languages.en));
});

test("problems from Rust are put into words, and other errors stay as they are", () => {
  expect(explain({ type: "noGit" })).toBe("Install Git first, to see what changed");
  expect(explain({ type: "io", about: { action: "save your lessons", reason: "disk full." } })).toBe("Could not save your lessons: disk full");
  expect(explain(new Error("Odd."))).toBe("Odd.");
  expect(explain("plain")).toBe("plain");
  speak("zh-Hans");
  expect(explain({ type: "io", about: { action: "save your lessons", reason: "disk full." } })).toBe("没能保存课程：disk full");
  expect(noteText({ type: "lab", about: "会停下" }, "数字很大")).toBe("实验：数字很大\n我的猜测：会停下");
  expect(noteText({ type: "lab", about: null }, "数字很大")).toBe("实验：数字很大");
  expect(noteText({ type: "failed", about: { type: "agentTimeout", about: "Pi" } })).toBe("**没有成功。** Pi 没有及时回答。");
});

const LESSON = `# Lesson 2: 总管是怎么知道的？

**开始之前：** 想一想。

**一句话概括：**总管提前留了话。

**跟着走一遍：** 你点了“记一笔”。

1. **留话。** 总管告诉浏览器。[app.js:41](/x/app.js:41)

**要记住的一点：** 写在前面的代码，不一定先运行。

\`\`\`js
later
\`\`\`

**想一想：** 会发生什么？`;

test("a lesson is laid out in its own language, whatever the page speaks", () => {
  followJourney("/x", () => {});
  for (const language of each) {
    speak(language);
    for (const text of [LESSON, LESSON.replace("Lesson 2:", "第 2 课："), LESSON.replace("Lesson 2:", "第 2 課：")]) {
      const lesson = tutorSaid(text);
      layOut(lesson, "", null);
      expect(lesson.querySelector("h1")!.textContent).toBe("总管是怎么知道的？");
      expect(lesson.querySelector(".lead")!.textContent).toBe("一句话概括：总管提前留了话。");
      expect([...lesson.querySelector(".remember")!.children].map(({ localName }) => localName)).toEqual(["p", "pre"]);
      expect(waypointsIn("app.js")).toHaveLength(1);
    }
  }
});

test("the app's own words around a lesson are marked as the language of the page", () => {
  const lesson = tutorSaid("# Lesson 1: Who?\n\nText.");
  speak("zh-Hant");
  layOut(lesson, "It matters.", document.createElement("div"));
  const why = lesson.querySelector<HTMLElement>(".why")!;
  expect([lesson.lang, why.lang, why.querySelector("span")!.lang]).toEqual(["en", "zh-Hant", "en"]);
  expect(why.textContent).toBe("為什麼學這一課：It matters.");
  expect((why.nextElementSibling as HTMLElement).lang).toBe("zh-Hant");
});

test("the parts of a lesson in Traditional Chinese are found", () => {
  const lesson = tutorSaid("# 第 3 課：誰先開始？\n\n**一句話概括：**「總管」先開始。\n\n**要記住的一點：**順序很重要。");
  layOut(lesson, "", null);
  expect(lesson.querySelector("h1")!.textContent).toBe("誰先開始？");
  expect(lesson.querySelector(".lead")!.textContent).toBe("一句話概括：「總管」先開始。");
  expect(lesson.querySelector(".remember")!.textContent).toContain("順序很重要。");
});

test("bold words stand next to Chinese ones without a space", () => {
  const html = (text: string) => tutorSaid(text).querySelector("p")!.innerHTML;
  expect(html("**要点：**先看")).toBe("<strong>要点：</strong>先看");
  expect(html("这是**“总管”**的活")).toBe("这是<strong>“总管”</strong>的活");
  expect(html("**用 `a**b` 算**，再**存**")).toBe("<strong>用 <code>a**b</code> 算</strong>，再<strong>存</strong>");
  expect(html("调用 f(**a) 和 g(**b)，再看")).toBe("调用 f(**a) 和 g(**b)，再看");
  expect(html("**用 *重点* 的话：**然后")).toBe("<strong>用 <em>重点</em> 的话：</strong>然后");
  expect(html("**指针 \\*p：**看")).toBe("<strong>指针 *p：</strong>看");
  expect(html("看**“add”**")).toBe("看<strong>“add”</strong>");
  expect(html("看**(x)** here")).toBe("看<strong>(x)</strong> here");
  expect(html("`**中**` 和 2 ** 3 ** 4")).toBe("<code>**中**</code> 和 2 ** 3 ** 4");
  expect(html("**bold** and a**b**c")).toBe("<strong>bold</strong> and a<strong>b</strong>c");
});
