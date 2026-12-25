# Add a language

code-tutor speaks English, Simplified Chinese and Traditional Chinese. Another language is welcome as a pull request from somebody who speaks it well. It takes one file of texts, one paragraph for the agents, and a few lines that connect them. In these steps, the language is German, with the tag `de`.

Languages that are written from right to left, such as Arabic, also need a mirrored page. Nobody has done that yet, so please open an issue first.

## 1. Tell the agents how to write it

In `crates/tutor-core/src/language.rs`:

- Add the language to `enum Language`, with its tag: `#[serde(rename = "de")] German`.
- Add the computer settings that mean it to `for_locale`, and one of them to the test `follows_the_computer`.
- Write its paragraph for `rules`. The Chinese one is a good start. It says how to address the learner, that words the app reads stay in English, how long a lesson is in this language, and what the parts of a lesson are called.
- Write its line for `reminder`.

The compiler points out what is missing, also in `crates/tutor-tests/tests/installed_agents.rs`, which needs a beginner's words in your language. `cargo test` then writes the new tag into `src/bindings/Language.ts`.

## 2. Translate the page

- Copy `src/text/en.ts` to `src/text/de.ts`. Leave out its types and `satisfies`, and declare it as `export const de: Texts = {…}`, as `zh-Hans.ts` does.
- Translate what the learner would say and not word by word. A text that needs a number or a name is a function, so the order of the words and the plural are yours to choose.
- `lessonParts` needs the names from step 1, in small letters. The page finds these parts by their names.
- Add it to `languages` in `src/text.ts`. The menu shows every language in that list.

`npm run build` fails while a text is missing.

Three kinds of text in the English file are also what the app saves, so the other languages have a table for them: `Doing`, `Reason` and `Action`. Messages from Git, the system or an agent are shown as they arrive.

Also add the language to the lists in `README.md` and at the top of this page, and the tag to `src-tauri/Info.plist`. macOS then uses the language in its own windows, such as the one for choosing a folder.

## 3. Look at it

- Its characters may need other fonts: see `--chinese` in `src/styles.css`.
- Run `cargo test`, `npm test` and `npm run e2e:build && npm run e2e`.
- Start the app with `CODE_TUTOR_LANGUAGE=de`, and with `CODE_TUTOR_STATE` and `CODE_TUTOR_NOTES` set to empty folders so that your own lessons stay out of it. Look at every page, also in the smallest window.
- Teach yourself two lessons about a project that you know. Read them as a beginner would: do they sound like a person who speaks your language, or like a translation?

In the pull request, say which agent and model wrote these lessons, and add one of them.
