# Planning

Rules for a plan of work in Fini.

A plan is temporary task material. Before Ready for Review, follow the
[documentation cleanup rules](documentation.md#before-ready-for-review).
Keep approved design in its lasting document and verification evidence in
the PR description.

## Write
- Keep each plan and each doc short. Write one fact one time.
- Use plain words and the names in `naming.md` and `glossary.md`.
- Take every word first from Fini's code, docs and glossary; then from the best-practice source of the topic. Never make up a word.
- Start with the context: the problem, the result, how to check it.
- For each step, give the files it changes and how to run and check its behavior.
- Deliver a working version first. Use real app and CLI flows for evidence. Automated tests, CI and security-service status are not prerequisites for that stage.
- End with "Needs approval" and "Open questions".

## Choose a design
1. Use what Fini has first: its code, docs and patterns. Give the file and line.
2. Then use the way the library's own docs show it (for example, Loro).
3. Then use the best practice of large open-source projects with an open licence. Give two or more of them, each with its source.
- Do not make a new mechanism when one of these gives the result.
- A design does not follow a check. Do not add a custom check unless the project owner asks for it.
- Do not make up names, numbers, timers, limits, texts or screens. Put each new item under "Needs approval" with its source.

## Choose a source
Use a project as a source only when it is maintained and trusted:
- it has an open-source licence;
- it has several maintainers and code review, not one author (OpenSSF Scorecard checks "Contributors", "Code-Review");
- it has recent releases or commits (Scorecard "Maintained");
- an organization or known projects use it.
Stars alone do not show this. Do not recommend a project that only matches the task but has no such signs.

## Decide
- Work independent issues in parallel with workers. Decide obvious technical details from existing code, library guidance and the owner's standing decisions; record the reason without calling an agent choice a direct owner decision.
- Recover answers already given before asking. An unanswered repeat does not cancel an earlier answer.
- The project owner decides unresolved product choices. Ask independent questions together in one `clarify` call; ask sequentially only when the next question depends on an answer.
- Put the recommended option first and say why, with its source.
- Write a decision into the plan only after the owner gives it.
