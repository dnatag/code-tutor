import pierreDark from "@pierre/theme/pierre-dark";
import pierreLight from "@pierre/theme/pierre-light";
import { createHighlighterCore, type LanguageInput, type ThemeRegistrationAny } from "shiki/core";
import { createJavaScriptRegexEngine } from "shiki/engine/javascript";
import { make } from "./dom";

const LANGUAGES: Record<string, LanguageInput> = {
  bash: () => import("shiki/langs/bash.mjs"),
  c: () => import("shiki/langs/c.mjs"),
  cpp: () => import("shiki/langs/cpp.mjs"),
  csharp: () => import("shiki/langs/csharp.mjs"),
  css: () => import("shiki/langs/css.mjs"),
  go: () => import("shiki/langs/go.mjs"),
  html: () => import("shiki/langs/html.mjs"),
  java: () => import("shiki/langs/java.mjs"),
  javascript: () => import("shiki/langs/javascript.mjs"),
  json: () => import("shiki/langs/json.mjs"),
  jsonc: () => import("shiki/langs/jsonc.mjs"),
  jsx: () => import("shiki/langs/jsx.mjs"),
  kotlin: () => import("shiki/langs/kotlin.mjs"),
  markdown: () => import("shiki/langs/markdown.mjs"),
  php: () => import("shiki/langs/php.mjs"),
  proto: () => import("shiki/langs/proto.mjs"),
  python: () => import("shiki/langs/python.mjs"),
  ruby: () => import("shiki/langs/ruby.mjs"),
  rust: () => import("shiki/langs/rust.mjs"),
  sql: () => import("shiki/langs/sql.mjs"),
  svelte: () => import("shiki/langs/svelte.mjs"),
  swift: () => import("shiki/langs/swift.mjs"),
  toml: () => import("shiki/langs/toml.mjs"),
  tsx: () => import("shiki/langs/tsx.mjs"),
  typescript: () => import("shiki/langs/typescript.mjs"),
  vue: () => import("shiki/langs/vue.mjs"),
  yaml: () => import("shiki/langs/yaml.mjs"),
};
const BY_EXTENSION: Record<string, string> = {
  sh: "bash", zsh: "bash", h: "c", cc: "cpp", hpp: "cpp", cs: "csharp", htm: "html", js: "javascript",
  cjs: "javascript", mjs: "javascript", kt: "kotlin", md: "markdown", py: "python", rb: "ruby", rs: "rust",
  ts: "typescript", mts: "typescript", yml: "yaml",
};

const highlighter = createHighlighterCore({
  themes: [pierreLight as ThemeRegistrationAny, pierreDark as ThemeRegistrationAny],
  langs: [],
  engine: createJavaScriptRegexEngine({ forgiving: true }),
});

export function languageOf(path: string): string | null {
  const extension = path.split(".").at(-1)!.toLowerCase();
  const language = BY_EXTENSION[extension] ?? extension;
  return Object.hasOwn(LANGUAGES, language) ? language : null;
}

/** The coloured pieces of each line, or null for a language we don't know. */
export async function highlight(path: string, lines: string[]): Promise<HTMLElement[][] | null> {
  const language = languageOf(path);
  if (!language) return null;
  const ready = await highlighter;
  await ready.loadLanguage(LANGUAGES[language]!);
  const { tokens } = ready.codeToTokens(lines.join("\n"), {
    lang: language,
    themes: { light: pierreLight.name!, dark: pierreDark.name! },
    defaultColor: false,
  });
  return tokens.map((line) =>
    line.map((token) => {
      const piece = make("span", "", token.content);
      // Set one by one, because the content security policy forbids style attributes.
      for (const [name, value] of Object.entries(token.htmlStyle ?? {})) piece.style.setProperty(name, value);
      return piece;
    }),
  );
}
