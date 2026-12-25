# Changelog

All notable changes to this project are written here. The form is
[Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Anything may change in a `0.x` release.

## [Unreleased]

## [0.1.0] - 2026-12-25

The first release. It holds the Python test of the search (MVP 0) and the first Rust engine (MVP 1). You build both
from source.

### Added

- **A Python test of the search** (`mvp0/`) on one problem, card-game balance: a small built-in battle engine with
  bots, fixed train and promotion decks, hard rules before scores, a search with one archive for each niche, a
  promotion test, a fossil file that replays the winner, and `why` and `diff`.
- **The Rust engine and the `sporo` command** (`engine/`), for Linux x86_64 and macOS arm64:
  - `plan check` and `plan show` compile a setup file into one checked plan with a hash.
  - `habitat check` and `inputs import` check your simulator and store your train and promotion inputs apart.
  - `run` searches season after season with several workers, resumes after a stop and can be abandoned.
  - A winner takes a promotion test in a separate process, on inputs the search never saw.
  - `fossil check` and `fossil export` check a fossil and pack it into a bundle.
  - `why`, `diff` and `debug` explain a candidate.
  - `explain` tells what an error code means.
- **Two setup file forms**, TOML and the setup language (files that end in `.sporo`). The same setup gives the same
  plan hash in both.
- **Your own game:** a simulator protocol, a Python SDK (`sdk/python/`) for Python 3.12 and 3.13, and a number-tuning
  template that runs each candidate as WebAssembly.
- **Two habitats with their example setups:** balance of a card game (Legends of Code and Magic 1.2) and the economy
  of an idle game (Particle Clicker).

### Security

- Candidate bodies run in a WebAssembly sandbox with fixed limits.
- The search has no access to the promotion inputs, and every promotion test is counted.
