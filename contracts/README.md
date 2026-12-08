---
title: "contracts"
description: "on-chain commitments for hum — slashable identity, manifest pointers, future settlement"
---

# contracts

> _on-chain commitments for hum — slashable identity, manifest pointers, future settlement_

Solidity contracts that pair with [`ensemble`](../ensemble), hum's mesh
layer. Tones stay off-chain, fast and free. The chain holds
**commitments** about them: small, signed, and open to anyone's audit.

## The interface is the standard

[`IHumdRegistry.sol`](src/IHumdRegistry.sol) is what hum holds
canonical. Anyone can deploy a contract that implements it, and every
client reads against the interface, whichever deployment sits behind
it: `ensemble::onchain` in Rust today, clients in other languages in
time.

- **Every deployment is its own.** Each subnet has its own registry
  address. [`HumdRegistry.sol`](src/HumdRegistry.sol), the vanilla
  reference, is one implementation among any number.
- **Subnets are first-class.** A hackathon team, a single org or a free
  agent deploys its own address on whatever chain it likes. Its humds
  use that address, and subnets are isolated by address.
- **Policy lives in the implementation.** An allowlist, a stake to
  advertise, name aliases: write a contract implementing
  `IHumdRegistry` with those rules, and every humd reads it as it reads
  the vanilla.
- **Governance stays with the deployer.** The contracts here are free of
  owner functions, multisigs and upgrade paths. Deploying one is a
  one-time act.

## What's on-chain, and what stays off

Most of the thrum belongs off-chain: text streamed at 10 to 100 Hz
moves faster than any transaction. Three things have a natural home
on-chain, and the first is built:

| concept | what's stored on-chain | what it is for |
|---|---|---|
| **Humd identity** | `pubkey + owner address + manifest hash + URI` | a censorship-resistant alternative to `hum/hives/announce` gossip: anyone can verify that an address speaks for a humd |
| **Conversation escrow** _(future)_ | `sigil → { from, to, amount, expiresAt }` | state channels for paid conversations: both sides deposit, and release on a signed transcript root |
| **Tool-call attestation** _(future)_ | `callId → (argsHash, resultHash, signer)` | provable execution of a tool call, for regulated reads such as KYC, AML and on-chain oracles |

The other two will follow the same pattern: an interface as the
standard, and any number of deployments.

## Layout

```
contracts/
├── src/
│   ├── IHumdRegistry.sol    # the interface — the standard
│   └── HumdRegistry.sol     # vanilla implementation
├── test/
│   └── HumdRegistry.t.sol   # forge tests against the vanilla impl
├── foundry.toml             # build config
└── README.md
```

## Build

Uses [Foundry](https://book.getfoundry.sh/). One-time install:

```bash
curl -L https://foundry.paradigm.xyz | bash
foundryup
```

Then:

```bash
cd contracts
forge install foundry-rs/forge-std --no-commit   # one-time, populates lib/
forge build
forge test -vv
```

## Deploy your own subnet

Default RPC targets are wired in `foundry.toml`. Deploy the vanilla
implementation to Arc testnet:

```bash
export PRIVATE_KEY=0x...
forge create --rpc-url arc_testnet \
  --private-key $PRIVATE_KEY \
  src/HumdRegistry.sol:HumdRegistry
```

`forge create` prints the deployed address. Hand it to your humds and
bees:

```bash
export HUMD_REGISTRY_ADDR=0xthe-address-forge-just-printed
export HUMD_REGISTRY_RPC=https://rpc.testnet.arc.network
```

That's the whole onboarding. Your subnet's humds use that address; other
subnets use theirs. Subnets are isolated by address, and that is all the
coordination they need.

## How a registry is used

1. A humd's operator computes `keccak256(manifest_json_bytes)`.
2. They upload the manifest JSON to IPFS, or to any reachable HTTPS URL.
3. They call `advertise(pubkey, hash, uri)` on the subnet's registry:
   one transaction, about 50k gas.
4. Other humds in the subnet read the registry, fetch the URI and
   verify the hash. The manifest they hold is one the chain vouches for.

The reader is `ensemble::onchain::HumdRegistryClient`
([`ensemble/src/onchain.rs`](../ensemble/src/onchain.rs)). It reads any
`IHumdRegistry`-shaped contract over plain JSON-RPC `eth_call`, written
by hand in place of an alloy or ethers-rs dependency.

## Trust model

The contract stores **claims**, and each is checked by its reader:

| claim | how to verify |
|---|---|
| "address X owns humd H" | check `records[H].owner == X` on-chain |
| "this is the manifest H promised" | fetch `records[H].manifestURI`, hash the bytes, compare to `records[H].manifestHash` |
| "H is currently active" | check `records[H].updatedAt`; a stale one is probably offline |

The vanilla implementation stops there. Slashing, ed25519 signature
verification and name resolution come by swapping in a richer
implementation of the same interface.

## See also

- [`ensemble/src/bees.rs`](../ensemble/src/bees.rs): the off-chain
  manifest these commitments are about.
- [`ensemble/src/onchain.rs`](../ensemble/src/onchain.rs): the Rust
  reader, which works with any implementation.
- [THRUM.md](../THRUM.md): the protocol the manifest describes.
- [adiled.github.io/hum](https://adiled.github.io/hum/): the docs site.
