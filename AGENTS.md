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

## Notices

- `notices` writes a package's third-party notices from what cargo-about
  reads of the crates' licenses, as Parker decided (2026-12-09), in place of
  the generators Warlock, Koala and ChronoTV each had. ChronoTV's builder
  was the first to use it. What it refuses, and its layout, are in its
  module docs.
- **The module runs cargo-about as a program, and doesn't link it.** Its
  crate can't be a dependency here (see [License](#license)): 0.9.3's
  library always takes `spdx` 0.13.6, `codespan` and `codespan-reporting`
  0.13.1, all under `Apache-2.0` alone, and `ring` 0.17.14, under
  `Apache-2.0 AND ISC`, and through `ureq`, `webpki-root-certs` 1.0.11,
  under `CDLA-Permissive-2.0`
  (its `Cargo.toml` and `Cargo.lock`, 216 packages, at tag 0.9.3, and each
  crate's manifest, 2026-12-09). A program that's run doesn't join the
  builder's licenses.
- Its binary is behind a feature: `cargo install --locked --features cli
  cargo-about` (`required-features` in its `Cargo.toml`). The module was
  written against 0.9.3 (`WRITTEN_AGAINST`), the newest release, of
  2026-10-26; its changelog says it adheres to SemVer. A newer one means
  reading its JSON and `src/generate.rs` again.
- What was found of 0.9.3, from its sources at that tag and by running it
  (2026-12-09):
  - It has no `-p`: one crate for each run, by `--manifest-path`.
  - It refuses to write to its standard output when a parent process is
    PowerShell (`is_powershell_parent`), so the module has it write a file
    (`--output-file`).
  - Where it finds no file with a crate's license, it writes the SPDX
    license list's own text, and logs that only at debug level
    (`src/generate.rs`, "falling back to canonical text"). In its JSON, that
    text's `source_path` is null, which is how the module knows it.
  - It takes no file named `license-mit` for a license, as Microsoft's
    `windows-sys` and `windows-link` name theirs
    (`EmbarkStudios/cargo-about#330` and `#206`).
  - A `clarify` whose checksum doesn't match only gets a warning (`failed
    to validate all files specified in clarification`), and the SPDX list's
    text. Both leave its exit code 0, `--fail` or not.
  - It gives each text once, with every crate that has it (`used_by`), and
    `source_path` for the first of them only: `used_by`'s own `path` is
    always null. So the module can't name each crate's file. And by
    `src/generate.rs`, which keeps the first of equal texts, the SPDX list's
    text would pass for a crate when another crate's own file says the same,
    word for word, as a copy of Apache-2.0 can; that wasn't tried.
  - A license outside `accepted` fails it, with exit code 1 and no output.
  - It reaches the network only through `cargo metadata`, for crates Cargo
    hasn't downloaded, and for a `clarify.git`. Clearly Defined is gone from
    it (its changelog, PR 287).
- The SPDX list's texts, as `spdx` 0.13.6 has them, don't all have a
  placeholder to find: MIT's has `<year> <copyright holders>`, 0BSD's `YEAR
  by AUTHOR EMAIL`, and Zlib's no copyright line at all. So the module
  refuses the SPDX list's text by where it comes from, and looks for
  placeholders only in the texts that files gave.
- **But for a crate the product names** (`Notices::without_files`): one
  with no license file, in the crate or its repository, under a license
  that asks for no notice. `ffmpeg-sys-next` 8.1.0 states the WTFPL in its
  manifest and has no file of it, in the crate or in
  `zmwangx/rust-ffmpeg-sys` at the commit it was published from
  (`6ab3d0d`), so a `clarify` has nothing to point at, and the SPDX list's
  text is the only one there is (ChronoTV's receiver, 2026-12-09). A name
  on the list whose crate has a file after all, or that nothing links,
  fails, so the list doesn't outlive its reason.
- **`serde_json` reads the JSON,** as `Value`s, without serde's derive
  macros (`MIT OR Apache-2.0`, so `deny.toml` didn't change). Nothing
  lighter fit (crates.io, 2026-12-09): `tinyjson` 2.5.1 (MIT, no
  dependencies) was last released in 2022, `jzon` 0.12.5 in 2023, and `json`
  0.12.4 is unmaintained; `nanoserde` and `miniserde` are built around their
  derive macros; `microjson` is GPL-3.0-only and `lite-json` Apache-2.0.
- **The tests run cargo-about, and fail without it on `PATH`,** rather
  than skip. Each writes a small product into a folder of the temporary
  one, whose dependencies Cargo reads from a folder beside it (a directory
  source, through a Cargo home of the test's own), so nothing is downloaded.
  CI downloads cargo-about's release, pinned by its SHA-256
  (`.github/workflows/check.yml`).
- **Temporary paths are allocated, never named here.** The tests' folders
  are `tempfile`'s (`TempDir`), a dev-dependency, pinned exactly: it makes
  no SemVer statement, and its changelog marks breaking changes in minor
  releases (`Cargo.toml`). The module's own scratch file, which cargo-about
  writes its JSON to, is Windows' (`GetTempFileNameW`, through
  `windows-sys`), and not `tempfile`'s: as a dependency of the kit's own,
  that exact pin would hold every builder's `tempfile` to one version, and
  Warlock's and Koala's lockfiles have it already, through other crates
  (2026-12-09).

## Date versions

- `date_product_version` maps a release date to a `ProductVersion`, which
  can't hold a year as it is. It's Koala's `product_version_of`
  (`crates/koala-msi`), brought here for ChronoTV too, with ChronoTV's form,
  after OBS's major version, as Parker decided (2026-12-10). Koala keeps its
  own copy until it builds on this kit rather than Warlock's
  `warlock-msi-kit`.
- A later release of the same day takes `_N` in both forms, as Parker asked
  for ChronoTV. After a host's major, the build number holds the month and
  day times 10, plus N, so N goes only to 9 there, where Koala's dates take
  N up to 99. `date_package_version` is winget's version for either:
  `.N` in place of `_N`, which winget would rank below the date itself.
- A version of that kind is no version resource's four numbers either, so
  `version_string` reads a builder's version as text from its DLL's
  resource, where `file_version` reads the numbers.

## Processors

- A package is for x64 or ARM64 (`Architecture`), never both: the Template
  Summary property takes one platform, and an ARM64 package needs schema
  500 or higher, which `Database::summary` always writes (Microsoft Learn's
  "Template Summary property" and "Using 64-Bit Windows Installer Packages"
  pages, read 2026-12-11).
- `VcRuntime` searches for the runtime the same way for both, and names
  each processor's in its message and its winget package
  (`VcRuntime::search`'s docs say why the search holds for ARM64).
- winget takes an installer's `Dependencies` in place of the top's, not
  besides them, so `winget::manifests_for` lists a package's own with the
  product's under its installer (its docs cite `microsoft/winget-cli`). A
  single package's manifests stay as they were before packages had their
  own, and a test holds them to the text of `1c5b8eb`.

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
  on `windows-latest`. The notices' tests need cargo-about besides (see
  [Notices](#notices)).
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
(`files`, `msi`, `notices`, `rtf`, `schema`, `search`, `ui`, `winget`), or
`cargo`,
`deny`, `pre-commit`, `github` for `.github/`, `agents` for this file, or
`readme`.
