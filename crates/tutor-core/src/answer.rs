use crate::course::{self, Outline};

/// Joins what the agent said in one turn, leaving out short remarks made between tool calls.
#[derive(Debug, Default)]
pub(crate) struct Answer {
    parts: Vec<Part>,
    /// Whether a tool ran since the last text, so that the next text starts a new part.
    interrupted: bool,
    /// Whether no more text will come.
    finished: bool,
}

#[derive(Debug)]
struct Part {
    message: Option<String>,
    text: String,
    remark: bool,
}

/// Text before a tool call that is shorter than this is about the work, not part of the answer.
const REMARK_LENGTH: usize = 300;

impl Answer {
    pub fn add(&mut self, message: Option<String>, text: &str) {
        match self.parts.last_mut() {
            Some(last) if !self.interrupted && last.message == message => last.text.push_str(text),
            _ => self.parts.push(Part { message, text: text.to_owned(), remark: false }),
        }
        self.interrupted = false;
    }

    pub fn tool_ran(&mut self) {
        if let Some(last) = self.parts.last_mut()
            && !self.interrupted
        {
            last.remark = last.text.len() < REMARK_LENGTH;
        }
        self.interrupted = true;
    }

    pub fn finish(&mut self) {
        self.finished = true;
    }

    /// Every part, with the text for the learner and the course in it.
    fn split(&self) -> impl DoubleEndedIterator<Item = (&Part, (String, Option<Outline>))> {
        let last = self.parts.len().saturating_sub(1);
        let split = move |(at, part): (usize, _)| {
            let part: &Part = part;
            (part, course::split(&part.text, self.finished || self.interrupted || at < last))
        };
        self.parts.iter().enumerate().map(split)
    }

    pub fn text(&self) -> String {
        let kept = self.split().filter(|(part, _)| !part.remark).map(|(_, (text, _))| text);
        kept.map(|text| text.trim().to_owned()).filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    /// The last course the agent gave. It may have done so in a remark before a tool call. A later block without
    /// lessons, such as one with only ideas, doesn't replace it.
    pub fn course(&self) -> Option<Outline> {
        let mut given: Vec<Outline> = self.split().rev().filter_map(|(_, (_, course))| course).collect();
        let at = given.iter().position(|course| !course.lessons.is_empty()).unwrap_or(0);
        (at < given.len()).then(|| given.swap_remove(at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_short_remarks_before_a_tool_call() {
        let mut answer = Answer::default();
        answer.add(Some("1".into()), "Let me ");
        answer.add(Some("1".into()), "look.");
        assert_eq!(answer.text(), "Let me look.");
        answer.tool_ran();
        answer.add(Some("2".into()), "The answer.");
        assert_eq!(answer.text(), "The answer.");
    }

    #[test]
    fn keeps_a_lesson_written_before_a_tool_call() {
        let mut answer = Answer::default();
        answer.add(None, &"A lesson. ".repeat(50));
        answer.tool_ran();
        answer.tool_ran();
        answer.add(None, "Your turn.");
        assert!(answer.text().starts_with("A lesson."));
        assert!(answer.text().ends_with("\n\nYour turn."));
    }

    #[test]
    fn finds_a_course_given_before_a_tool_call() {
        let mut answer = Answer::default();
        answer.add(None, "```course\nOne\nTwo\n```");
        answer.tool_ran();
        answer.add(None, "# Lesson 1");
        assert_eq!(answer.course().unwrap().lessons.len(), 2);
        assert_eq!(answer.text(), "# Lesson 1");
    }
}
