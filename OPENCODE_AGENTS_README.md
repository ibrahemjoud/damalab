# DamaLab OpenCode Agent Pack

## Install

Copy the contents of this pack into the root of the DamaLab repository, preserving the `.opencode/agents/` directory:

```bash
cp -a /path/to/damalab-agent-pack/. /path/to/DamaLab/
```

Expected layout:

```text
DamaLab/
├── AGENTS.md
├── OPENCODE_AGENTS_README.md
└── .opencode/
    └── agents/
        ├── data-steward.md
        ├── milestone-planner.md
        ├── numerical-reviewer.md
        ├── platform-reviewer.md
        ├── rust-reviewer.md
        ├── science-reviewer.md
        └── test-engineer.md
```

OpenCode discovers project agents from `.opencode/agents/<name>.md`. The filename becomes the agent ID. These files intentionally omit a `model` field so each subagent inherits the model selected in the parent session; this avoids hardcoding a provider-specific ID for DeepSeek V4.1 Flash.

## Suggested workflow

Use your normal primary coding agent for implementation. Ask it to delegate specialist reviews when useful:

```text
Read AGENTS.md first. We are currently at M1 with the dataset approval gate still open.
Do not import scientific data. Review the next requested milestone and propose a bounded plan.
Use @milestone-planner, then stop for my approval.
```

For scientific work:

```text
Before implementing this chemistry feature, ask @science-reviewer and
@numerical-reviewer to independently review the proposed equations, assumptions,
units, solver approach, and tests. Reconcile their findings and show me the plan.
Do not invent data or reference results.
```

For imported data:

```text
Use @data-steward to audit the exact source files, versions, licences, notices,
hashes, and provenance. The owner approval gate remains closed until I explicitly
approve the exact datasets. Do not download or import anything yet.
```

For a completed code change:

```text
Ask @rust-reviewer and @platform-reviewer to review the diff read-only.
Use @test-engineer to propose scoped tests. Do not commit, push, or begin another
milestone. Report actual commands and outputs only.
```

## Agent permissions

- Review/planning agents are read-only and have shell disabled.
- `test-engineer` may edit tests, but shell commands require approval.
- The main coding agent remains responsible for implementation and must obey root `AGENTS.md`.
- Agent permissions are a safety aid, not a substitute for reviewing diffs and command output.

## Important

The pack is designed for OpenCode's Markdown agent format. Other coding agents may read `AGENTS.md` but may not automatically load `.opencode/agents/`. Check the agent tool's current project-instruction conventions before assuming subagents are active.
