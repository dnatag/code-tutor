// Runs the real app, with a scripted agent in place of a coding agent. See AGENTS.md.
import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dirname, "..");
const output = join(import.meta.dirname, "output");
const suffix = process.platform === "win32" ? ".exe" : "";
const built = (name: string) => join(root, "target/debug", name + suffix);

// Every run gets a new folder. The test workers load this file too, and find it in the environment.
const run = (process.env.CODE_TUTOR_E2E ??= mkdtempSync(join(tmpdir(), "code-tutor-e2e-")));

const app = (spec: string, ...args: string[]) => ({
  browserName: "tauri",
  "tauri:options": { application: built("code-tutor"), args },
  "wdio:specs": [join(import.meta.dirname, `${spec}.spec.ts`)],
});

/** Leaves a branch with one commit and some uncommitted work, as a coding agent would. */
function changeTill() {
  const till = join(run, "till");
  const identity = ["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "core.autocrlf=false"];
  const git = (...args: string[]) => execFileSync("git", [...identity, ...args], { cwd: till });
  const commit = (message: string) => {
    git("add", "--all");
    git("commit", "--quiet", "--no-gpg-sign", "--message", message);
  };
  git("init", "--quiet", "--initial-branch=main");
  commit("Start");
  git("switch", "--quiet", "--create", "large-sums");
  const file = join(till, "src/lib.rs");
  writeFileSync(file, readFileSync(file, "utf8").replace("a + b", "a.saturating_add(b)"));
  commit("Stop at the largest number");
  writeFileSync(join(till, "src/receipt.rs"), 'pub fn print(total: u8) {\n    println!("{total}");\n}\n');
}

export const config: WebdriverIO.Config = {
  runner: "local",
  maxInstances: 1,
  services: [
    [
      "@wdio/tauri-service",
      {
        env: {
          CODE_TUTOR_AGENT: built("scripted-agent"),
          CODE_TUTOR_STATE: join(run, "state"),
          CODE_TUTOR_NOTES: join(run, "notes"),
          CODE_TUTOR_LANGUAGE: "en", // Whatever the computer is set to.
        },
      },
    ],
  ],
  // In this order: the second one continues the course that the first one started.
  capabilities: [app("course", join(run, "shop")), app("home"), app("change", join(run, "till")), app("language")],
  logLevel: "error",
  outputDir: join(output, "logs"),
  waitforTimeout: 15_000,
  framework: "mocha",
  mochaOpts: { ui: "bdd", timeout: 60_000 },
  reporters: ["spec"],

  onPrepare() {
    mkdirSync(output, { recursive: true });
    for (const project of ["shop", "till"]) cpSync(join(import.meta.dirname, "shop"), join(run, project), { recursive: true });
    changeTill();
  },
  // Choosing the only window stops the service from looking for the active one before every command. That question gets
  // no answer when the page is just being loaded again, and then the service waits 30 s, longer than a test does.
  async before() {
    await browser.switchToWindow(await browser.getWindowHandle());
  },
  async afterTest(test, _context, { passed }) {
    const name = test.title.replaceAll(/\W+/g, "-");
    await browser.saveScreenshot(join(output, `${passed ? "" : "FAILED-"}${name}.png`));
  },
};
