# Instructions

Read README.md first.
It says what this repository is for and how it is laid out.

`AGENTS.md` is the canonical instruction file.
`CLAUDE.md` and `GEMINI.md` are symlinks to it.
Keep them symlinks.

# This repository is public

* Do not commit ROMs or diskette images of others, or parts of their code,
  also not as a listing or in a test.
* Write the ROMs from the specifications in `docs`.
  Do not look at the code of the original ROMs for it.
  When a specification does not answer a question, measure what the original
  does, and add the answer to the specification in the same change.
* Do not write names of private repositories, paths of your computer, or
  other private details in files, commits or pull requests.

# Rules for the code

* Host code is in Rust, without external crates.
* `//sim` does not depend on a browser or on an operating system.
  Model the hardware there.
  When software misbehaves, find what the real chip does and do that.
  Do not add a special case for one program.
* Other projects use `//sim`, `//roms:boot.bin` and `//roms:keyboard.bin`.
  A change that breaks them is a breaking change.
* Every feature has a test.
  A change in a ROM has a test that runs the ROM in the simulator.
* Every public item has a documentation comment.
* Every source file and build file starts with an SPDX license line.
* Every script is a Bazel target.
* Nothing comes from the host.
  Downloads go into `MODULE.bazel` with a check sum, and under
  `third_party/<name>` with a `LICENSE` file that has the license and says
  where they come from.
* Mark a dependency that only this repository needs for its own build with
  `dev_dependency = True`.

# Verification

Run these before a push:

```
bazel build //...
bazel test //...
cd integration && bazel test //...
```

The build runs Clippy, with warnings as errors, and rustfmt on every target.
`bazel run //:buildifier` formats the build files.

# Git rules

* Commit titles follow the conventional commit format.
  They decide the version: a merge with a `feat:`, `fix:` or breaking commit
  makes a release.
  Use `docs:`, `test:`, `ci:` or `chore:` for changes that users do not see.
* All changes go through pull requests against `main`.
  Open them as drafts, and mark them ready when the review is done and CI is
  green.
* Name a branch `ai-dev-YYYYMMDD-NONCE-TOPIC`.
  `NONCE` is a few random letters.
* Write the full address of an issue that a change fixes:
  `Fixes: https://github.com/filmil/tim011-rom/issues/NUMBER`.
* Rebase; do not merge `main` into a branch.

# Writing rules

Write short declarative sentences in plain words.
Start every sentence on its own line in markdown.
Do not use em-dashes or en-dashes.
