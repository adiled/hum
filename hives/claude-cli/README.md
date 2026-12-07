# claude-cli

A nurse: `claude -p` in stream-json over a pipe, one process per cell. The bloom's tools reach claude as `mcp__hum__<name>`, served by the cell over the same pipe; claude's own id for a call is its `callId`.

## Sessions

A sid's session id is derived from the sid. Its transcript is found by that id in whichever `~/.claude/projects` folder holds it; a cell resumes the session when it exists and begins it otherwise, and resumes the session a prompt names in `resume` above both. A prompt's graft is stitched into the transcript first, so a cell new to those blooms grows on as if it had grown them, and a transcript is given only what it lacks: words, images, results of any shape, sealed thinking, and calls to claude's own tools under their own names.

A bloom whose `cwd` is `hum:///<path>`, a place on this machine, runs claude there (`hum:///` is home), with `--setting-sources user` so the project's own settings stay out. Any other bloom runs claude in the nest's home.

A Claude subscription keeps its own system prompt, so a session's system prompt is told at the head of a user turn: the first, and again the turn it changes in.

claude grows on from tool results only. Carrying on from given words and meeting a `scion` are features it lacks, so a wordless prompt grows on only when its graft ends in results.

A `trellis` is `--json-schema`, `"json"` being any object, and the bloom's words are its answer alone. A `sepal` effort is `--effort`, an effort below low taken as low. A prompt's `allowedTools` are `--allowed-tools`.

## Config

`$XDG_CONFIG_HOME/hum/hives/claude-cli.json`, beside the `nest` section, read each time a cell is raised:

```json
{
  "thinking": { "interleaved": true, "adaptive": true, "shown": true },
  "builtIns": ["Agent", "TaskCreate", "TaskGet", "TaskList", "TaskUpdate", "WebFetch", "WebSearch"]
}
```

- `thinking.interleaved`: claude thinks between tool calls. Off sets `DISABLE_INTERLEAVED_THINKING`.
- `thinking.adaptive`: claude decides how much to think. Off sets `CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING`.
- `thinking.shown`: a sepal carries thinking's words. Off leaves Claude Code's own display, which hides them.
- `builtIns`: the Claude Code tools a cell keeps, passed as `--tools`; `[]` drops them all. Claude fetches a page through its `web-fetch` agent, which needs `WebFetch` here.

The values above are the defaults.

## What a cell says

Each content block unfurls as one petal, numbered through the bloom. A call to the bloom's tools reaches as a tendril; a call to one of claude's own is told by `tendril-info` once answered, a subagent's report included, and what a subagent does inside stays inside it. An init listing tools new since the last is a `cell-ready` pulse.

A result's `output`, or a `result` that is an array of `text` and `pollen` petals, reaches claude; an image grain with `data` reaches it as an image. Any other `result` reaches it as its JSON. Words past 45,000 bytes, measured as JSON, keep their first third and last two thirds with a line saying which lines were cut, which keeps Claude Code from saving them to a file out of the cell's reach. The cell keeps the whole of its last 16 cut results and serves them itself as `read_result`, a page of lines at a time from the offset the cut names; a bloom's own tool of that name comes first.

When a later bloom offers other tools, the cell tells claude its tool list changed before the bloom's words. A cancel interrupts claude's turn, which wilts with reason `cancel`; calls it left open are forgotten, and the cell grows the sid's next bloom.

## Questions

A bloom offering a tool named `AskUserQuestion` lets claude ask its own questions: the cell runs claude with that tool and `--permission-prompt-tool stdio`, and a question claude asks reaches as a tendril of that name, its args claude's `questions` (each a `question`, `header`, `options` of `label` and `description`, and `multiSelect`). Answer with a `result` mapping each question to its choice, several comma-separated, or with words, which answer a lone question. A failed answer tells claude its question is still open. Any other permission claude asks for is denied.

## Background

Every tool reaches claude with a `run_in_background` flag. A call that sets it is answered at once with its call id, its tendril reaches with the flag stripped, and its result comes to claude as a message once it is in, during claude's turn or as a new one. The bloom wilts only after every such result has reached claude and claude has finished with it, its nectar summed over all of claude's turns in it.

While such a call runs, the `tendril-meta` outputs its answerer sends are kept, and the cell's own `check_background` shows claude what is new since it last checked. The cell's own `stop_background` sends `cancel` with that call's `callId`; the answerer's closing result comes to claude as any other. A bloom's own tool of either name comes first.

## Curate

A `curate` is Claude Code's own `/compact` on the sid's session. A cell holding the session leaves once its bloom has wilted, and raising a cell for the session waits until it has compacted.
