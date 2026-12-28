import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { $, $$, browser, expect } from "@wdio/globals";
import { diagramFits, lookAt, reload, windowTitle } from "./page";

describe("a course", () => {
  it("asks what the learner knows and starts lesson 1", async () => {
    await expect($("#welcome h1")).toHaveText("Learn shop");
    await browser.waitUntil(async () => (await windowTitle()) === "shop · Know-Why");
    const heights = await browser.execute(() => [innerHeight, document.body.clientHeight]);
    expect(heights[0]).toBe(heights[1]); // The page fills the window.
    // Only macOS keeps an agent from changing the project, so the others must say so before it starts.
    expect(await $("#unprotected").isDisplayed()).toBe(process.platform !== "darwin");
    await browser.saveScreenshot("e2e/output/welcome.png");
    await lookAt("welcome");
    await $("#knows .adder input").setValue("Python");
    await $("#start").click();
    await expect($("#talk h1")).toHaveText("What does add do?");
    await expect($("#welcome")).not.toBeDisplayed();
  });

  it("plans the course and writes lesson 2 while the learner reads", async () => {
    await expect($("#where")).toHaveText("Lesson 1 of 2");
    await expect($("#ahead")).toHaveText("Lesson 2 is ready");
    await expect($("#talk")).not.toHaveText(expect.stringContaining("```"));
    await expect($$("#talk .you")).toBeElementsArrayOfSize(1);
  });

  it("checks the facts in the lesson", async () => {
    await expect($("#talk .check")).toHaveText(expect.stringContaining("Checked against the code"));
  });

  it("shows the whole project before the first step", async () => {
    await expect($$("#talk .diagram .part")).toBeElementsArrayOfSize(5);
    // From large to small, because a small diagram also fits into a large lesson that isn't arranged yet.
    for (const [width, height] of [[1360, 860], [900, 600]] as const) {
      await browser.setWindowSize(width, height);
      await browser.waitUntil(diagramFits, { timeoutMsg: `the whole picture is cut off in a window of ${width}` });
    }
    await browser.setWindowSize(1360, 860);
    const picture = await $("#talk .diagram").getLocation("y");
    expect(picture).toBeLessThan(await $("#talk .journey").getLocation("y"));
  });

  it("shows the steps beside their code", async () => {
    await expect($(".row .waypoint.here")).toHaveText("1"); // The first step is there from the start.
    await expect($(".journey > .here .title")).toHaveText("Add them.");
    await $('[data-line="1"] b').click();
    await $(".row .waypoint").click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "2");
    await lookAt("lesson");
  });

  it("opens the code that a lesson links to", async () => {
    await $("#talk a.file").click();
    await expect($("#path")).toHaveText("src/lib.rs");
    await expect($(".row.marked code")).toHaveText("a + b");
    await expect($$(".row.marked code span")).toBeElementsArrayOfSize({ gte: 3 }); // Coloured.
  });

  it("explains lines under the code", async () => {
    await $('[data-line="6"] b').click(); // The test driver can't right-click.
    await $("#explain").click();
    await expect($("#asking .bar")).toHaveText("Line 6");
    await $("#asking textarea").setValue("Why fold?");
    await $("#asking").$("button=Ask").click();
    await expect($(".thread .you")).toHaveText("Why fold?");
    await expect($(".thread .tutor")).toBeDisplayed();
    const paper = (part: string) => browser.execute((part) => getComputedStyle(document.querySelector(part)!).backgroundColor, part);
    expect(await paper(".thread .you")).not.toBe(await paper(".thread .tutor")); // A question looks different from its answer.
    await lookAt("answer");
  });

  it("asks about the lines on the screen after the file has changed", async () => {
    const file = join(process.env.KNOW_WHY_E2E!, "shop/src/lib.rs");
    const before = readFileSync(file, "utf8");
    writeFileSync(file, "// An agent is rewriting this.\n");
    await $('[data-line="7"] b').click();
    await $("#explain").click();
    await $("#asking textarea").setValue("Why a brace?");
    await $("#asking").$("button=Ask").click();
    await expect($$(".thread .tutor")).toBeElementsArrayOfSize(2);
    await expect($(".thread .changed")).not.toExist();
    writeFileSync(file, before);
  });

  it("says when the code behind a lesson has changed, and checks it again", async () => {
    const file = join(process.env.KNOW_WHY_E2E!, "shop/src/lib.rs");
    const before = readFileSync(file, "utf8");
    const comeBack = () => browser.execute(() => void dispatchEvent(new Event("focus")));
    writeFileSync(file, `// New\n${before}`);
    await comeBack();
    await expect($("#talk .checks")).toHaveText(expect.stringContaining("no code changed that this lesson links to"));
    await expect($("#talk .journey a.file")).toHaveText("lib.rs:3"); // The link follows its line.
    writeFileSync(file, `// New\n// Newer\n${before}`); // Each time that it moves.
    await comeBack();
    await expect($("#talk .journey a.file")).toHaveText("lib.rs:4");
    await $("#talk .journey a.file").click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "4");
    writeFileSync(file, before.replace("a + b", "a - b"));
    await comeBack();
    await expect($("#talk .check.outdated")).toHaveText(expect.stringContaining("may be out of date"));
    await expect($("#talk .journey a.file")).toHaveElementClass("outdated");
    await expect($("#rows")).toHaveText(expect.stringContaining("a - b")); // The code pane is new too.
    await browser.execute(() => (document.querySelector("#talk")!.scrollTop = 0));
    await browser.saveScreenshot("e2e/output/outdated.png");
    await lookAt("outdated");
    await $("#to-lessons").click();
    await expect($$("#lessons .outdated")).toBeElementsArrayOfSize(2);
    await lookAt("outdated-lessons");
    await $("#to-lessons").click();
    await $("#talk").$("button=Check again").click();
    await expect($("#talk .check.outdated")).not.toExist();
    await expect($("#talk .check.right")).toBeDisplayed();
    // Back to how it was, for the tests after this one.
    writeFileSync(file, before);
    await comeBack();
    await $("#talk").$("button=Check again").click();
    await expect($("#talk .checks")).not.toExist();
    await expect($("#talk .check.right")).toBeDisplayed();
    await $("#talk .journey a.file").click();
    await expect($(".row.marked code")).toHaveText("a + b");
  });

  it("answers a reply", async () => {
    await $("#reply").setValue("I think it overflows");
    await $("#say .send").click();
    await browser.waitUntil(async () => (await $$("#talk .you").length) === 2);
    await expect($("#talk")).toHaveText(expect.stringContaining("Answered with the small model."));
  });

  it("changes the model and the thinking for the next answer", async () => {
    await expect($("#assistant")).toHaveText("scripted-agent · Small · High");
    await $("#assistant").click();
    const model = $("#models").$("button*=Large");
    await model.click();
    await expect(model).toHaveAttribute("aria-selected", "true");
    await $("#levels").$("button=Max").click(); // Only the large model has it.
    await expect($("#assistant")).toHaveText("scripted-agent · Large · Max");
    await expect($("#assistants.busy")).not.toExist(); // It takes no clicks until then.
    await $("#models .offer.at .star").click();
    await $("#agents").$("button*=Favorites").click();
    await expect($$("#models .offer")).toBeElementsArrayOfSize(1);
    await browser.saveScreenshot(join(import.meta.dirname, "output", "assistants.png"));
    await expect($("#in-use")).toHaveText("In use: scripted-agent · Large · Max");
    await lookAt("assistants");
    const isBeside = () => Math.abs(document.querySelector("#assistants")!.getBoundingClientRect().left - document.querySelector("#assistant")!.getBoundingClientRect().left) < 1;
    await browser.waitUntil(() => browser.execute(isBeside), { timeoutMsg: "the panel isn't beside its button" });
    // The page doesn't always hear in time that its window is smaller.
    await browser.execute(() => {
      const deaf = (event: Event) => event.stopImmediatePropagation();
      addEventListener("resize", deaf, { capture: true });
      (window as any).hearAgain = () => removeEventListener("resize", deaf, { capture: true });
    });
    await browser.setWindowSize(760, 600);
    await browser.waitUntil(() => browser.execute(() => innerWidth <= 760)); // On Windows, the frame is part of the size.
    const isInside = () => document.querySelector("#done-assistants")!.getBoundingClientRect().right <= innerWidth;
    await browser.waitUntil(() => browser.execute(isInside), { timeoutMsg: "a smaller window cuts off the button" });
    await browser.execute(() => (window as any).hearAgain());
    await browser.setWindowSize(1360, 860);
    await $("#models").$("button*=Large").click(); // The one in use, so there is nothing more to choose.
    await expect($("#assistants")).not.toBeDisplayed();
    await $("#assistant").click();
    await $("#done-assistants").click();
    await expect($("#assistants")).not.toBeDisplayed();
  });

  it("shows which file the agent reads while the learner waits", async () => {
    await $("#reply").setValue("read on");
    await $("#say .send").click();
    await expect($("#talk .working a")).toHaveText("lib.rs");
    await $("#talk .working a").click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "2");
    await expect($("#talk .working small")).toBeDisplayed({ wait: 15_000 }); // Only a long wait has a clock.
    const [turns, still] = await browser.execute(() => [
      document.getAnimations().some((it) => it instanceof CSSAnimation && it.animationName === "turn"),
      matchMedia("(prefers-reduced-motion: reduce)").matches,
    ]);
    expect(turns).toBe(!still); // Some computers ask for no motion, such as those that run the checks on GitHub.
    await browser.saveScreenshot("e2e/output/waiting.png");
    await lookAt("waiting");
    await browser.setWindowSize(760, 600);
    await $("#talk .working").scrollIntoView();
    await browser.saveScreenshot("e2e/output/waiting-small.png");
    await browser.setWindowSize(1360, 860);
    await $("#talk .working button").click();
    await expect($("#talk .working")).not.toExist();
  });

  it("stops an answer", async () => {
    await $("#reply").setValue("wait");
    await $("#say .send").click();
    await $("#talk .working button").waitForExist();
    // Somebody who reads further up stays there when the page is drawn again. The driver would scroll to the button.
    const place = await browser.execute(() => {
      const talk = document.querySelector("#talk")!;
      talk.scrollTop = talk.scrollHeight - talk.clientHeight - 150;
      // As soon as the page is drawn again, before the flowchart hears about its size.
      new MutationObserver(() => {
        const { offsetHeight } = talk.querySelector<HTMLElement>(".diagram")!;
        document.documentElement.dataset.diagramHeight = String(offsetHeight);
      }).observe(talk, { childList: true });
      document.querySelector<HTMLElement>("#talk .working button")!.click();
      return talk.scrollTop;
    });
    await expect($("#talk .working")).not.toExist();
    expect(await browser.execute(() => document.querySelector("#talk")!.scrollTop)).toBe(place);
    // One that gets its height too late would move the text, but only in a window that somebody can see.
    expect(await browser.execute(() => Number(document.documentElement.dataset.diagramHeight))).toBeGreaterThan(100);
    await expect($("#talk")).toHaveText(expect.stringContaining("Stopped."));
  });

  it("changes the background", async () => {
    await $("#background").click();
    await expect($("#known .skill:last-child [aria-label=Python] [value=well]")).toBeSelected();
    await $("#known .adder input").setValue("Haskell");
    await $("#known label:has([value=steers])").click();
    await browser.saveScreenshot("e2e/output/you.png");
    await lookAt("you");
    await $("#change .primary").click();
    await expect($("#about")).not.toBeDisplayed();
  });

  it("shows light or dark colours, whatever the system uses", async () => {
    const ground = () => browser.execute(() => getComputedStyle(document.body).backgroundColor);
    /** The page hears of a closed dialog, and of the colours of the system, a moment later. */
    const turns = (colour: string) =>
      browser.waitUntil(async () => (await ground()) === colour, { timeoutMsg: `The page didn't turn ${colour}` });
    const LIGHT = "rgb(242, 243, 244)";
    const DARK = "rgb(11, 12, 14)";
    const themeOf = () => browser.execute(() => (window as any).__TAURI_INTERNALS__.invoke("plugin:window|theme", { label: "main" }) as Promise<string>);
    const choose = async (theme: string) => {
      await $("#background").click();
      await expect($("#about[open]")).toExist(); // Until then, its buttons are those of last time.
      await $(`#themes label:has([value=${theme}])`).click();
    };
    const bySystem = await ground();
    await choose("light");
    await turns(LIGHT);
    await $("#about-theme").scrollIntoView();
    await browser.saveScreenshot("e2e/output/themes.png");
    await $("#change .primary").click();
    await expect($("#about")).not.toBeDisplayed();
    await reload();
    await expect($("#talk h1")).toBeDisplayed();
    await turns(LIGHT);
    expect(await themeOf()).toBe("light");
    await choose("dark");
    await turns(DARK);
    await $("#cancel").click();
    await turns(LIGHT);
    await choose("system");
    await $("#change .primary").click();
    await expect($("#about")).not.toBeDisplayed();
    await turns(bySystem);
  });

  it("keeps the line of lessons inside a narrow lesson", async () => {
    const outside = await browser.execute(() => {
      const [page, where] = [document.documentElement, document.querySelector("#where")!];
      const [width, text] = [page.style.getPropertyValue("--lesson"), where.textContent];
      page.style.setProperty("--lesson", "18vw");
      where.textContent = "Lesson 12 of 20";
      const edge = document.querySelector("#lesson")!.getBoundingClientRect().right;
      const parts = [...document.querySelectorAll("#place svg, #steps")].filter((part) => part.getBoundingClientRect().right > edge);
      page.style.setProperty("--lesson", width);
      where.textContent = text;
      return parts.length;
    });
    expect(outside).toBe(0);
  });

  it("finds a file", async () => {
    await $("#open").click();
    await $("#search").setValue("readme");
    await $(".choice=README.md").click();
    await expect($("#path")).toHaveText("README.md");
  });

  it("goes to the next lesson", async () => {
    await expect($("#next")).toHaveText("Next lesson: Who calls add?");
    await $("#next").click();
    await expect($("#talk h1")).toHaveText("Who calls add?");
    await expect($("#where")).toHaveText("Lesson 2 of 2");
    await expect($("#next")).toHaveText("Finish this lesson");
  });

  it("adds a lesson when the learner asks for one", async () => {
    await $("#reply").setValue("add a lesson");
    await $("#say .send").click();
    await expect($("#where")).toHaveText("Lesson 2 of 3");
    await expect($("#next")).toHaveText("Next lesson: What is missing?");
    await expect($("#talk")).not.toHaveText(expect.stringContaining("```"));
  });

  it("lists the lessons", async () => {
    await $("#place").click();
    await expect($("#progress")).toHaveText(expect.stringContaining("1 finished, 2 to go."));
    await expect($("#lessons [aria-current]")).toHaveText(expect.stringContaining("Who calls add?"));
    await expect($("#lessons li:last-child small")).toHaveText("Ready");
    await expect($("#lessons li:first-child p")).toHaveText(expect.stringContaining("Every price goes through it."));
    await expect($("#offers li")).toHaveText(expect.stringContaining("What is in the README?"));
    await expect($("#source")).not.toBeDisplayed();
    await browser.saveScreenshot("e2e/output/contents.png");
    await lookAt("contents");
    await expect($("#talk")).not.toBeDisplayed();
  });

  it("changes the course as the learner likes", async () => {
    await $('[aria-label="Add: What is in the README?"]').click();
    await expect($$("#lessons .title")).toBeElementsArrayOfSize(4);
    await $('[aria-label="Move up: What is in the README?"]').click();
    await expect($("#lessons li:last-child .title")).toHaveText("What is missing?");
    await $('[aria-label="Skip: What is in the README?"]').click();
    await expect($$("#lessons .title")).toBeElementsArrayOfSize(3);
    await expect($("#offers li")).toHaveText(expect.stringContaining("Nothing right now."));
    await expect($("#angles")).toHaveText(expect.stringContaining("Skipped 1"));
  });

  it("asks how well the learner knows the ideas of the project", async () => {
    await expect($("#idea-names")).toHaveText("Integer overflow");
    await browser.saveScreenshot("e2e/output/ideas.png");
    await $("#say-ideas").click();
    await expect($("#about[open]")).toExist(); // The form from last time is still there until this one has loaded.
    await $("#known [aria-label='Integer overflow'] label:has([value=well])").click();
    await browser.saveScreenshot("e2e/output/rated.png");
    await $("#change .primary").click();
    await expect($("#ideas")).not.toBeDisplayed();
  });

  it("keeps a lesson that the learner knows already", async () => {
    await $('[aria-label="I know this: What is missing?"]').click();
    await expect($("#angles")).toHaveText(expect.stringContaining("You know 1"));
    await $("#angles").$("button*=You know").click();
    await $('[aria-label="Add: What is missing?"]').click();
    await expect($("#lessons li:last-child .title")).toHaveText("What is missing?");
  });

  it("finds lessons about what the learner wants to understand", async () => {
    await $("#wish").setValue("nothing like this");
    await $("#find-lessons").click();
    await expect($("#search-news")).toHaveText(expect.stringContaining("found no lesson for that"));
    await $("#wish").setValue("What if a price is negative?");
    await $("#find-lessons").click();
    await expect($("#offers li")).toHaveText(expect.stringContaining("Nothing checks for it."));
    await expect($("#search-news")).toHaveText("");
    await browser.saveScreenshot("e2e/output/choices.png");
    await lookAt("choices");
    await $("#done-choosing").click();
    await expect($("#talk h1")).toHaveText("Who calls add?");
    await expect($("#source")).toBeDisplayed();
    await $("#place").click();
  });

  it("goes back to an earlier lesson and asks there", async () => {
    await $("#lessons li:first-child button").click();
    await expect($("#talk h1")).toHaveText("What does add do?");
    await $("#reply").setValue("One more question");
    await $("#say .send").click();
    await browser.waitUntil(async () => (await $$("#talk .you").length) === 4);
    await expect($("#where")).toHaveText("Lesson 1 of 3");
  });

  it("keeps everything when the page is opened again", async () => {
    await reload();
    await expect($("#talk h1")).toHaveText("What does add do?"); // The lesson that was open.
    await $("#talk a.file").click();
    await expect($$(".thread .you")).toHaveText(["Why fold?", "Why a brace?"]);
    await expect($(".thread .changed")).not.toExist();
  });

  it("keeps an answer under its lines when the file changes", async () => {
    const file = join(process.env.KNOW_WHY_E2E!, "shop/src/lib.rs");
    const before = readFileSync(file, "utf8");
    const reopen = async () => {
      await reload();
      await $("#talk a.file").click();
      await expect($$(".thread .you")).toBeElementsArrayOfSize(2);
    };
    // Line 7 closes the second function. With four lines above, the first one closes there.
    writeFileSync(file, `// One\n// Two\n// Three\n// Four\n${before}`);
    await reopen();
    await expect($$(".thread .bar > span")).toHaveText(["Line 10", "Line 11"]);
    await expect($(".thread .changed")).not.toExist();
    writeFileSync(file, before.replace("fold(0", "fold(1"));
    await reopen();
    await $(".thread .changed summary").click();
    await expect($(".thread .changed pre")).toHaveText(expect.stringContaining("fold(0"));
    await browser.saveScreenshot("e2e/output/moved.png");
    writeFileSync(file, before);
    await reopen();
  });

  it("shows a changed file again, but not while they are typing", async () => {
    const file = join(process.env.KNOW_WHY_E2E!, "shop/src/lib.rs");
    const before = readFileSync(file, "utf8");
    const change = async (text: string) => {
      writeFileSync(file, text);
      await browser.execute(() => void dispatchEvent(new Event("focus")));
    };
    const shown = await $$("#code .waypoint").length;
    expect(shown).toBeGreaterThan(0);
    await $$(".thread")[0]!.$("button=Fold").click();
    const draft = $$(".thread .reply textarea")[1]!;
    await draft.click();
    await change(`// One\n${before}`);
    await expect($$("#code .waypoint")).toBeElementsArrayOfSize(0); // They would stand beside other lines.
    await expect(draft).toBeFocused();
    await browser.execute(() => (document.activeElement as HTMLElement).blur());
    await change(`// One\n// Two\n${before}`);
    await expect($("#rows")).toHaveText(expect.stringContaining("// Two"));
    await expect($$("#code .waypoint")).toBeElementsArrayOfSize(shown);
    await $("#rows").$("button=Show").click(); // It is still folded.
    // Nothing is marked once the marked line is gone, also after another change.
    await $('[data-line="1"] b').click();
    await change(before);
    await expect($(".row.marked")).not.toExist();
    await change(`// One\n${before}`);
    await expect($("#rows")).toHaveText(expect.stringContaining("// One"));
    await expect($(".row.marked")).not.toExist();
    await change(before);
    await expect($("#rows")).not.toHaveText(expect.stringContaining("// One"));
  });

  it("goes to a definition and back", async () => {
    await expect($("#keys")).toHaveText(expect.stringMatching(/-click a name to go to its definition.*to go back/s));
    // Line 6 calls `add`, which line 1 defines. The driver can't hold a key while it clicks.
    await browser.execute(() => {
      const call = [...document.querySelectorAll('[data-line="6"] code span')].find((it) => it.textContent!.trim() === "add")!;
      const { left, top, height } = call.getBoundingClientRect();
      const [clientX, clientY] = [left + 4, top + height / 2];
      call.dispatchEvent(new MouseEvent("click", { bubbles: true, clientX, clientY, metaKey: true, ctrlKey: true }));
    });
    await expect($(".row.marked")).toHaveAttribute("data-line", "1");
    await $("#back").click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "6");
    // By selecting the name.
    await browser.execute(() => {
      const call = [...document.querySelectorAll('[data-line="6"] code span')].find((it) => it.textContent!.trim() === "add")!;
      getSelection()!.selectAllChildren(call);
      const { left: clientX, top: clientY } = call.getBoundingClientRect();
      call.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, clientX, clientY }));
    });
    await expect($("#define")).toBeDisplayed();
    await browser.saveScreenshot("e2e/output/define.png");
    const file = join(process.env.KNOW_WHY_E2E!, "shop/src/lib.rs");
    const before = readFileSync(file, "utf8");
    writeFileSync(file, `${before}\nmod more {\n    fn add() {}\n}\n`);
    await $("#define").click();
    await expect($$("#choices .choice")).toBeElementsArrayOfSize(2);
    await browser.saveScreenshot("e2e/output/definitions.png");
    await $("#choices").$("button*=lib.rs:10").click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "10");
    writeFileSync(file, before);
    await $("#back").click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "6");
  });

  it("shows lines as a diagram", async () => {
    await $('[data-line="1"] b').click();
    await $("#explain").click();
    await browser.saveScreenshot("e2e/output/asking.png");
    await lookAt("asking");
    await $("#asking").$("button=Diagram").click();
    await expect($$(".thread .step")).toBeElementsArrayOfSize(10);
    await expect($(".thread .names:last-child")).toHaveText(expect.stringContaining("Database"));
    await browser.saveScreenshot("e2e/output/sequence.png");
    // Also with little room for the code. What doesn't fit can be scrolled to.
    await browser.execute(() => document.documentElement.style.setProperty("--lesson", "62vw"));
    await browser.saveScreenshot("e2e/output/sequence-narrow.png");
    await browser.execute(() => document.documentElement.style.removeProperty("--lesson"));
    await $(".thread a.step.last").click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "3");
  });

  it("draws a diagram in the chat", async () => {
    await $("#reply").setValue("draw it");
    await $("#say .send").click();
    await expect($$("#talk .step")).toBeElementsArrayOfSize(10);
    await browser.saveScreenshot("e2e/output/chat-diagram.png");
  });

  it("shows the steps and questions on a map of the file", async () => {
    const file = join(process.env.KNOW_WHY_E2E!, "shop/src/lib.rs");
    const before = readFileSync(file, "utf8");
    writeFileSync(file, `${before}\n${readFileSync("crates/tutor-core/src/diagram.rs", "utf8")}`);
    await $("#talk a.file").click();
    await expect($('[data-line="100"]')).toExist(); // The longer file is open now.
    await expect($("#map .step")).toHaveText("1");
    await expect($$("#map .question")).toBeElementsArrayOfSize(3);
    await $$("#map .question")[2]!.click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "7");
    await $("#map-shape").click(); // The middle of the file.
    await browser.waitUntil(() => browser.execute(() => document.querySelector("#code")!.scrollTop > 1000));
    await browser.waitUntil(() => browser.execute(() => parseFloat(document.querySelector<HTMLElement>("#map-view")!.style.top) > 100));
    await browser.saveScreenshot("e2e/output/map-middle.png");
    await $("#map .step").click();
    await expect($(".row.marked")).toHaveAttribute("data-line", "2");
    await browser.saveScreenshot("e2e/output/map.png");
    await lookAt("map");
    writeFileSync(file, before);
    await $("#talk a.file").click();
  });

  it("compares lines with another way, and hands the choice to a coding agent", async () => {
    const before = await $$(".thread").length;
    await $('[data-line="2"] b').click();
    await $("#explain").click();
    await expect($("#asking").$("button=Another way")).not.toExist(); // First they learn what it does.
    await $("#asking").$("button=Summarize").click();
    await expect($('[data-line="2"] + .thread .you')).toHaveText("Summarize these lines");
    await $('[data-line="2"] + .thread').$("button=Another way").click();
    const box = $(".thread:has(.wish:not([hidden]), .compared)"); // Its line moves when the file changes.
    await expect(box.$(".reply")).not.toBeDisplayed();
    await box.$(".wish textarea").setValue("I assumed that the till hears of it");
    await browser.saveScreenshot("e2e/output/another-way-ask.png");
    await lookAt("another-way-ask");
    await box.$("button=Compare").click();
    await expect(box.$("button=Choose B")).toBeDisplayed();
    await expect(box.$(".compared .you")).toHaveText("Another way: I assumed that the till hears of it");
    await expect(box.$(".language-diff")).not.toBeDisplayed();
    await browser.saveScreenshot("e2e/output/another-way.png");
    await lookAt("another-way");

    // Keeping the code as it is ends it, and they can still change their mind.
    await box.$("button=Keep A").click();
    await expect(box.$("button=Choose B")).not.toBeDisplayed();
    await expect(box.$(".compared table")).not.toBeDisplayed();
    await browser.saveScreenshot("e2e/output/another-way-kept.png");
    await box.$("summary=You kept today’s code").click();
    await box.$("button=Choose B").click();
    await box.$(".reason").setValue("A customer shouldn’t wait");
    await browser.saveScreenshot("e2e/output/another-way-chosen.png");
    await lookAt("another-way-chosen");
    await box.$("summary=Read the prompt for your coding agent").click();
    const prompt = box.$(".hand pre");
    for (const part of ["I choose B", "A customer shouldn’t wait", "+    a.checked_add(b)"]) {
      await expect(prompt).toHaveText(expect.stringContaining(part));
    }
    await box.$(".hand > button").click();
    await expect(box.$(".hand > button")).toHaveText(expect.stringMatching(/^(Copied|Selected)/));

    // Their agent changes the file, and the choice is still there.
    const file = join(process.env.KNOW_WHY_E2E!, "shop/src/lib.rs");
    const old = readFileSync(file, "utf8");
    const comeBack = () => browser.execute(() => void dispatchEvent(new Event("focus")));
    writeFileSync(file, `// New\n${old}`);
    await comeBack();
    await expect($("#rows")).toHaveText(expect.stringContaining("// New"));
    await expect(box.$("button=Choose B")).toHaveAttribute("aria-pressed", "true");
    await expect(box.$(".reason")).toHaveValue("A customer shouldn’t wait");
    writeFileSync(file, old);
    await comeBack();
    await expect($("#rows")).not.toHaveText(expect.stringContaining("// New"));

    // Another request that they stop leaves this comparison, and the page says which one the buttons are about.
    await box.$("button=Try a different one").click();
    await box.$(".wish textarea").setValue("wait");
    await box.$("button=Compare").click();
    await box.$(".working button").click();
    await expect(box.$(".older")).toBeDisplayed();
    await expect(box.$("button=Choose B")).toHaveAttribute("aria-pressed", "true");
    await box.$(".older").scrollIntoView({ block: "center" });
    await browser.saveScreenshot("e2e/output/another-way-older.png");
    await lookAt("another-way-older");
    await box.$("button=Remove").click();
    await expect($$(".thread")).toBeElementsArrayOfSize(before);
    await $("#talk a.file").click();
  });

  it("does an experiment in the lab", async () => {
    await $("#to-lab").click();
    await expect($$("#talk .topics button")).toBeElementsArrayOfSize(3);
    await $("#talk .topics").$("button*=too large").click();
    await expect($("#say")).not.toBeDisplayed();
    await expect($("#lab-topic")).toHaveValue(expect.stringContaining("What if `add` said"));
    await $("#lab-guess").setValue("It starts again at 0");
    await browser.saveScreenshot("e2e/output/lab-form.png");
    await lookAt("lab-form");
    await $("#experiment .primary").click();
    await expect($("#experiment")).not.toBeDisplayed();
    await expect($("#say")).toBeDisplayed();
    await expect($("#talk .language-diff .removed")).toHaveText(expect.stringContaining("a + b"));
    await expect($$("#talk .topics .done")).toBeElementsArrayOfSize(1);
    await expect($("#talk")).toHaveText(expect.stringContaining("My guess: It starts again at 0"));
    await browser.saveScreenshot("e2e/output/lab.png");
    await browser.execute(() => document.querySelector("#talk .topics")!.scrollIntoView());
    await lookAt("lab");
    await $("#talk .topics .own").click();
    await expect($("#lab-topic")).toHaveValue("");
    await expect($("#lab-guess")).toHaveValue("");
    // The form doesn't cover the list of lessons, and doesn't follow to another lesson.
    await $("#place").click();
    await expect($("#experiment")).not.toBeDisplayed();
    await $("#lessons li:nth-child(2) button").click();
    await expect($("#say")).toBeDisplayed();
    await expect($("#experiment")).not.toBeDisplayed();
    await $("#place").click();
    await $("#lessons li:first-child button").click();
    await expect($("#talk h1")).toHaveText("What does add do?");
  });

  it("writes the lesson again", async () => {
    await $("#rebuild").click();
    await expect($("#rebuild-lesson b")).toHaveText("Lesson 1: What does add do?");
    await browser.saveScreenshot("e2e/output/rebuild.png");
    await $("#rebuild-lesson").click();
    await browser.waitUntil(async () => (await $$("#talk .you").length) === 1);
    await expect($("#talk h1")).toHaveText("What does add do?");
    await expect($("#where")).toHaveText("Lesson 1 of 3");
    await $("#talk a.file").click();
    await expect($(".row.marked")).toExist();
    await expect($$(".thread")).toBeElementsArrayOfSize(3); // The questions stay.
  });

  it("starts the course again", async () => {
    await $("#rebuild").click();
    await $("#rebuild-course").click();
    await expect($("#where")).toHaveText("Lesson 1 of 2");
    await expect($("#talk h1")).toHaveText("What does add do?");
    await expect($("#ahead")).toHaveText("Lesson 2 is ready");
  });
});
