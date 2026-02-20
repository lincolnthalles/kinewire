---
description: Extract non-obvious learnings from session to KB.md to build codebase understanding
---

Analyze this session and extract non-obvious learnings to add to `{workspace}/.agent/docs/KB.md`.

What counts as a learning (non-obvious discoveries only):

- Hidden relationships between files or modules
- Execution paths that differ from how code appears
- Non-obvious configuration, env vars, or flags
- Debugging breakthroughs when error messages were misleading
- API/tool quirks and workarounds
- Build/test commands not in README
- Architectural decisions and constraints
- Files that must change together

What NOT to include:

- Obvious facts from documentation
- Standard language/framework behavior
- Things already in KB.md
- Verbose explanations
- Session-specific details

Process:

1. Review session for discoveries, errors that took multiple attempts, unexpected connections
2. Determine scope - what directory does each learning apply to?
3. Read existing AGENTS.md files at relevant levels
4. Create or update KB.md
5. Keep entries to 1-3 lines per insight
6. Review past KB.md entries. They may have been superseded by some deep change that led to the new findings.

After updating, summarize which KB.md file was created/updated and how many learnings were added.

$ARGUMENTS
