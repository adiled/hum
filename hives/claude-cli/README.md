# claude-cli

A nurse: `claude -p` in stream-json over a pipe, one process per cell. The bloom's tools reach claude as `mcp__hum__<name>`, served by the cell over the same pipe.

## Config

`$XDG_CONFIG_HOME/hum/hives/claude-cli.json`, beside the `nest` section, read each time a cell is raised:

```json
{
  "thinking": { "interleaved": false, "adaptive": false, "shown": true },
  "builtIns": ["Agent", "TaskCreate", "TaskGet", "TaskList", "TaskUpdate", "WebSearch"]
}
```

- `thinking.interleaved`: claude thinks between tool calls. Off sets `DISABLE_INTERLEAVED_THINKING`.
- `thinking.adaptive`: claude decides how much to think. Off sets `CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING`.
- `thinking.shown`: a sepal carries thinking's words. Off leaves Claude Code's own display, which streams none.
- `builtIns`: the Claude Code tools a cell keeps, passed as `--tools`; `[]` keeps none.

The values above are the defaults.

## Tool results

A result's `output`, or a `result` that is an array of `text` and `pollen` petals, reaches claude; an image grain with `data` reaches it as an image. Any other `result` reaches it as its JSON. Words past 45,000 bytes, measured as JSON, keep their first third and last two thirds with a line saying how many chars were cut, so Claude Code never saves them to a file the cell cannot read.

When a later bloom offers other tools, the cell tells claude its tool list changed before the bloom's words. A cancel interrupts claude's turn, which wilts with reason `cancel`.
