# Agent notes for `regulad/fe-msi-kit`

fe-msi-kit is the machinery of a Windows Installer package built with
Windows' own tools: the Windows Installer API (`msi.dll`) and `makecab`. A
product's own builder uses it to write its MSI. What each part does is in
the module docs, starting with `src/lib.rs`.

## Why Windows' own tools

- Parker chose them over an installer toolchain on 2026-11-18, for Warlock.
- When the kit moved here (2026-12-04), the alternatives were checked again:
  - WiX v6, and the Rust tools that drive it (`cargo-wix`,
    `cargo-packager`'s MSI target, `anodizer-stage-msi`), come under WiX's
    Open Source Maintenance Fee EULA, which rules them out;
  - `embala-msi` 0.17.1 (MIT) writes an MSI without WiX, but has no
    installer pages;
  - the `msi` 0.11.1 and `cab` 0.6.0 crates (MIT) read and write the file
    formats only: no tables' schemas, searches, pages or winget manifests.

## Where it came from

- It was Warlock's `crates/warlock-msi-kit`, extracted at Warlock's
  `221ffe8` (0.2.6) with `git filter-repo --subdirectory-filter`. Its first
  three commits are Warlock's, re-signed, with their messages unchanged, in
  Warlock's `<crate>: <summary>` style. The code's history before
  2026-11-21 is Warlock's `crates/warlock-msi`.
- Warlock's builder (`warlock-msi`) and Koala's (`koala-msi`) are its users.

## License

- `GPL-2.0-only OR AGPL-3.0-or-later`: Warlock's builder is GPL-2.0-only,
  and Koala's is AGPL.
- `LICENSE.md` is the AGPL, from https://www.gnu.org/licenses/agpl-3.0.md,
  and `LICENSE-GPL-2.0.md` the GPL-2.0, from
  https://www.gnu.org/licenses/old-licenses/gpl-2.0.md, both byte for byte
  (downloaded 2026-12-04, identical to Warlock's copies).
- Every dependency must be compatible with both licenses: permissive
  licenses only, without Apache-2.0 on its own (incompatible with GPL-2.0),
  and without GPL or AGPL. `deny.toml` holds the list, and cargo-deny checks
  it in pre-commit.

## Platform

- Windows only: `msi.dll` through `windows-sys`, and `makecab.exe`.
- The tests write real packages into the temporary folder, so CI runs them
  on `windows-latest`.
- The kit ships no binary of its own: it runs inside its users' builders,
  at build time, so there's no `target-cpu` to choose here.

## Layout

- `src/` is the code.
- In the root, each for the tool that reads it there: `Cargo.toml`,
  `Cargo.lock` and `rustfmt.toml` (Cargo), `deny.toml` (cargo-deny),
  `.pre-commit-config.yaml` (pre-commit), `git-conventional-commits.yaml`
  (the conventional-commits hook), and the two license files.
- `.vscode/ltex.dictionary.en-US.txt` holds the project's words, which both
  LTeX+ and Codebook read.

## Versioning

SemVer, as a library, with the version in `Cargo.toml`. Users pin a commit
by its full SHA (`README.md`).

## Commits

Conventional commits: `<type>(<scope>): <summary>`. The scope is a module
(`files`, `msi`, `rtf`, `schema`, `search`, `ui`, `winget`), or `cargo`,
`deny`, `pre-commit`, `github` for `.github/`, `agents` for this file, or
`readme`.
