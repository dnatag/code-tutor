//! The languages that somebody can use the app and learn in. What agents are told stays in English, and only says which
//! language to write in. `docs/add-a-language.md` says how to add one.

use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::Action;
use crate::{Error, Result};

const FILE: &str = "language.txt";

/// Saved and shown to the page by its usual tag, which is also what `lang` needs in HTML.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "zh-Hans")]
    SimplifiedChinese,
    #[serde(rename = "zh-Hant")]
    TraditionalChinese,
}

/// The words that the app looks for stay in English, with the same signs around them.
const SIMPLIFIED_CHINESE: &str = "Write everything that the learner reads in Simplified Chinese: lessons, answers, the questions \
    and reasons in a `course` block, the ideas after `IDEA:`, the text in diagrams, and corrections. This holds also \
    when they write in another language. These instructions and their examples are in English only for you. Don't \
    translate English sentences: think about what to say, and say it as a friendly Chinese senior would explain it to a \
    friend. Use short sentences, everyday words and 你, and full-width punctuation in Chinese text.\n\n\
    - Code, file names and the names of languages and tools stay as they are. Quote the words on buttons and in messages \
    exactly as the project has them. For a technical idea, use the usual Chinese term, and when it is new to the learner, \
    add the English word in brackets the first time, such as 事务 (transaction).\n\
    - A limit in words counts Chinese characters at 5 for 3: 350 words are about 580 characters. A limit of a few words, \
    such as in a diagram, is about twice as many characters.\n\
    - A lesson's heading keeps its form, such as `# Lesson 2: 工人怎样处理一张照片？`, because the app removes the \
    beginning. The names of its parts are 开始之前, 现在的位置, 一句话概括, 整体图, 跟着走一遍, 要记住的一点, \
    你可能没注意到的决定, 留到以后 and 想一想. In a lesson about a change, they are 一句话概括, 怎样实现, 以前和现在, \
    替你做的决定, 万一有错, 审查前先看这里 and 想一想.\n\
    - The app reads some words, so write these exactly as you were told, in English and with the plain signs `|` and `:`: \
    `course`, the angles such as `Main path` and `Hard to change`, `after`, `MORE:`, `IDEA:`, `SAYS:`, \
    `WRONG BECAUSE:`, `INSTEAD:`, `ALL RIGHT`, `ACCEPT`, `REJECT`, and everything in Mermaid besides the text that is \
    shown. After `SAYS:`, copy the words as they stand.";

/// The same for Traditional Chinese. Taiwan has its own words for software, so other characters alone aren't enough.
const TRADITIONAL_CHINESE: &str = "Write everything that the learner reads in Traditional Chinese: lessons, answers, the questions \
    and reasons in a `course` block, the ideas after `IDEA:`, the text in diagrams, and corrections. This holds also \
    when they write in another language. These instructions and their examples are in English only for you. Don't \
    translate English sentences: think about what to say, and say it as a friendly senior from Taiwan would explain it to \
    a friend. Use short sentences, everyday words and 你, and full-width punctuation in Chinese text, with 「」 as \
    quotation marks. Use the words for software that are usual in Taiwan, such as 程式碼, 專案, 檔案, 資料夾, 函式, 變數, 儲存 and 預設, and not the terms of \
    the mainland in other characters.\n\n\
    - Code, file names and the names of languages and tools stay as they are. Quote the words on buttons and in messages \
    exactly as the project has them. For a technical idea, use the usual Chinese term, and when it is new to the learner, \
    add the English word in brackets the first time, such as 交易 (transaction).\n\
    - A limit in words counts Chinese characters at 5 for 3: 350 words are about 580 characters. A limit of a few words, \
    such as in a diagram, is about twice as many characters.\n\
    - A lesson's heading keeps its form, such as `# Lesson 2: 工人怎麼處理一張照片？`, because the app removes the \
    beginning. The names of its parts are 開始之前, 現在的位置, 一句話概括, 整體圖, 跟著走一遍, 要記住的一點, \
    你可能沒注意到的決定, 留到以後 and 想一想. In a lesson about a change, they are 一句話概括, 怎麼做到的, 以前和現在, \
    替你做的決定, 萬一有錯, 審查前先看這裡 and 想一想.\n\
    - The app reads some words, so write these exactly as you were told, in English and with the plain signs `|` and `:`: \
    `course`, the angles such as `Main path` and `Hard to change`, `after`, `MORE:`, `IDEA:`, `SAYS:`, \
    `WRONG BECAUSE:`, `INSTEAD:`, `ALL RIGHT`, `ACCEPT`, `REJECT`, and everything in Mermaid besides the text that is \
    shown. After `SAYS:`, copy the words as they stand.";

impl Language {
    /// The language for a computer that is set to `locale`, such as `zh-Hans-CN` or `en_US.UTF-8`. Chinese without a
    /// script is Traditional where people write that.
    pub fn for_locale(locale: &str) -> Self {
        let locale = locale.to_ascii_lowercase();
        let parts: Vec<_> = locale.split(['-', '_', '.']).collect();
        let has = |names: &[&str]| names.iter().any(|name| parts.contains(name));
        match parts[0] {
            "zh" if !has(&["hans"]) && has(&["hant", "tw", "hk", "mo"]) => Self::TraditionalChinese,
            "zh" => Self::SimplifiedChinese,
            _ => Self::English,
        }
    }

    /// The language that the learner chose. None when they haven't, or when nobody can tell: the app then follows the
    /// computer, because a language is no reason to keep them from their lessons.
    pub async fn read(state: &Path) -> Option<Self> {
        let tag = tokio::fs::read_to_string(state.join(FILE)).await.ok()?;
        serde_json::from_value(tag.trim().into()).ok()
    }

    /// Saves it as the learner's choice.
    pub async fn write(self, state: &Path) -> Result<()> {
        let tag = serde_json::to_value(self).expect("a language is saved as its tag");
        let action = Action::SaveLanguage;
        tokio::fs::create_dir_all(state).await.map_err(Error::io(action))?;
        tokio::fs::write(state.join(FILE), tag.as_str().unwrap_or_default()).await.map_err(Error::io(action))
    }

    /// What an agent is told about it at the start of a session. None for the language of the instructions.
    pub(crate) fn rules(self) -> Option<&'static str> {
        match self {
            Self::English => None,
            Self::SimplifiedChinese => Some(SIMPLIFIED_CHINESE),
            Self::TraditionalChinese => Some(TRADITIONAL_CHINESE),
        }
    }

    /// One line for the checklist of weaker models, which follow best what they read last.
    pub(crate) fn reminder(self) -> Option<&'static str> {
        match self {
            Self::English => None,
            Self::SimplifiedChinese => Some(
                "- Everything that the learner reads is in natural Simplified Chinese, and the words that the app reads \
                 are in English.",
            ),
            Self::TraditionalChinese => Some(
                "- Everything that the learner reads is in natural Traditional Chinese with the words that are usual in \
                 Taiwan, and the words that the app reads are in English.",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_computer() {
        for locale in ["zh-Hans-CN", "zh_CN.UTF-8", "zh-Hans-HK", "zh-SG", "ZH"] {
            assert_eq!(Language::for_locale(locale), Language::SimplifiedChinese, "{locale}");
        }
        for locale in ["zh-Hant-TW", "zh_TW.UTF-8", "zh-HK", "zh-MO", "zh-Hant"] {
            assert_eq!(Language::for_locale(locale), Language::TraditionalChinese, "{locale}");
        }
        for locale in ["en-US", "de-DE", "C", "", "zha"] {
            assert_eq!(Language::for_locale(locale), Language::English, "{locale}");
        }
    }

    #[tokio::test]
    async fn is_read_back_as_it_was_saved() {
        let folder = tempfile::tempdir().unwrap();
        let state = folder.path().join("state");
        assert_eq!(Language::read(&state).await, None);
        Language::SimplifiedChinese.write(&state).await.unwrap();
        assert_eq!(std::fs::read_to_string(state.join(FILE)).unwrap(), "zh-Hans");
        assert_eq!(Language::read(&state).await, Some(Language::SimplifiedChinese));
        std::fs::write(state.join(FILE), "tlh").unwrap();
        assert_eq!(Language::read(&state).await, None);
    }
}
