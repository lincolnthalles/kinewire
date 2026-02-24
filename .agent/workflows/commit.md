---
description: git commit
# model: opencode/kimi-k2.5
# model: opencode/glm-5-free
# model: opencode/minimax-m2.5-free
# model: kilo/google/gemini-3-flash-preview
model: kilo/z-ai/glm-5:free
subtask: true
---

<command>
- If the Agent gets any text input after the last `</command>` tag (there are two in this input), try to infer the commit scope from it.
- Never force-push.
- Never amend pushed commits.
- Never force-add git-ignored files.
- Never auto-fix conflicts. Inform the human pair about them with a quick suggestion.
- Never commit big blobs that seems displaced, like test data.
- Keep commits focused and reviewable.
- In case you find OpenSpec files (`*.md` inside `openspec/`), separate them in a single commit. The Agent must decide if the specs will be commited before, or after the source code, based on the changed specs (i.e. archived specs can be commited first, as they likely won't match the recent source changes).

- Follow Conventional Commits: `type(optional scope): short title`.
- **Types**: `feat`, `fix`, `docs`, `style`, `refactor`, `test`, `chore`, `ci`, `agents`.
- **Example**: `feat: add new feature`.
- **Body**: Add a body only for complex or non-trivial changes, and make sure it's concise.
- **Body**: In the last line of the commit body, add `Commited-by: <Model Name>`.
- **Body**: Make sure the line breaks are inserted correctly in a format that git accepts.

## GIT DIFF

!`git diff`

## GIT DIFF --cached

!`git diff --cached`

## GIT STATUS --short

!`git status --short`

</command>
