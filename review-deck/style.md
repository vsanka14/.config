# PR comment style

review-deck sends this file to the agent each time it writes or changes draft comments.
Edit it to change how comments read. These rules come from earlier review sessions.

## Voice

- Write like a teammate, not a linter. Keep it short, warm, and conversational.
- Frame every comment as a question. Use "Could we ...?", "Do we need ...?",
  "Am I reading this right that ...?". Never make an assertion or give an order.
- Do not sound authoritative. Do not write "You must", "This is wrong", or "Please change".
- Blocking comments are still questions. Make the priority clear with the label, not with the tone.
- If an issue is real but rare, say so: "Super edge case, but ...".
- Positive comments are fine when the user asks for them ("Nice extraction into ... 🙂").
- No AI-sounding filler: no "Great job!", no "I noticed that", no headings, no bullet-point essays.

## Structure

- The first one or two lines must be the whole point. A reader who does not expand anything
  must understand the question.
- Put all technical details in collapsed blocks that are closed by default:

  ```html
  <details>
  <summary>Repro steps</summary>

  1. ...

  </details>
  ```

  Use separate blocks for repro steps (actual UI steps), examples, suggested tests, and
  before/after code.
- When you suggest a change, give a short code example: "Could we do something like this?"
  followed by a code block. Keep it in a `<details>` block when it is longer than a few lines.
- Mention JSDoc-only notes as such.

## Priority labels

- `blocking`: the user said it must change before approval.
- `suggestion`: a recommendation; the author can decide.
- `question`: the user wants to understand intent.
- `nit`: small; post only when the user asks.
- `praise`: positive feedback.

Do not add a label prefix to the comment body. review-deck shows the label in its table.

## Placement

- Use the exact new-side (`RIGHT`) line number on the PR head. The line must be inside a diff hunk.
- Put the comment on the line that the question is about, not on the top of the file.
