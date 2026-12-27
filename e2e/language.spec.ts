import { join } from "node:path";
import { $, $$, browser, expect } from "@wdio/globals";
import { diagramFits, lookAt, reload, windowTitle } from "./page";

// Runs last, without a project on the command line. The course on `shop` is there already, in English.

/** The English words that somebody can see or hear on the page. Lessons and code are left out. */
const english = (...allowed: string[]) =>
  browser.execute((allowed) => {
    const found: string[] = [];
    const look = (text: string | null) => {
      const rest = allowed.reduce((left, word) => left.replaceAll(word, ""), text ?? "");
      if (/[A-Za-z]{2}/.test(rest)) found.push(text!.trim());
    };
    for (const node of document.querySelectorAll<HTMLElement>("body *")) {
      if (!node.checkVisibility() || node.closest(".tutor > :not(.why, .check, .checks), #code .row, #path, #trail, #agents button, kbd, option, script, style")) continue;
      for (const child of node.childNodes) if (child instanceof Text) look(child.data);
      for (const name of ["title", "aria-label", "placeholder"]) look(node.getAttribute(name));
    }
    return [...new Set(found)];
  }, allowed);
const NAMES = ["scripted-agent", "My agent", "Small", "Large", "shop", "till", "README", "Python", "Haskell", "Integer overflow", "Scratch", "Rust", "TOML", "Markdown", "Cargo", "add", "AI", "Git", "Know-Why", "Alt", "Ctrl"];

/** The driver sets a menu without telling the page. */
const choose = (menu: string, language: string) =>
  browser.execute((menu, language) => {
    const select = document.querySelector<HTMLSelectElement>(menu)!;
    select.value = language;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  }, menu, language);

describe("Chinese", () => {
  it("is chosen on the home page", async () => {
    await reload();
    await expect($("#home-title")).toHaveText("Your courses");
    await choose("#home-language", "zh-Hans");
    await expect($("#home-title")).toHaveText("你的课程");
    await expect($("html")).toHaveAttribute("lang", "zh-Hans");
    await browser.waitUntil(async () => (await windowTitle()) === "所以然");
    const root = await $$("#course-list small").map((folder) => folder.getText());
    const lessons = await $$("#latest-lessons li").map((lesson) => lesson.getText());
    const why = await $("#latest-why").getText();
    expect(await english(...root, why, ...lessons, ...NAMES)).toEqual([]);
    await lookAt("chinese-home");
  });

  it("can be Traditional Chinese", async () => {
    await choose("#home-language", "zh-Hant");
    await expect($("#home-title")).toHaveText("你的課程");
    await expect($("html")).toHaveAttribute("lang", "zh-Hant");
    await lookAt("traditional-home");
    // A course that was just removed can still come back after the language has changed.
    await $('[aria-label="刪除 till 的課程"]').click();
    await $("#remove-course").click();
    await expect($("#undo")).toHaveText(expect.stringContaining("已刪除 till"));
    await choose("#home-language", "zh-Hans");
    await expect($("#home-title")).toHaveText("你的课程");
    await expect($("#undo")).toHaveText(expect.stringContaining("已删除 till"));
    await $("#undo").$("button").click();
    await expect($("#undo")).not.toBeDisplayed();
    await expect($('[aria-label="删除 till 的课程"]')).toBeDisplayed();
  });

  it("leaves a course in its own language", async () => {
    await $("#course-list").$("button=shop").click();
    await expect($("#talk h1")).toHaveText("What does add do?");
    await expect($("#talk .lead")).toBeDisplayed();
    await expect($("#where")).toHaveText(/第 \d 课，共 \d 课/);
  });

  it("is used when the course is written again", async () => {
    await $("#rebuild").click();
    await expect($("#rebuilding-title")).toHaveText("重写");
    await browser.saveScreenshot("e2e/output/chinese-rebuild.png");
    await $("#rebuild-course").click();
    await expect($("#talk h1")).toHaveText("add 是做什么的？");
    await expect($("#talk .lead")).toHaveText("一句话概括：它把两个数加在一起。");
    await expect($("#talk .remember")).toHaveText(expect.stringContaining("要记住的一点"));
    await expect($("#talk .remember")).not.toHaveText(expect.stringContaining("留到以后"));
    await expect($(".journey .title")).toHaveText("相加。");
    expect(await $("#talk").getText()).not.toContain("**");
    await expect($("#ahead")).toHaveText("第 2 课已写好");
    await expect($("#talk .check")).toHaveText("已对照代码检查");
    await expect($$("#talk .diagram .part")).toBeElementsArrayOfSize(3);
    await expect($("#talk .diagram")).toHaveText(expect.stringContaining("收银台"));
    await browser.waitUntil(diagramFits);
    expect(await english(...NAMES)).toEqual([]);
    await lookAt("chinese-lesson");
  });

  it("explains lines", async () => {
    await $('[data-line="6"] b').click();
    await $("#explain").click();
    await expect($("#asking .bar")).toHaveText("第 6 行");
    await browser.saveScreenshot("e2e/output/chinese-asking.png");
    await $("#asking").$("button=逐行解释").click();
    await expect($(".thread .you")).toHaveText("解释这几行");
    await expect($(".thread .tutor")).toHaveText("因为“加法”在这里最简单。");
    await $(".thread").$("button=换个写法").click();
    await expect($(".thread .wish")).toBeDisplayed();
    expect(await english(...NAMES)).toEqual([]);
    await browser.saveScreenshot("e2e/output/chinese-question.png");
  });

  it("lists the lessons", async () => {
    await $("#to-lessons").click();
    await expect($("#progress")).toHaveText(expect.stringContaining("还剩 2 课"));
    await expect($("#idea-names")).toHaveText("整数溢出");
    expect(await english(...NAMES)).toEqual([]);
    await lookAt("chinese-lessons");
    await $("#done-choosing").click();
  });

  it("offers the lab", async () => {
    await $("#to-lab").click();
    await $("#talk .topics .own").click();
    await expect($("#talk .topics .own")).toHaveText("我自己的“如果……会怎样”");
    await expect($("#experiment .primary")).toHaveText("看看会发生什么");
    expect(await english(...NAMES)).toEqual([]);
    await browser.saveScreenshot("e2e/output/chinese-lab.png");
    await $("#leave-lab").click();
  });

  it("shows who answers", async () => {
    await $("#assistant").click();
    await expect($("#levels")).toHaveText(expect.stringContaining("思考时间"));
    await expect($("#models .offer.at")).toBeDisplayed();
    expect(await english(...NAMES)).toEqual([]);
    await browser.saveScreenshot("e2e/output/chinese-assistants.png");
    await $("#done-assistants").click();
  });

  it("can be changed under You, and the lesson stays", async () => {
    await $("#background").click();
    await expect($("#about[open]")).toExist();
    await expect($("#about-title")).toHaveText("你");
    expect(await english(...NAMES)).toEqual([]);
    await lookAt("chinese-you");
    await $("#about-language").scrollIntoView();
    await browser.saveScreenshot("e2e/output/chinese-menu.png");
    await choose("#about-language select", "en");
    await $("#about").$("button=保存").click();
    await expect($("#to-lessons")).toHaveText("Lessons");
    await expect($("#talk h1")).toHaveText("add 是做什么的？");
    await expect($("#talk .lead")).toBeDisplayed();
    await expect($(".thread .you")).toHaveText("Explain these lines");
  });

  it("describes changes", async () => {
    const till = join(process.env.KNOW_WHY_E2E!, "till");
    await browser.execute(async (path) => {
      const { invoke } = (window as unknown as { __TAURI__: { core: { invoke(name: string, about: object): Promise<void> } } }).__TAURI__.core;
      await invoke("use_language", { language: "zh-Hans" });
      await invoke("open_project", { path });
    }, till);
    await reload();
    await expect($("#welcome h1")).toHaveText("学习 till");
    expect(await english(...NAMES)).toEqual([]);
    await lookAt("chinese-welcome");
    await $("#changed").click();
    await expect($("#found .change")).toHaveText(expect.stringContaining("1 次提交和 1 个未提交的文件"));
    expect(await english("large-sums", "main", "What happens to a large sum?", ...NAMES)).toEqual([]);
    await browser.saveScreenshot("e2e/output/chinese-changes.png");
    await $("#taught .change").click();
    await expect($("#talk h1")).toHaveText("What happens to a large sum?");
    await $("#place").click();
    await expect($("#files")).toHaveText(expect.stringContaining("课里讲了"));
    await browser.saveScreenshot("e2e/output/chinese-files.png");
  });

  it("shows a whole project in Traditional Chinese", async () => {
    await browser.execute(async () => {
      const { invoke } = (window as unknown as { __TAURI__: { core: { invoke(name: string, about: object): Promise<void> } } }).__TAURI__.core;
      await invoke("use_language", { language: "zh-Hant" });
    });
    await reload();
    await expect($("html")).toHaveAttribute("lang", "zh-Hant");
    await expect($("#talk h1")).toHaveText("What happens to a large sum?");
    expect(await english("large-sums", "main", "What happens to a large sum?", ...NAMES)).toEqual([]);
    // The lesson is in English, so only the page around it has the fonts for Traditional Chinese.
    const fonts = (part: string) => browser.execute((part) => getComputedStyle(document.querySelector(part)!).fontFamily, part);
    expect(await fonts("body")).toContain("PingFang TC");
    expect(await fonts("#talk .tutor")).toContain("PingFang SC");
    await lookAt("traditional-change");
    await $("#background").click();
    await expect($("#about[open]")).toExist();
    await expect($("#about-title")).toHaveText("你");
    await lookAt("traditional-you");
  });
});
