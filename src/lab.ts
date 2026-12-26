// The lab: the learner changes something in the code, on paper, and guesses first. The agent suggests experiments as
// buttons in the chat. The form takes the place of the reply box, because the code has to stay in view, and the chat is
// drawn again too often to hold what they type.
import { api } from "./api";
import { openLesson } from "./course";
import { $, report } from "./dom";

const form = $<HTMLFormElement>("experiment");
const topic = $<HTMLTextAreaElement>("lab-topic");
const guess = $<HTMLTextAreaElement>("lab-guess");

function begin(chosen: string) {
  // Opening the same one again keeps what they have typed.
  if (chosen !== topic.value) guess.value = "";
  topic.value = chosen;
  form.hidden = false;
  (chosen ? guess : topic).focus();
}

export function connectLab() {
  $("to-lab").onclick = () => api.labTopics(openLesson()!).catch(report);
  $("talk").addEventListener("click", (event) => {
    const button = (event.target as Element).closest<HTMLElement>("[data-topic]");
    if (button) begin(button.dataset.topic!);
  });
  $("leave-lab").onclick = () => (form.hidden = true);
  form.onsubmit = async (event) => {
    event.preventDefault();
    const start = form.querySelector<HTMLButtonElement>("[type=submit]")!;
    start.disabled = true;
    try {
      await api.lab(openLesson()!, topic.value, guess.value);
      form.reset();
      form.hidden = true;
    } catch (error) {
      report(error); // The form stays, with what they wrote.
    }
    start.disabled = false;
  };
}
