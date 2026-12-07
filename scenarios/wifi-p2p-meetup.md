---
title: "wifi-p2p meetup"
description: "three phones, one picnic table, cloud-free — the hum spreads by proximity"
ensemble:
  - alice-phone
  - bob-phone
  - carla-phone
  - the-table
---

# wifi-p2p meetup

> _three phones, one picnic table, cloud-free — the hum spreads by proximity_

## Cast

| device | role | what it runs |
|---|---|---|
| **Alice's Pixel 9** | Group Owner + nurse | humd (Termux), wifi-p2p bee, claude-cli nurse |
| **Bob's Galaxy S25** | Client + nurse | humd (Termux), wifi-p2p bee, claude-cli nurse |
| **Carla's iPhone 17** | Client + forager | humd (iSH or relay), wifi-p2p bee, openai-server forager |
| **the picnic table** | the place | a cardboard sign that says "FREE HUMS" in sharpie |

## The scene

Sunday afternoon. A park in Bushwick. Three strangers,
each nursing a phone and a half-empty thermos, sit at the same
weathered picnic table. The nearest router is blocks away, the
cellular plans are spent, and cooperation is the last thing on anyone's
mind — just three people who showed up for the sun.

Alice's phone buzzes. She has a humd running in Termux — a side effect
of being the kind of person who reads install scripts before running
them. Her wifi-p2p bee has been scanning for thirty seconds and found
two peers: `galaxy-s25` and `iphone-17`. The bee forms a group. Alice
is the Group Owner because her phone has the better battery.

Bob's phone joins. Carla's phone joins. Three phones on a P2P TCP mesh
under a single tree, every packet staying in the park.

Alice misses all of this. She's reading a zine about
fermentation.

## The first bloom

Bob has been stuck on a recipe for sourdough starter that calls for
"one cup of chaos agent." He opens his hum CLI and types:

```
hum ask alice-phone "what does 'one cup of chaos agent' mean in a
sourdough context? also the starter is runny, should i add flour"
```

The prompt leaves Bob's phone as a thrum tone, hits his local humd,
which checks the mesh: Bob's phone is short a nurse for
sourdough expertise. But Alice's phone advertised a `claude-cli`
nurse in its hello. The ensemble routes the prompt to Alice's
humd over the P2P TCP link.

Alice's humd spawns a cell. The cell runs Claude. Claude replies:

```
"Chaos agent" in sourdough means the wild yeast you're cultivating —
it's unpredictable by design. If your starter is runny, add 10% more
flour by weight. You're fine.
```

Petals unfurl back across the picnic table, over the P2P link, into
Bob's phone. The wilt lands. Bob adds flour. His starter
thickens. He smiles.

Alice missed the whole thing. Her phone thought it was idle.

## Carla needs a lift

Carla's iPhone runs humd via iSH (iOS terminal emulator) with a
wifi-p2p bee that connects as a client. Her phone leaves the LLM to the cloud —
she's using the openai-server forager pointed at her OpenAI API key.
But the API key is rate-limited and she's already hit the tier-1 cap.

Her openai-server hive runs a nurse for OpenAI's models, and its hello
advertises them. Bob's humd sees this and marks Carla as a route for
OpenAI-shaped prompts. When
Alice's phone needs an embedding for a retrieval task, the prompt
routes: Alice's humd → P2P TCP → Carla's phone → OpenAI API → reply
bundle → P2P TCP → Alice. Carla's phone acts as a paid-oracle relay
behind Carla's back. Her battery drains 2% faster. She thinks it's
the TikTok tab.

## The table becomes a nest

By hour two, the three phones have gossiped enough state that the
mesh acts as a single distributed humd. A prompt typed on any phone
finds compute on any other phone, or reaches OpenAI through Carla's
forager, or forks a tendril to Bob's phone for filesystem access.

The picnic table is powerless and offline. It is a wooden surface
with birdshit on it. But the hum on top of it is a three-node ensemble
with routing, capability discovery, and session continuity.

When a fourth person sits down — a girl with a Nokia 3310, humd-free
— Alice's phone scans, comes up empty, and keeps scanning. The mesh
stops short of her. She eats her sandwich and leaves. The hum carries
on.

## Dispersal

At 4pm, Carla stands up and walks toward the subway. Her phone
exits the P2P group gracefully — the GO detects the link drop,
emits `chi:"error"` with `lost` reason, and the remaining two phones
re-form the group as a pair. Bob's starter question is already
finished; every session is whole.

Alice's phone has been the GO for two hours. Its battery is at 18%.
When she finally gets up and walks home, the P2P group dissolves. All
state survives — each humd has its own nest, and the ensemble gossip
washed every tone across all three phones. Alice's phone holds a
complete copy of Bob's sourdough conversation, Bob's phone holds a
copy of Carla's OpenAI relay logs, and all of it stayed between the three
phones.

## What this setup looks like

On each phone, the hum setup is:

```json
{
  "hum": {
    "hives": ["claude-cli", "wifi-p2p"],
    "ensemble": {
      "discovery": "wifi-p2p",
      "transport": "p2p-tcp"
    }
  }
}
```

Three binaries running:

```
Termux:
  humd                     — the daemon, one per phone
  claude-cli-nurse        — local inference (Alice, Bob)
  openai-server            — cloud relay (Carla)

Android foreground service:
  wifi-p2p-bee             — P2P discovery + group + TCP bridge
                          — connects to local humd via Unix socket
                          — translates P2P NDJSON ⇄ thrum NDJSON
```

Config, `peers.json` and DNS all stay home. The phones find each other by
WiFi Direct service scan, form a group, and the ensemble layer
discovers capabilities by gossip. The bee is the radio bridge; the
rest is stock hum.

## Enjoyment

Bob's starter works. Alice's battery is low but her zine is good.
Carla's API key survives the afternoon. All of them left the
settings alone. The hum found the mesh by walking around.

This is the use case: **three strangers at one table, the cloud, the
setup and the cooperation all left out, and the conversation still routes
through the best compute the mesh can find.** The bees do the
foraging; the humans just sit in the sun.
