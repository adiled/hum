---
title: "openai-server"
description: "OpenAI's HTTP API in front of hum, and bees behind it that call an OpenAI-compatible API"
---

# openai-server

> _OpenAI's HTTP API in front of hum, and bees behind it that call an OpenAI-compatible API._

Any client that speaks OpenAI drives hum through this hive as plain
OpenAI: the official SDKs, coding agents, chat UIs, editor
completion. Its requests are grown by whatever nurse humd can reach, and
its embeddings distilled by whatever attendant distils by the model they
name: on this humd, or on a peer whose bee's hive is installed here, when
this humd trusts remote nurses or attendants (`humd.trustRemoteNurses`,
`humd.trustRemoteAttendants` in `hum.json`). The hive also serves the API
at `OPENAI_API_BASE` to hum, so that API's models are grown and distilled
for every other forager too.

## Its bees

| bee | role | does |
|---|---|---|
| `key-<name>`, one per key | forager | asks humd for each request its key's callers make; `key-default` for `apiKey` |
| `anonymous` | forager | the same, while the key list is empty |
| `main` | nurse | grows the upstream's models |
| `scent` | attendant | distils the upstream's embedding models |

`main` and `scent` enter themselves when the process starts and follow
the upstream's model list, read at start and every five minutes (every
15 seconds until it first answers). A model is `scent`'s when the
config's `scents` lists it, or, failing such a list, when its id says
`embed`; every other is `main`'s. A request upstream is tried again on a
network failure, a 429 or a 5xx, up to three times. If `main` or `scent`
is refused, or its link ends, the process ends, for orchd to start it
again.

## Propensity

| bee | statefulness | richness | wire |
|---|---|---|---|
| `key-<name>`, `anonymous` | `stateful` | `rich` | `openai/api` |
| `main` | `stateless_per_call` | — | `openai/chat-completions` |
| `scent` | `stateless` | `lean` | `openai/embeddings` |

A forager keeps what its callers' conversations need between requests:
the sigil each grows on, the tool calls it holds and the responses it
made. It carries a conversation's earlier turns whole, as its prompt's
graft. Each forager and `main` list the chis `hello`, `prompt`,
`cancel`, `cleanup`, `unfurl`, `wilt`, `error`, `tendril-reach`,
`tendril-result` and `tendril-info` in their hellos, and `scent` lists
`hello`, `tendril-reach` and `tendril-result`, so humd sends each only
those among a bloom's tones. `main`'s hello also names where the surface
listens (`bind`), for the ensemble's manifest of it.

## The surface

| route | |
|---|---|
| `POST /v1/chat/completions` | streamed or whole, with tools, images, audio and files; thinking comes as `reasoning_content` |
| `POST /v1/responses`, `GET` and `DELETE /v1/responses/{id}` | the Responses API, `previous_response_id` and `conversation` included |
| `POST /v1/completions` | text grown on from as it stands, `suffix` for filling in the middle, several prompts at once |
| `POST /v1/embeddings` | floats or base64, `dimensions` passed on |
| `GET /v1/models`, `/v1/models/{id}` | what the caller's bee can reach, each `owned_by` the hive that serves it; a model that grows words lists, as `tools`, the tools attendants serve |
| `GET /v1/usage` | what the calling key has taken: `{ "key", "usage": { "requests", "promptTokens", "completionTokens", "totalTokens" } }` |
| `GET /` | `hum-openai-server`, key-free, for a health check |

Every route answers with its `/v1` omitted too. A request for words may leave
`model` out, and any nurse with room grows it.

### Conversations

OpenAI's APIs send the whole conversation every time; hum keeps it in a
sigil. A request's last turn is the prompt, and its earlier turns travel
as the prompt's `graft`, so any nurse can grow it. A conversation that
ends with tool answers or with the assistant's own words asks for a
bloom that grows on: the prompt is wordless, and the whole conversation
is its graft.

A conversation stays on one sigil while it grows, so a nurse that keeps
a cell for the sigil picks up where it was. The server finds the sigil
by the first of:

1. the `X-Hum-Sid` header, when the client names its line, kept apart
   from every other caller's;
2. the newest tool call or answer id in the conversation that this
   caller was given;
3. in a conversation free of tools, the words of its last two turns.

Matching uses these in place of the whole history, since clients compact
it all the time: they drop old tool pairs, trim, and send a turn back as
one message or stripped of the words said between its calls. A call's id
comes back as it was given.

A sigil goes on only from where it last left off:

- a caller that edits an older turn keeps its sigil;
- a copy of the conversation taken before the sigil's latest turn gets a
  sigil of its own;
- so does a conversation already growing;
- each key's sigils are its own.

A conversation that ends in tool answers is also found by the turns
before them. So an answer that came after its call was let go, or a call
and answer a caller made up to hand the model news, grows on under the
sigil that came before.

### Settings

`temperature`, `top_p`, the token cap, `stop`, `seed`, the
JSON shape (`response_format`, `text.format`), `tool_choice`,
`parallel_tool_calls` and the reasoning effort become the prompt's, for
whichever nurse grows it. Penalties and `logit_bias` ride under this
hive's own `ext`, which only `main` reads. `n` or `best_of` above 1,
`logprobs`, and token arrays for `prompt` or `input` are refused with a
400.

### Tools

A caller's function tools are tools a bloom may reach back to it for, by
their exact names, in the chat shape or the Responses one. A tool of any
other type, one only OpenAI runs, is left out. Calls come back as
`tool_calls`, or `function_call` items, several at once when the model
makes several, and the caller's answers, on the same key, carry the
bloom on.

The server holds each call for ten minutes, less than the nest waits for
it, and keeps the key's link open while it holds one.

- A call it drops while still open, as the ten minutes pass or as the
  key's link ends, cancels the bloom that reached for it, save where a
  prompt has since opened another bloom on the same sigil. A link that
  ends on its own leaves the cancel to the key's next one.
- An answer that comes after the server has let its call go, past those
  ten minutes or across a restart, opens a bloom that grows on from the
  whole conversation. A nurse that grows from new words alone refuses it
  with a 400.

**Attendants' tools.** A tool an attendant serves runs there, and an
attendant on this humd takes a name even from the caller's own tool, so
`GET /v1/models` lists these under each model's `tools` for a client to
keep its own names apart. A response shows such a call as an `mcp_call`
item, output and all. Chat completions lacks a place for it, so it rides
on the assistant message as `mcp_calls`, each shaped as that item,
streamed as a delta like `tool_calls`; a caller that sends the message
back sends them too, and they are read as what grew.

**Building.** A caller places its conversation with the `X-Hum-Cwd`
header on a chat completion or a response: `hum://<humd>/<path>`, with a
peer's id or alias as `<humd>`, `hum:///<path>` for this humd, or an
absolute path, a place on this humd. humd then hands the bloom `bash`,
run by the builder on that humd, starting in that path, and the bloom's
calls to it come back as `mcp_calls` and `mcp_call` items, like any tool
the server ran; that `bash` keeps its name over a caller's own tool named
`bash`. humd keeps the place for the conversation's sigil, so a turn
without the header builds where the last one placed it, and a turn with
a new one moves it. The server takes the header only when its config
says `trustCallerCwd`, since every caller it lets in may then run what that
host's user can, on this humd and on every peer that lends a builder;
without it, the server answers the header with a 403. A conversation the
caller leaves unplaced carries no `bash` of humd's, and a caller's own
tool named `bash` reaches the caller like any other.

### Responses

A response is kept for the key that made it, except when `store` is
false. `GET` reads it back, `DELETE` forgets it, and
`previous_response_id` grows on from it, on its sigil. Responses are
kept in memory, the latest 2048, so a restart clears them.

`conversation` names a thread by any id the caller picks, and each
response in it follows the thread's latest; the `/v1/conversations`
routes are absent here. A thread is kept only while its latest response
is: once that response is deleted or among those forgotten, the thread's
next response starts it over.

`background` is refused, and so is an input item that holds its words
elsewhere, an `item_reference` or a `compaction`, since dropping it
would lose them. A record of a tool only OpenAI runs is left out.

A failed response's `error.code` is one of OpenAI's, and hum's own code
is its `type`. A response says every field both OpenAI and Open
Responses ask of one. The one exception is `mcp_call`: that item is
OpenAI's, kept for its clients, though Open Responses would want it
named with a prefix of hum's.

### Completions

Each prompt is a bloom of its own, carried as a graft of
plain text, its own words empty, so the nurse grows on from where the
text stops, and `suffix` is the text it grows to meet. Only a nurse that
grows on from a graft serves it, and any other answers 400; `main` does,
through the upstream's `/completions`. `max_tokens` is 16 by default,
and `echo` puts the prompt before what grew.

### Failures

Each comes in OpenAI's error shape.

| status | when |
|---|---|
| 400 | this server or the nurse refuses to grow the request |
| 401 | the key is missing or wrong |
| 403 | the request names a place to build with `X-Hum-Cwd`, and the config leaves `trustCallerCwd` off |
| 404 | the model is missing from every nurse |
| 413 | the body is over 64 MiB |
| 429 | the key is past its rate |
| 502 | a nurse or the upstream failed |
| 503 | humd is away, or refuses the caller's bee |
| 504 | the request is past its time |

A stream holds its status until it first sends something: a word, or the
SSE comment that keeps a quiet stream open every 15 seconds. A failure
before then is that status. After, the stream ends with its error as its
last event, which in the Responses API, whose stream begins at once, is
`response.failed`. A caller that hangs up cancels its bloom.

## Configure

| env | config key | default | |
|---|---|---|---|
| `OPENAI_SERVER_HOST` | `host` | `127.0.0.1` | where the surface listens |
| `OPENAI_SERVER_PORT` | `port` | `14620` | |
| `OPENAI_SERVER_API_KEY` | `apiKey` | | one more key, named `default` |
| `OPENAI_SERVER_TIMEOUT_MS` | `timeoutMs` | 15 minutes | how long one request may take |
| | `cors` | off | origins a browser may call from, or `"*"` |
| | `rate` | off | `{ "capacity": 60, "refillPerSec": 1 }`: a bucket for each key |
| | `scents` | ids that say `embed` | the upstream models `scent` distils by |
| `OPENAI_SERVER_TRUST_CALLER_CWD` | `trustCallerCwd` | `false` | whether a caller may place its conversation with `X-Hum-Cwd`, and so run `bash` there |
| `OPENAI_API_BASE` | | `https://api.openai.com/v1` | the API `main` and `scent` call |
| `OPENAI_API_KEY` | | | its key |

The config file is `$XDG_CONFIG_HOME/hum/hives/openai-server.json`
(`~/.config/hum/hives/openai-server.json` by default), and an environment
variable wins over it. The hive's state, its keys and their usage, is in
`$XDG_STATE_HOME/hum/hives/openai-server/`
(`~/.local/state/hum/hives/openai-server/` by default).

## Run

```bash
OPENAI_API_KEY=sk-... hum hive openai-server install                     # build it, keep it running
OPENAI_API_BASE=http://127.0.0.1:8000/v1 hum hive openai-server install  # any OpenAI-compatible API
```

`install` builds the hive with pnpm (or npm, where pnpm is missing) and
runs `node dist/index.js` under orchd, started again whenever it ends.
Of the environment, it passes on only `OPENAI_API_BASE` and
`OPENAI_API_KEY`, as they are when it runs, so install again to change
them, and set the rest in the config file. While the upstream's
`/models` stays silent (api.openai.com given an empty key, say), `main`
and `scent` stand idle, and the surface still serves every nurse and
attendant humd reaches.

`node dist/index.js` runs the server in the foreground, on a humd where
the hive is installed, with `hum` on its `PATH` (or at `HUM_CLI`).

## Keys

```bash
node dist/index.js key add alice     # prints alice's token, once
node dist/index.js key list          # each key's name, and when it was made
node dist/index.js key remove alice
```

Run them from the hive's directory. A name is letters, digits, `-`, `_`
and, past its first character, `.`, at most 64 of them; `anonymous` and
`default` are reserved, `default` being `apiKey`'s, so the two stay
apart. A token (`sk-hum-...`) is kept only as its sha256, in
`secrets/keys.json` under the hive's state, and the server reads the
file again when it changes, so a key counts as soon as it is added and
stops as soon as it is removed. A caller bears its token as
`Authorization: Bearer <token>`, or as an `api-key` header. While the
key list is empty, anyone who reaches the port may call, as the one bee
`anonymous`.

Each key is one forager bee, so humd hears every caller apart. A key's
bee is entered and nestles on the key's first request. Its link closes
once the key has sat idle for ten minutes, its blooms closed and its
tool calls answered, and opens again on the next request. Removing the
key is what shuts its caller out: `hum bee <id> exit` has humd refuse
only the bee's next hello, and the link enters the bee again each time it
opens.

Every request counts against its key, with the tokens its bloom took in
and gave out. The counts are kept in `usage.json` under the hive's
state, written every 30 seconds and when the process stops.

## Use

```ts
import OpenAI from "openai";
const client = new OpenAI({ baseURL: "http://127.0.0.1:14620/v1", apiKey: "sk-hum-..." });
const r = await client.chat.completions.create({
  model: "claude-opus-4-7",                       // any id GET /v1/models lists
  messages: [{ role: "user", content: "ping" }],
});
```

## Test

```bash
pnpm install && pnpm run build
cargo build -p hum -p humd           # from the repo root
bun test
```

The end-to-end tests run the official OpenAI SDK against this server
under Node, a humd of their own built from this checkout, a scripted
upstream, and an attendant serving one tool; `test/holds.test.ts` adds a
nurse that stays silent and hears every cancel. Every request they send
and every answer and stream event they get back is checked against
OpenAI's OpenAPI spec and the Open Responses spec, kept in `spec/` at a
pinned commit (`bun spec/fetch.ts` takes them again), and they send the
HTTP cases of the Open Responses compliance suite as it writes them. Its
WebSocket cases and `/responses/compact` are skipped.
`test/claude.live.test.ts` runs only with `HUM_LIVE_CLAUDE=1`: real
claude behind this server, through the claude-cli nurse (build it first
with `cargo build` in `hives/claude-cli`), signed in and spending as the
person's own Claude Code. `HUM_LIVE_MODEL` picks the model,
`claude-haiku-4-5` by default.
