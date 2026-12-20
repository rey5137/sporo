# 27 — AI and Cost Control

**Covers:** how AI calls are budgeted, cached and kept off the season's critical path, and how cost is reported.
**Read when:** working on the AI proposer, the budget, or `sporo cost`.
**Owns:** `R-AI-*`. From MVP 2; MVP 0 and MVP 1 use no AI.

---

AI calls are cheap next to the builder's time and the CPU, so the controls stay simple. The main rule: a season never
waits for the AI.

**R-AI-01** `MVP2` **One hard cap per month,** plus an optional cap per night. Before each call the proposer estimates
the tokens and reserves the money (`engine/26` R-SCL-03). If the call could pass a cap, it is refused and recorded, and
the child is made without AI.

**R-AI-02** `MVP2` **Never pay twice.** Answers are cached by the hash of the prompt, the model, its settings and a
sample number, and stored before use (INV-6, `engine/24` R-DET-05).

**R-AI-03** `MVP2` **Never wait.** AI children join the first season after their answer arrives. If no answer came, the
season goes on without them (D-7).

**R-AI-04** `MVP2` **AI share.** The AI share of children is set in `breed` (default 30%). With a population of 20, a
lower share gives only one or two AI children a night, too few to see progress.

**R-AI-05** `MVP2` **Shared context first.** The habitat, the types and the examples come first in the prompt, so prompt
caching can reuse them. The prompt never holds raw customer data (`engine/25` §1).

**R-AI-06** `MVP2` **Stop when stuck.** If a niche has no gain for a set number of seasons, AI is paused for that niche;
a reheat can turn it back on.

**R-AI-07** `Later` **Batches.** Plain API calls first. A batch API (about half the price, can stack with prompt
caching, but can take up to 24 hours and requests can expire) is used once there are hundreds of calls a night.

**R-AI-08** `Later` **Clear bill.** `sporo cost` shows money and CPU per niche, per season and per fossil.
