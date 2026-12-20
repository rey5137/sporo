# 14 — Learner Mode

**Covers:** the mode for beginners: no surprise changes, levels that open organs one at a time, the winner card, plain
twins for the nature words, and short errors.
**Read when:** working on `sporo step`, the learner policy, levels or error messages.
**Owns:** `R-LRN-*`. Built in MVP 3.

---

Learner mode serves teachers and learners, the fourth audience of `SPEC.md` §0. It needs ready habitats, because a
learner writes no simulator. For a beginner, nothing changes unless the learner acts. A learner who changed nothing
sees the same program the next day.

**R-LRN-01** `MVP3` **No surprise changes.** No `sleep`, `metabolism` or `herd`. Each run goes step by step with a fixed
seed. A learner policy turns every automatic change into a question, such as "I removed rule X. All 12 checks still
pass. Keep it?"

**R-LRN-02** `MVP3` **Levels.** Level 1 has `habitat`, `seed`, `thrive` and `fossil`. Level 2 adds `pain`. Level 3 adds
`niches` and `temperature`. Level 4 opens the rest. A word used too early gives "`herd` opens at Level 4."

**R-LRN-03** `MVP3` **Winner card.** Every run shows the winner's genes, its score for each `thrive` line, and each check
as pass or fail.

**R-LRN-04** `MVP3` **Plain twins.** Each nature word has a plain word with the same meaning (`reference/90` §2). The
parser accepts both. Keywords may be shown translated.

**R-LRN-05** `MVP3` **Short errors.** What went wrong, which line and one fixed example, in 12 words or fewer: "Line 4:
`less` needs a name. Example: `less minutes_driven`."

**R-LRN-06** `MVP3` **`sporo step`** runs one step of a season at a time.

A first lesson: "Find the shortest path to 5 houses." Population 10, and the learner watches 3 rounds, one at a time.

Learner mode shows the plain word first; the reference docs show the nature word first (D-45).
