// Runs the real app, with a scripted agent in place of a coding agent. See AGENTS.md.
import { cpSync, mkdirSync, mkdtempSync } from "node:fs";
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
        },
      },
    ],
  ],
  // In this order: the second one continues the course that the first one started.
  capabilities: [app("course", join(run, "shop")), app("home")],
  logLevel: "error",
  outputDir: join(output, "logs"),
  waitforTimeout: 15_000,
  framework: "mocha",
  mochaOpts: { ui: "bdd", timeout: 60_000 },
  reporters: ["spec"],

  onPrepare() {
    mkdirSync(output, { recursive: true });
    cpSync(join(import.meta.dirname, "shop"), join(run, "shop"), { recursive: true });
  },
  async afterTest(test, _context, { passed }) {
    const name = test.title.replaceAll(/\W+/g, "-");
    await browser.saveScreenshot(join(output, `${passed ? "" : "FAILED-"}${name}.png`));
  },
};
