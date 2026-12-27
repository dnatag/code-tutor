// Takes the pictures for the README, of real lessons about this project. Asks a real model, so it isn't a test.
// Run it with `npm run e2e:build && npm run pictures`. The pictures arrive in e2e/output/pictures.
// KNOW_WHY_CHANGE is the commit for the lesson about a change, and KNOW_WHY_TRY the agent. For the README, cut off
// the empty strip at the bottom: cwebp -q 85 -crop 0 0 2720 1856 -resize 1800 0 steps.png -o docs/pictures/steps.webp
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { config as tests } from "./wdio.conf";

const root = join(import.meta.dirname, "..");
const run = (process.env.KNOW_WHY_PICTURES ??= mkdtempSync(join(tmpdir(), "know-why-pictures-")));
/** The commit that the lesson about a change is about. */
const change = process.env.KNOW_WHY_CHANGE ?? "HEAD";
const agent = process.env.KNOW_WHY_TRY ?? "claude";
const project = join(run, "know-why");

const app = {
  browserName: "tauri",
  "tauri:options": { application: join(root, "target/debug/know-why"), args: [project] },
  "wdio:specs": [join(import.meta.dirname, "pictures.ts")],
};

export const config: WebdriverIO.Config = {
  ...tests,
  services: [
    ["@wdio/tauri-service", { env: { KNOW_WHY_STATE: join(run, "state"), KNOW_WHY_NOTES: join(run, "notes"), KNOW_WHY_LANGUAGE: "en" } }],
  ],
  capabilities: [app],
  mochaOpts: { ui: "bdd", timeout: 15 * 60_000, bail: true },
  // In place of what the tests prepare. A copy, so that no picture shows anybody's own folders or lessons.
  onPrepare() {
    for (const folder of ["state", "notes"]) mkdirSync(join(run, folder), { recursive: true });
    mkdirSync(join(import.meta.dirname, "output/pictures"), { recursive: true });
    writeFileSync(join(run, "state/agents.toml"), `default = "${agent}"\n`);
    writeFileSync(join(run, "notes/background.txt"), "Knows well: Java, SQL\nKnows a bit: TypeScript\nNew to them: Rust\n");
    const commit = execFileSync("git", ["rev-parse", change], { cwd: root, encoding: "utf8" }).trim();
    mkdirSync(project);
    const git = (...args: string[]) => execFileSync("git", args, { cwd: project });
    git("init", "--quiet", "--initial-branch=main");
    git("fetch", "--quiet", root, commit); // Only this commit: other branches would be offered as changes too.
    git("switch", "--quiet", "--create", "whole-picture", commit);
    git("branch", "main", `${commit}~1`);
  },
  afterTest: undefined,
};
