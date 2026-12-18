---
name: fini-documentation
description: "How the agent changes Fini documentation: read the doc rules (where each kind of doc lives in docs/, the STE writing rules, one place per topic, ASCII trees for architecture, mermaid only for complex algorithms), get approval for new doc files, and check the links. Use before adding, moving, or changing any doc, spec, README, ADR, glossary entry, or architecture page in the Fini repo."
---

# Fini documentation

Use this skill before you add, move or change documentation in this repo. The
rules are in `docs/documentation.md`; the STE rules are in `docs/naming.md`.

1. Read `docs/documentation.md` and `docs/naming.md`.
2. Classify the topic with "Where documents go" before you choose a file.
   Read the candidate document's title and purpose. General rules about code
   structure belong in `code-design.md`. A component's states, commands and
   start or stop behavior belong in that component's architecture document.
   Use the file whose declared scope matches the topic, then link from others.
   If no existing document fits, keep the proposed text in local task storage
   and get the owner's decision before you add a file. A restriction on new
   files does not extend the scope of an existing document.
   Complete the STE and glossary checks before you propose a filename.
   Propose only names whose words passed those checks. Keep unchecked names
   out of recommendations. If verification is blocked, report that limit
   without presenting an unchecked name as a solution.
3. When you change a README or a companion spec next to the code, move its
   content to the right place in `docs/`, delete it from the code tree, and
   update the links to it.
4. Before you make a new document file or add a glossary term, get the
   approval of the project owner ("Approval"). Change an ADR only while you
   discuss a plan with the project owner.
5. Check:
   - The text follows "Target design" in `docs/documentation.md`.
   - Every link in the changed documents goes to a file that exists.
   - No document repeats a topic that has its own place.
   - Before review, follow "Before Ready for Review" in `docs/documentation.md`.
