# 91 — Background

**Covers:** the prior work each organ comes from, why the project is called Sporo, and the sources the design relies
on.
**Read when:** you want the origin of an idea or a source for a technical claim.
**Owns:** nothing.

---

## 1. Prior work

Every organ already exists somewhere as its own tool. No one has joined them into one framework with one life cycle;
that joining is what is new in Sporo.

| Organ | Real system | What it does |
|---|---|---|
| `thrive` | [Genetic programming](https://en.wikipedia.org/wiki/Genetic_programming) | evolves programs by selection, crossover and mutation (Koza, from 1992) |
| `thrive` with AI | [AlphaEvolve](https://deepmind.google/blog/alphaevolve-a-gemini-powered-coding-agent-for-designing-advanced-algorithms/) | an AI proposes code, tests score it, the best go into the next round (DeepMind, 2025) |
| `niches` | [MAP-Elites](https://arxiv.org/abs/1504.04909) | keeps a map of many different good solutions (Mouret and Clune, 2015) |
| `temperature` | [Simulated annealing](https://en.wikipedia.org/wiki/Simulated_annealing) | accepts worse answers when hot, then cools |
| `energy`, `metabolism` | [Tierra](<https://en.wikipedia.org/wiki/Tierra_(computer_simulation)>) | programs compete for CPU time and memory (Ray, early 1990s) |
| `trail` | [Ant colony optimization](https://en.wikipedia.org/wiki/Ant_colony_optimization_algorithms) | trails that fade over time, used for vehicle routing (Dorigo, 1992) |
| `field` | [Force-directed graph drawing](https://en.wikipedia.org/wiki/Force-directed_graph_drawing) | pull and push forces settle at low energy |
| `herd` | [Gossip protocol](https://en.wikipedia.org/wiki/Gossip_protocol) | devices share news with random neighbours until everyone knows |
| `immune` | [Artificial immune system](https://en.wikipedia.org/wiki/Artificial_immune_system) | learns normal patterns and flags anything else |
| `seed`, `grow` | [L-system](https://en.wikipedia.org/wiki/L-system) | small rewrite rules grow plants and shapes (Lindenmayer, 1968) |
| `sleep` | [Profile-guided optimization](https://en.wikipedia.org/wiki/Profile-guided_optimization) | data from real runs makes a program faster |
| `pain` | [GenProg](https://web.eecs.umich.edu/%7Eweimerw/p/weimer-icse2012-genprog-preprint.pdf) | fixes bugs with genetic programming, failing tests as the complaint |

The architecture also borrows from [OpenEvolve](https://github.com/algorithmicsuperintelligence/openevolve) (staged
testing, islands, MAP-Elites with an AI) and uses [pyribs](https://github.com/icaros-usc/pyribs) for niche archives in
MVP 0. Specification gaming, the main risk of any evolved program, is described in
[DeepMind's note](https://deepmind.google/blog/specification-gaming-the-flip-side-of-ai-ingenuity/).

## 2. The name

Sporo comes from "spore": a tiny seed that spreads and grows into new life. The earlier working name, Biota, was dropped
because a Biota language already exists and the name is taken on npm and PyPI. Sporo was free on npm, PyPI and crates.io
when checked; web domains and a legal trademark check are done before the first release (D-47). The name works for both
halves: "the Sporo engine" and "a Sporo file".

## 3. Sources

Pages the design relies on, checked in December 2026:

- [Wasmtime: deterministic Wasm execution](https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html)
- [Wasmtime: interrupting Wasm execution (fuel and epochs)](https://docs.wasmtime.dev/examples-interrupting-wasm.html)
- [Wasmtime `Module` API](https://docs.wasmtime.dev/api/wasmtime/struct.Module.html)
- [CVE-2023-26489, a Wasmtime out-of-bounds bug](https://osv.dev/vulnerability/CVE-2023-26489)
- [WASI-Virt](https://github.com/bytecodealliance/wasi-virt)
- [componentize-py](https://component-model.bytecodealliance.org/language-support/building-a-simple-component/python.html)
- [Anthropic Message Batches API](https://platform.claude.com/docs/en/build-with-claude/batch-processing)
- [OpenEvolve](https://github.com/algorithmicsuperintelligence/openevolve)
- [pyribs](https://github.com/icaros-usc/pyribs)
- [minisign](https://github.com/jedisct1/minisign)
- [OR-Tools vehicle routing](https://developers.google.com/optimization/routing/vrptw)

gVisor, Firecracker, CEL and RFC 8785 are named from general knowledge.
