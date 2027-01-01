[![Test](https://github.com/filmil/tim011-rom/actions/workflows/test.yml/badge.svg?branch=main)](https://github.com/filmil/tim011-rom/actions/workflows/test.yml)
[![Tag and Release](https://github.com/filmil/tim011-rom/actions/workflows/tag-and-release.yml/badge.svg)](https://github.com/filmil/tim011-rom/releases)

# TIM-011 ROMs

New ROMs for the TIM-011, a CP/M computer that the Mihajlo Pupin Institute in
Belgrade made for schools from 1987.

The computer has two ROMs: one starts the system from a diskette, and one runs
the keyboard.
The ROMs here are new programs, written from specifications of what the
originals do.
This repository does not contain the original ROMs or any diskette.

You can try them in the
[simulator on hdlfactory.com](https://www.hdlfactory.com/tim-011/simulator/).

They have run only in a simulator.
Nobody has tried them in a real TIM-011 yet.

## Download

[The newest release](https://github.com/filmil/tim011-rom/releases/latest) has:

| File | Contents |
|------|----------|
| `boot.bin` | The boot ROM, 8192 bytes, for the HD64180 CPU |
| `keyboard.bin` | The keyboard ROM, 4096 bytes, for the CDP1802 CPU |
| `keyboard.lst` | The listing of the keyboard ROM |
| `SHA256SUMS` | The check sums of these files |
| `tim011-rom-VERSION.tar.gz` | The source |

## Build

You need [Bazelisk](https://github.com/bazelbuild/bazelisk) on Linux.
Bazel fetches every other tool, compilers included.

```
bazel build //...
bazel test //...
```

`bazel build //roms:boot_rom //roms:keyboard_rom` makes the ROMs in
`bazel-bin/roms`.

## Layout

| Folder | Contents |
|--------|----------|
| `docs` | The specifications of the [boot ROM](docs/boot-rom-spec.md) and the [keyboard ROM](docs/keyboard-rom-spec.md). |
| `roms` | The ROMs, their tests, and the tools that build them. |
| `sim`  | The simulator of the computer that the tests use, a Rust library. |
| `integration` | A test that uses this repository from outside. |
| `third_party` | Downloaded tools, each with a `LICENSE` file. |

The boot ROM is C for [SDCC](https://sdcc.sourceforge.net/), with a start in
assembly.
The keyboard ROM is CDP1802 assembly, and `roms/asm1802.rs` is its assembler.

## Use it from Bazel

Take a release with an override in your `MODULE.bazel`:

```
bazel_dep(name = "tim011_rom")
archive_override(
    module_name = "tim011_rom",
    integrity = "sha256-...",
    strip_prefix = "tim011-rom-VERSION",
    urls = ["https://github.com/filmil/tim011-rom/releases/download/vVERSION/tim011-rom-VERSION.tar.gz"],
)
```

The targets are `@tim011_rom//roms:boot.bin`,
`@tim011_rom//roms:keyboard.bin` and the Rust library `@tim011_rom//sim`.
Your module has to register a Rust toolchain.
[integration/MODULE.bazel](integration/MODULE.bazel) shows how.

## Releases

Each merge to `main` starts the workflow
[Tag and Release](.github/workflows/tag-and-release.yml).
When a commit since the last version is a feature, a fix or a breaking change,
it makes the next version.
Versions are semantic: `feat:` raises the middle number, `fix:` the last one,
and a breaking change, such as `feat!:`, the first one.

## License

Apache License 2.0, see [LICENSE](LICENSE).
