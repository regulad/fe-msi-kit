# fe-msi-kit

A Rust library for building Windows Installer packages (MSI) with Windows'
own tools only: the Windows Installer API (`msi.dll`) writes the database,
and `makecab` packs the files. No WiX, and no other installer toolchain.

A builder, a small program of the product's own, describes its package with
the kit:
- the package's tables, written as Windows Installer's `.idt` text, with the
  standard tables' columns ready-made (`schema`);
- its files, as one cabinet inside the package, with each file's version
  read from its version resource (`Payload`);
- searches for what's already installed, the Visual C++ runtime for x64 or
  ARM64 among them (`Search`, `VcRuntime`);
- the installer's pages, in the product's own words, checked for what
  Windows Installer would refuse (`ui`), with license and privacy text
  converted from Markdown (`rtf`);
- the third-party notices the package installs: the licenses of the crates
  built into the product's programs, as
  [cargo-about](https://github.com/EmbarkStudios/cargo-about) reads them,
  and of whatever else the product says is built in (`notices`);
- winget's manifests for the finished package, or for a product's packages
  for x64 and ARM64 together, each with what it needs of its own, such as
  its processor's Visual C++ runtime (`winget`).

It began as `warlock-msi-kit` in [Warlock](https://github.com/regulad/Warlock),
and builds the installers of [ChronoTV](https://github.com/regulad/ChronoTV)
and [Koala](https://github.com/regulad/Koala).

## Using it

The kit runs on Windows only. It isn't on crates.io: depend on it from git,
pinned by its full commit SHA.

```toml
[dependencies]
fe-msi-kit = { git = "https://github.com/regulad/fe-msi-kit", rev = "<full commit SHA>" }
```

A builder that writes notices runs `cargo-about`, which has to be on `PATH`
(`cargo install --locked --features cli cargo-about`, or an archive from
its releases). The kit was written against cargo-about 0.9.3.

## LLM usage

<!--AI_USAGE_DISCLOSED-->
Anthropic's Claude Code using the models Claude Opus 5.5 and Claude Sonnet 5.6
was used to accelerate the iteration of this project.

## License

fe-msi-kit is free software: you can redistribute it and/or modify it under
the terms of either of these licenses, at your choice:
- the GNU General Public License, version 2 only
  ([`LICENSE-GPL-2.0.md`](LICENSE-GPL-2.0.md));
- the GNU Affero General Public License as published by the Free Software
  Foundation, version 3 or (at your option) any later version
  ([`LICENSE.md`](LICENSE.md)).

So builders under either license can use it.
