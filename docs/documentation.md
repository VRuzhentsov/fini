# Documentation

How to write the Fini documents, and where each document is. Documents hold
the knowledge of the project; the skills in `.agents/skills/` hold only the
agent process and link to the documents.

## Where the rules are

- [`naming.md`](naming.md): the English that Fini uses (STE), the check of
  each word, and how to write a name.
- [`glossary.md`](glossary.md): what each word means.
- [`planning.md`](planning.md): how to write plans and decide independent questions.
- This file: where each kind of document goes, how to write it, and which
  changes need approval.
- The `dev` skill, "Use STE"
  ([`SKILL.md`](../.agents/skills/dev/SKILL.md)): the STE check of each
  diff before you commit.

## Where documents go

All documents are in `docs/`:

| Kind | Place |
|---|---|
| Architecture: the target design of a part of the app | `docs/architecture/<part>.md` (for example `communication.md`) |
| How code is shaped, in all parts of the app | `docs/architecture/code-design.md` |
| Data ownership and space-document storage | [`architecture/data.md`](architecture/data.md) |
| Code style rules, backend and frontend | [`code-style.md`](code-style.md) |
| Development guidelines: project map, design source, commands, repo automation, agent work | [`development.md`](development.md) |
| Test surfaces, test commands, how to write tests | [`testing.md`](testing.md); the e2e harness in [`e2e.md`](e2e.md) and [`e2e-android.md`](e2e-android.md) |
| Android development on a phone or emulator | [`android.md`](android.md) |
| Database access and schema migrations | [`db.md`](db.md) |
| CI targets | [`ci.md`](ci.md); the images in [`container.md`](container.md) |
| Release flow and version metadata | [`release.md`](release.md) |
| Decision records | `docs/adr/` — written only together with the project owner, while a plan is discussed |
| What a word means | `docs/glossary.md` |
| How Fini writes: STE, the check of each word, how names are formed | `docs/naming.md` |
| Temporary task plans, handoffs and work-in-progress patches | Local task storage outside the reviewed change; see "Before Ready for Review" |
| Rules for plans, design sources and decisions | [`planning.md`](planning.md) |

A README or a companion spec next to the code is an older form. When you
change one, move its content to the right place in `docs/`, delete it from the
code tree, and update the links to it. Do not start new docs next to code.

## Target design

Documentation defines the approved target design, not a description of the
current code. State responsibilities, boundaries, behavior contracts,
constraints and the reasons for design decisions.

Keep details that code or config already defines in that code or config.
Link to it instead of repeating field lists, event variants, function
signatures or control flow. Include a code detail only when it explains a
design rule or an external contract.

Keep differences between the target design and implementation explicit.
Record unfinished work and verification results in plans, handoffs or pull
requests. A gap in the code does not change the target design.

## Before Ready for Review

Keep the final PR diff limited to the change and its lasting documentation.
Complete these steps before marking the PR Ready for Review, and repeat
them for later updates to a PR that is already ready:

1. Put approved design decisions in the document that owns each topic.
2. Record verification results and remaining gaps in the PR description.
   Keep raw evidence, task plans, handoffs and temporary patches in local
   task storage outside the repository.
3. Remove task plans, handoffs and temporary patches from the final PR file
   diff. Keep previously merged historical documents outside this cleanup
   unless their removal is part of the requested change.
4. Update links to point to lasting documents or source, not removed task
   artifacts. Check that the code, target design, public contracts, PR title
   and PR description agree. Separate missing verification from a pass.

## How to write

- Write in STE (ASD-STE100): read `docs/naming.md` first. Use short sentences,
  one instruction in each sentence, the active voice, and approved words. A
  technical noun or verb that is not in the STE dictionary must be in
  `docs/glossary.md`.
- One place for each topic. Other documents link to it; they do not repeat it.
- Name code by its real names (types, functions, files), so that a reader can
  find it.
- Keep docs simple and quick to read. Write only the critical, high-level
  architecture: the parts, what each part owns, and how the parts connect.
  The docs must be sufficient to write the code again to that architecture.
  Leave out what a developer or an agent knows already.
- Put the explanation in the docs, and keep code comments short. A comment
  can link to the doc section.
- Write each sentence so that it has only one meaning. This is the reason
  that Fini uses STE.
- Show architecture as an ASCII tree, with each part below the part that
  holds it. A tree is quick to read.
- Add a mermaid diagram only for a complex algorithm that a tree cannot
  show. Keep to the number of new diagrams that the plan or the person gives.

## Rules

- Write a rule in general words. Do not name the incident that caused it.
- Do not add a condition that the rule does not need.
- Refer to the manifest (`Cargo.toml`, `package.json`) for versions. Keep
  versions, tags and commit hashes out of docs.
- Base each rule on a source or on a decision that was made. Do not invent
  rules.
- Put a rule in the document that owns its topic: development rules go in
  the development guidelines, not in a skill.
- Keep glossary entries to a short definition of the term; put examples and
  usage in the doc that covers the feature.

## Instructions for agents

When writing or editing any repo-local skill, `AGENTS.md`/`CLAUDE.md`, spec, or companion doc, describe the behavior an agent should follow, not the behavior it should avoid.

- Write instructions as affirmative, actionable defaults: "Do X", "Use Y", "Prefer Z" — not "Don't do X".
- State the expected behavior and default first, so the desired outcome is explicit before any exception.
- Pair a real limitation with what to do instead, in the same instruction, rather than leaving a bare prohibition.
- Reserve prohibition wording ("never", "do not") for hard safety, security, or compliance constraints — the kind of boundary that has no affirmative substitute.
- When reviewing or reformatting an existing instruction, prefer rewriting a standalone negative into its affirmative form over adding a second negative sentence next to it.
- Keep a skill to the agent process. Put the knowledge in `docs/` and link
  to it from the skill.

## Examples

- Add an example only when the reader cannot understand the rule from the
  text of the rule.
- Do not add an example that the reader does not need. It makes the document
  longer and gives no new information.

## Working-version evidence

For a working version, record real app and CLI results in the pull request.
Give the source revision, devices, commands, observed behavior and remaining
defects. Check the user flows against the target design. A compile result
alone does not prove app behavior. State missing evidence instead of reporting
a pass.

Keep automated test work, CI, Snyk and tooling cleanup outside this stage.
Leave their configuration unchanged. Existing test paths are future references,
not required checks for the working version.

## Approval

- A new document file needs the approval of the project owner first: give
  its name and its job.
- A new term in the glossary needs the approval of the project owner first.
  Give each term an *Elsewhere* line: the nearest equivalent in other
  systems or designs.
- Changes to an ADR happen only while you discuss a plan with the project
  owner.
