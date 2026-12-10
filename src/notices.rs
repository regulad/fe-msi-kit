// SPDX-License-Identifier: GPL-2.0-only OR AGPL-3.0-or-later
//! Third-party notices: the licenses of what's built into a product's
//! programs and isn't the product's own, as the one text a package installs
//! (`THIRD-PARTY-NOTICES.txt`). The licenses of most crates (MIT, the BSDs)
//! ask for their notice to go with the program, and Apache-2.0 for its text.
//!
//! The crates come from cargo-about
//! (<https://github.com/EmbarkStudios/cargo-about>), run once for each crate
//! whose program the package installs: the crates it links, the license each
//! is taken under, and that license's text, from the crate's own files. The
//! product's `about.toml` tells cargo-about the rest: the licenses the
//! product accepts, most preferred first, the targets it's built for, that
//! what only builds or tests it doesn't count, and where a crate's license
//! is when cargo-about doesn't find it (its `clarify`). The product's own
//! crates, which are path dependencies, aren't listed. What's built in and
//! isn't a crate, the product lists itself ([`Component`]): C code from a
//! submodule, a library the package ships.
//!
//! cargo-about is run as a program (`cargo-about about generate --format
//! json`), which has to be on `PATH`, and not linked: its crate depends on
//! crates under Apache-2.0 alone, which the kit can't take (AGENTS.md,
//! "Notices").
//!
//! [`generate`] fails, and says what to do, rather than write a notice that
//! names nobody:
//! - when `cargo-about` isn't on `PATH`, or fails, as it does over a license
//!   the product doesn't accept;
//! - when a crate's text is the SPDX license list's own, which cargo-about
//!   writes where it finds no file with the license in the crate, without
//!   failing, even with `--fail`: for a file named `license-mit`, as
//!   Microsoft's crates name theirs, and for a `clarify` whose checksum no
//!   longer matches (0.9.3). That text carries nobody's notice: MIT's has
//!   `<year> <copyright holders>`, 0BSD's `YEAR by AUTHOR EMAIL`, and Zlib's
//!   no copyright line at all. The one exception is a crate the product
//!   names as having no license file ([`Notices::without_files`]), such as
//!   `ffmpeg-sys-next` 8.1.0, which states the WTFPL in its manifest and has
//!   no file of it, in the crate or its repository;
//! - when a text is a template nobody filled in, with a placeholder such as
//!   `<year>` in it ([`placeholder`]), whether a crate's own file or a
//!   component's text.
//!
//! The text is the list, each crate and then each component with its
//! license, where it comes from and its texts by number, and then the texts,
//! each once however many share it: the layout Warlock's, Koala's and
//! ChronoTV's packages installed before they used this. A crate's texts go
//! by number alone: cargo-about names the file a text is from once for the
//! text, not for each crate that has it.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use windows_sys::Win32::Foundation::MAX_PATH;
use windows_sys::Win32::Storage::FileSystem::GetTempFileNameW;

use crate::{Result, wide, wide_path};

/// cargo-about, as `PATH` has it.
const PROGRAM: &str = "cargo-about";
/// The release this was written against, whose output it reads.
const WRITTEN_AGAINST: &str = "0.9.3";

/// What a license's template leaves for whoever uses it to fill in, in
/// lowercase: the SPDX license list's texts of MIT, ISC and the BSDs
/// (`<year>`, `<copyright holders>`, `<owner>`), GitHub's templates
/// (`[year]`, `[fullname]`), and what Apache-2.0's and the GNU licenses' own
/// appendices use, where it turns up outside them ([`APPENDIX`]). Not every
/// template has one of these, so this comes second to refusing the SPDX
/// list's own text.
const PLACEHOLDERS: [&str; 15] = [
    "<year>",
    "<yyyy>",
    "[year]",
    "[yyyy]",
    "{year}",
    "{yyyy}",
    "<copyright holders>",
    "<copyright holder>",
    "<owner>",
    "<organization>",
    "[fullname]",
    "<name of author>",
    "<name of copyright owner>",
    "[name of copyright owner]",
    "{name of copyright owner}",
];

/// The lines of a license's own appendix on how to apply it to one's work,
/// which are part of the license as published, and stay: Apache-2.0's, as
/// the Apache Software Foundation has it and as copies with braces do, and
/// the GNU licenses', with their runs of spaces as one.
const APPENDIX: [&str; 4] = [
    "Copyright [yyyy] [name of copyright owner]",
    "Copyright {yyyy} {name of copyright owner}",
    "Copyright (C) <year> <name of author>",
    "<program> Copyright (C) <year> <name of author>",
];

/// Something built into the product that isn't a crate: C code from a
/// submodule, a library the package ships.
pub struct Component {
    /// Its name, as `sentry-native`.
    pub name: String,
    /// Its version, or whatever names the build. It follows the name.
    pub version: String,
    /// Its license, as an SPDX expression.
    pub license: String,
    /// Where it comes from: a URL.
    pub source: String,
    /// Its license's text.
    pub text: String,
    /// Where that text is, for the list, if it's worth saying: a path in
    /// the product's repository, as `third_party/sentry-native/LICENSE`.
    pub text_from: Option<String>,
}

/// What a product's notices are made from.
pub struct Notices<'a> {
    /// The first line: `Third-party software in Warlock`.
    pub title: &'a str,
    /// What follows it, before the list: what the list is of, and where the
    /// product's own license is. Wrapped as it's to be read.
    pub intro: &'a str,
    /// The manifests (`Cargo.toml`) of the crates whose programs the package
    /// installs. cargo-about runs once for each, with the crate's default
    /// features. With none, cargo-about isn't run.
    pub manifests: &'a [PathBuf],
    /// The product's `about.toml`.
    pub config: &'a Path,
    /// What's built in besides, listed after the crates, in this order.
    pub components: &'a [Component],
    /// The crates, by name, whose license text is rightly the SPDX license
    /// list's own: neither the crate nor its repository has a file of its
    /// license, and the license asks for no notice to be kept, as the WTFPL
    /// doesn't. [`generate`] refuses the SPDX list's text for any other
    /// crate. It also fails where one of these has a file after all, or
    /// isn't linked, so that the list doesn't outlive its reason.
    pub without_files: &'a [&'a str],
}

/// The notices: `notices`' crates, as cargo-about reads their licenses, then
/// its components.
pub fn generate(notices: &Notices) -> Result<String> {
    generate_with(PROGRAM, &[], notices)
}

/// A crate in the list, by its name in lowercase, its name and its version:
/// the list's order.
type Key = (String, String, String);

/// What cargo-about says of a crate.
#[derive(Default)]
struct Krate {
    /// The license it's offered under: its manifest's expression, or the
    /// configuration's.
    offered: String,
    repository: Option<String>,
    taken: Vec<Taken>,
}

/// A license a crate is taken under.
#[derive(PartialEq)]
struct Taken {
    /// Its SPDX identifier.
    id: String,
    /// Its text.
    text: String,
    /// Whether the text is from a file: not where cargo-about gives the SPDX
    /// list's own text, which no file is the source of.
    from_file: bool,
}

/// The list's texts, each once, numbered from 1 in the order they come up.
#[derive(Default)]
struct Texts(Vec<String>);

impl Texts {
    fn number(&mut self, text: &str) -> usize {
        match self.0.iter().position(|t| t == text) {
            Some(i) => i + 1,
            None => {
                self.0.push(text.to_owned());
                self.0.len()
            }
        }
    }
}

/// [`generate`], with the program to run as cargo-about and what to set in
/// its environment, which the tests choose.
fn generate_with(program: &str, env: &[(&str, &Path)], notices: &Notices) -> Result<String> {
    let mut crates: BTreeMap<Key, Krate> = BTreeMap::new();
    let mut said: Vec<String> = Vec::new();
    for manifest in notices.manifests {
        let (json, warnings) = about(program, env, manifest, notices.config)?;
        gather(&json, &mut crates).ok_or_else(|| {
            format!("{}: cargo-about's output isn't what its {WRITTEN_AGAINST} writes", manifest.display())
        })?;
        if !warnings.is_empty() && !said.contains(&warnings) {
            said.push(warnings);
        }
    }

    let config = notices.config.display();
    let mut problems = Vec::new();
    let mut list = Vec::new();
    let mut texts = Texts::default();
    for name in notices.without_files {
        if !crates.keys().any(|(_, n, _)| n == name) {
            problems.push(format!(
                "{name}: it's named among the crates without license files, but nothing the manifests link is \
                 called that. Take it off the list."
            ));
        }
    }
    for ((_, name, version), krate) in &crates {
        let who = format!("{name} {version}");
        let without_files = notices.without_files.contains(&name.as_str());
        let mut references = Vec::new();
        for taken in &krate.taken {
            let (id, text) = (&taken.id, &taken.text);
            if taken.from_file && without_files {
                problems.push(format!(
                    "{who}: it's named among the crates without license files, but cargo-about found its {id} \
                     license in one. Take it off the list."
                ));
            }
            if !taken.from_file && !without_files {
                problems.push(format!(
                    "{who}: its {id} license's text is the SPDX license list's own, which cargo-about writes where \
                     it finds no file with the license in the crate, and which doesn't carry the crate's notice. Say \
                     where the license is, in {config}: under [{name}.clarify], a [[{name}.clarify.files]] entry \
                     for a file the crate has (cargo-about misses names such as license-mit), or a \
                     [[{name}.clarify.git]] entry for one only its repository has, each with the file's SHA-256. \
                     Where neither has one, and the license asks for no notice to be kept, name the crate among \
                     those without license files."
                ));
                continue;
            }
            if let Some(placeholder) = placeholder(text) {
                problems.push(format!(
                    "{who}: its {id} license's text still has the placeholder {placeholder}, so the notice names \
                     nobody. If the crate has its license in another file, say which in {config} \
                     ([{name}.clarify]); if it doesn't, it's the crate's to fill in."
                ));
            }
            references.push(format!("[{}]", texts.number(text)));
        }
        if krate.taken.is_empty() {
            problems.push(format!(
                "{who}: cargo-about gave no license text for it ({}). Say where its license is, in {config} \
                 ([{name}.clarify]).",
                krate.offered
            ));
        }
        let mut ids: Vec<&str> = krate.taken.iter().map(|t| t.id.as_str()).collect();
        ids.dedup();
        let taken = ids.join(" AND ");
        // Where the crate offers a choice, both: what it's taken under, and
        // what it's offered under.
        let license = if taken == krate.offered { taken } else { format!("{taken} (offered under {})", krate.offered) };
        entry(&mut list, &who, &license, krate.repository.as_deref(), &references);
    }
    for c in notices.components {
        let text = tidy(&c.text);
        if let Some(placeholder) = placeholder(&text) {
            problems.push(format!(
                "{}: its license's text still has the placeholder {placeholder}, so the notice names nobody.",
                c.name
            ));
        }
        let number = texts.number(&text);
        let reference = c.text_from.as_ref().map_or_else(|| format!("[{number}]"), |f| format!("[{number}], from {f}"));
        entry(&mut list, &format!("{} {}", c.name, c.version), &c.license, Some(&c.source), &[reference]);
    }
    if !problems.is_empty() {
        let mut message = problems.join("\n");
        if !said.is_empty() {
            message += &format!("\nWhat cargo-about said:\n{}", said.join("\n"));
        }
        return Err(message.into());
    }

    let mut out = vec![notices.title.trim().to_owned(), String::new(), tidy(notices.intro), String::new()];
    out.append(&mut list);
    out.extend([String::new(), "License texts".to_owned(), String::new()]);
    for (i, text) in texts.0.iter().enumerate() {
        out.extend([format!("[{}]", i + 1), String::new(), text.clone(), String::new(), String::new()]);
    }
    Ok(out.join("\n").trim_end().to_owned() + "\n")
}

/// An entry of the list: what it is, its license, where it comes from, and
/// its texts' numbers.
fn entry(list: &mut Vec<String>, what: &str, license: &str, source: Option<&str>, references: &[String]) {
    list.push(what.trim().to_owned());
    list.push(format!("  License: {license}"));
    if let Some(source) = source {
        list.push(format!("  Source: {source}"));
    }
    list.push(format!("  Text: {}", references.join("; ")));
    list.push(String::new());
}

/// A new, empty file in the temporary folder, under a name Windows chooses
/// (`GetTempFileNameW`), removed when dropped. cargo-about writes its JSON
/// to a file: it refuses to write it to a pipe when PowerShell is among the
/// processes that started it, as it is whenever a builder is run by hand.
///
/// Windows' own allocator, through `windows-sys`, which the kit has anyway,
/// and not the `tempfile` crate, which the tests use: `tempfile` is pinned
/// exactly (`Cargo.toml`), and as a dependency of the kit's own, the pin
/// would hold every builder's `tempfile` to it (AGENTS.md, "Notices").
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self> {
        let folder = std::env::temp_dir();
        let (wide_folder, prefix) = (wide_path(&folder), wide("fmk"));
        let mut name = [0u16; MAX_PATH as usize];
        // SAFETY: NUL-terminated strings, and the buffer of MAX_PATH
        // characters the function asks for.
        if unsafe { GetTempFileNameW(wide_folder.as_ptr(), prefix.as_ptr(), 0, name.as_mut_ptr()) } == 0 {
            return Err(format!("{}: {}", folder.display(), std::io::Error::last_os_error()).into());
        }
        let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        Ok(Self(PathBuf::from(OsString::from_wide(&name[..len]))))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What cargo-about finds for the crate at `manifest`, as its JSON, and what
/// it warned of besides.
fn about(program: &str, env: &[(&str, &Path)], manifest: &Path, config: &Path) -> Result<(Value, String)> {
    let scratch = Scratch::new()?;
    let mut command = Command::new(program);
    // As Cargo starts it for `cargo about`, its own name first. `--locked`:
    // the notices are for the dependencies `Cargo.lock` pins.
    command
        .args(["about", "generate", "--format", "json", "--locked", "--fail", "--config"])
        .arg(config)
        .arg("--manifest-path")
        .arg(manifest)
        .arg("--output-file")
        .arg(&scratch.0);
    for (name, value) in env {
        command.env(name, value);
    }
    let out = command.output().map_err(|e| match e.kind() {
        ErrorKind::NotFound => format!(
            "{program} isn't on PATH, and the third-party notices are written with it. Install it (`cargo install \
             --locked --features cli cargo-about`, or a release's archive from \
             https://github.com/EmbarkStudios/cargo-about; this was written against {WRITTEN_AGAINST}), then run \
             this again."
        ),
        _ => format!("{program}: {e}"),
    })?;
    let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    if !out.status.success() {
        return Err(format!(
            "cargo-about failed for {} ({}), with {}. A license that isn't accepted there is the product's to \
             decide on: its `accepted` takes it, or the crate goes. What cargo-about said:\n{said}",
            manifest.display(),
            out.status,
            config.display()
        )
        .into());
    }
    let json = std::fs::read(&scratch.0).map_err(|e| format!("{}: {e}", scratch.0.display()))?;
    let json = serde_json::from_slice(&json)
        .map_err(|e| format!("{}: cargo-about's output isn't JSON: {e}", manifest.display()))?;
    Ok((json, said))
}

/// The crate `package` (Cargo's metadata of it) is, if it's a third party's.
/// A path dependency, which has no source, is the product's own code, under
/// the product's own license.
fn key(package: &Value) -> Option<Key> {
    package["source"].as_str()?;
    let name = package["name"].as_str()?;
    Some((name.to_lowercase(), name.to_owned(), package["version"].as_str()?.to_owned()))
}

/// Adds what cargo-about's JSON says to `crates`: its `crates`, each with
/// the license it's offered under, and its `licenses`, each a text with the
/// crates it's for. `None` if the JSON isn't laid out so.
fn gather(json: &Value, crates: &mut BTreeMap<Key, Krate>) -> Option<()> {
    for c in json["crates"].as_array()? {
        let package = &c["package"];
        let Some(key) = key(package) else { continue };
        let krate = crates.entry(key).or_default();
        krate.offered = c["license"].as_str()?.to_owned();
        krate.repository = package["repository"].as_str().map(str::to_owned);
    }
    for l in json["licenses"].as_array()? {
        let id = l["id"].as_str()?;
        let text = tidy(l["text"].as_str()?);
        // The file the text was first found in, whichever crate's, or
        // nothing for the SPDX list's own text.
        let from_file = l["source_path"].is_string();
        for user in l["used_by"].as_array()? {
            let Some(key) = key(&user["crate"]) else { continue };
            let taken = Taken { id: id.to_owned(), text: text.clone(), from_file };
            let krate = crates.entry(key).or_default();
            // A crate two of the manifests link comes up twice.
            if !krate.taken.contains(&taken) {
                krate.taken.push(taken);
            }
        }
    }
    for krate in crates.values_mut() {
        krate.taken.sort_by(|a, b| (&a.id, &a.text).cmp(&(&b.id, &b.text)));
    }
    Some(())
}

/// A license text as kept: Unix line ends, no BOM, no trailing spaces, no
/// blank lines around it.
fn tidy(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let text = text.trim_start_matches('\u{feff}');
    text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim_matches('\n').to_owned()
}

/// The first placeholder that `text` still has, if it's a template nobody
/// filled in: one of `PLACEHOLDERS`, in any case, outside its license's own
/// appendix (`APPENDIX`). [`generate`] refuses such a text; a product's
/// tests can hold what it installs to the same.
pub fn placeholder(text: &str) -> Option<&'static str> {
    text.lines().find_map(|line| {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if APPENDIX.contains(&line.as_str()) {
            return None;
        }
        let line = line.to_lowercase();
        PLACEHOLDERS.into_iter().find(|p| line.contains(p))
    })
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;

    /// The MIT license, as the SPDX license list has it, with `holder` on
    /// its copyright line.
    fn mit(holder: &str) -> String {
        format!(
            "MIT License\n\nCopyright (c) {holder}\n\n\
             Permission is hereby granted, free of charge, to any person obtaining a copy of this software and \
             associated documentation files (the \"Software\"), to deal in the Software without restriction, \
             including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, \
             and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, \
             subject to the following conditions:\n\n\
             The above copyright notice and this permission notice shall be included in all copies or substantial \
             portions of the Software.\n\n\
             THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT \
             NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND \
             NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES \
             OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN \
             CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.\n"
        )
    }

    fn component(name: &str, text: &str, text_from: Option<&str>) -> Component {
        Component {
            name: name.into(),
            version: "1.2".into(),
            license: "MIT".into(),
            source: format!("https://example.com/{name}"),
            text: text.into(),
            text_from: text_from.map(str::to_owned),
        }
    }

    /// A product in a new folder of the temporary one, which `tempfile`
    /// names and removes when this is dropped: a crate, `product`, with a
    /// path dependency, `own`, and the dependencies asked for, which Cargo
    /// takes from a folder beside it, in place of crates.io, so that nothing
    /// is downloaded.
    struct Product {
        folder: tempfile::TempDir,
    }

    impl Product {
        /// `dependencies` are among the crates this writes: `plain`, with a
        /// `LICENSE-MIT`, a choice of licenses and a repository; `twin`,
        /// whose `LICENSE` is `plain`'s text again; `hyphen`, whose file is
        /// named `license-mit`; `template`, whose `LICENSE` nobody filled
        /// in; `bare`, under the WTFPL, with no license file; and `builder`,
        /// which every product takes as a build dependency. `about` is added
        /// to the product's `about.toml`.
        fn new(dependencies: &[&str], about: &str) -> Self {
            let folder = tempfile::Builder::new().prefix("fe-msi-kit-notices-").tempdir().unwrap();
            let write = |path: &str, text: &str| {
                let path = folder.path().join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            };
            let package = |name: &str, version: &str, rest: &str| {
                format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\nedition = \"2024\"\n{rest}")
            };
            let plain = mit("2026 The Plain Authors");
            for (name, version, rest, file, text) in [
                (
                    "plain",
                    "0.1.0",
                    "license = \"MIT OR Apache-2.0\"\nrepository = \"https://example.com/plain\"\n",
                    "LICENSE-MIT",
                    plain.as_str(),
                ),
                ("twin", "0.2.0", "license = \"MIT\"\n", "LICENSE", plain.as_str()),
                ("hyphen", "0.3.0", "license = \"MIT\"\n", "license-mit", &mit("Hyphen Corporation.")),
                ("template", "0.4.0", "license = \"MIT\"\n", "LICENSE", &mit("<year> <copyright holders>")),
                ("builder", "0.5.0", "license = \"MIT\"\n", "LICENSE", &mit("2026 The Builder Authors")),
                ("bare", "0.6.0", "license = \"WTFPL\"\n", "", ""),
            ] {
                write(&format!("vendor/{name}/Cargo.toml"), &package(name, version, rest));
                write(&format!("vendor/{name}/src/lib.rs"), "");
                if !file.is_empty() {
                    write(&format!("vendor/{name}/{file}"), text);
                }
                // What marks a folder as a crate of a directory source.
                write(&format!("vendor/{name}/.cargo-checksum.json"), "{\"files\":{}}");
            }
            // Not private, so cargo-about reads its license too.
            write("own/Cargo.toml", &package("own", "0.0.0", "license = \"MIT\"\n"));
            write("own/src/lib.rs", "");
            write("own/LICENSE", &mit("2026 The Product's Authors"));
            let mut manifest = package("product", "0.0.0", "license = \"MIT\"\npublish = false\n");
            manifest += "\n[dependencies]\nown = { path = \"../own\" }\n";
            for d in dependencies {
                manifest += &format!("{d} = \"*\"\n");
            }
            manifest += "\n[build-dependencies]\nbuilder = \"*\"\n";
            write("product/Cargo.toml", &manifest);
            write("product/src/lib.rs", "");
            write(
                "about.toml",
                &format!(
                    "accepted = [\"MIT\", \"Apache-2.0\", \"WTFPL\"]\ntargets = [\"x86_64-pc-windows-msvc\"]\n\
                     ignore-build-dependencies = true\nignore-dev-dependencies = true\n\
                     private = {{ ignore = true }}\n{about}"
                ),
            );
            // A Cargo home of its own, which has Cargo read the crates from
            // `vendor`, whatever this computer's own configuration says.
            let vendor = folder.path().join("vendor").to_string_lossy().replace('\\', "/");
            write(
                "cargo-home/config.toml",
                &format!(
                    "[source.crates-io]\nreplace-with = \"vendor\"\n\n[source.vendor]\ndirectory = \"{vendor}\"\n"
                ),
            );
            let product = Self { folder };
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
            let lock = Command::new(cargo)
                .args(["generate-lockfile", "--offline", "--manifest-path"])
                .arg(product.manifest())
                .env("CARGO_HOME", product.cargo_home())
                .output()
                .unwrap();
            assert!(lock.status.success(), "cargo generate-lockfile: {}", String::from_utf8_lossy(&lock.stderr));
            product
        }

        fn manifest(&self) -> PathBuf {
            self.folder.path().join("product").join("Cargo.toml")
        }

        fn config(&self) -> PathBuf {
            self.folder.path().join("about.toml")
        }

        fn cargo_home(&self) -> PathBuf {
            self.folder.path().join("cargo-home")
        }

        /// Its notices, with `components`, as cargo-about on `PATH` reads
        /// its crates, `without_files` among them.
        fn notices(&self, components: &[Component], without_files: &[&str]) -> Result<String> {
            generate_with(
                PROGRAM,
                &[("CARGO_HOME", &self.cargo_home())],
                &Notices {
                    title: "Third-party software in Product",
                    intro: "Product is built with the following.\nIts own license is in LICENSE.md.",
                    manifests: &[self.manifest()],
                    config: &self.config(),
                    components,
                    without_files,
                },
            )
        }
    }

    /// The whole text: the crates in order, each under the license the
    /// product prefers, with its repository where it names one; then the
    /// components; and a text two share, once, whatever its files are named.
    /// The product's own crate and what only builds it aren't listed.
    #[test]
    fn the_notices_list_crates_then_components() {
        let product = Product::new(&["twin", "plain"], "");
        let plain = mit("2026 The Plain Authors");
        let c = mit("2019 The C Authors");
        let notices = product
            .notices(
                &[
                    component("c-library", &c.replace('\n', "\r\n"), Some("third_party/c-library/LICENSE")),
                    component("vendored, in c-library", &format!("\u{feff}{c}  \n\n"), None),
                ],
                &[],
            )
            .unwrap();
        let expected = [
            "Third-party software in Product",
            "",
            "Product is built with the following.",
            "Its own license is in LICENSE.md.",
            "",
            "plain 0.1.0",
            "  License: MIT (offered under MIT OR Apache-2.0)",
            "  Source: https://example.com/plain",
            "  Text: [1]",
            "",
            "twin 0.2.0",
            "  License: MIT",
            "  Text: [1]",
            "",
            "c-library 1.2",
            "  License: MIT",
            "  Source: https://example.com/c-library",
            "  Text: [2], from third_party/c-library/LICENSE",
            "",
            "vendored, in c-library 1.2",
            "  License: MIT",
            "  Source: https://example.com/vendored, in c-library",
            "  Text: [2]",
            "",
            "",
            "License texts",
            "",
            "[1]",
            "",
            plain.trim_end(),
            "",
            "",
            "[2]",
            "",
            c.trim_end(),
            "",
        ]
        .join("\n");
        assert_eq!(notices, expected);
    }

    /// cargo-about doesn't take a file named `license-mit` for a license,
    /// and writes the SPDX list's text for the crate, without failing: that
    /// is refused, naming the crate and what to add. A `clarify` that names
    /// the file, by its SHA-256, gives the crate's own text.
    #[test]
    fn a_license_file_cargo_about_misses_needs_clarifying() {
        let missed = Product::new(&["hyphen", "plain"], "");
        let e = missed.notices(&[], &[]).err().unwrap().to_string();
        assert!(e.starts_with("hyphen 0.3.0: its MIT license's text is the SPDX license list's own"), "{e}");
        assert!(e.contains("[[hyphen.clarify.files]]") && e.contains("about.toml"), "{e}");
        assert!(!e.contains("plain"), "{e}");

        let text = mit("Hyphen Corporation.");
        let sha256: String = Sha256::digest(&text).iter().map(|b| format!("{b:02x}")).collect();
        let clarify = |checksum: &str| {
            format!(
                "\n[hyphen.clarify]\nlicense = \"MIT\"\n[[hyphen.clarify.files]]\npath = \"license-mit\"\n\
                 checksum = \"{checksum}\"\n"
            )
        };
        let clarified = Product::new(&["hyphen"], &clarify(&sha256));
        let notices = clarified.notices(&[], &[]).unwrap();
        assert!(notices.contains("hyphen 0.3.0\n  License: MIT\n  Text: [1]\n"), "{notices}");
        assert!(notices.contains("[1]\n\nMIT License\n\nCopyright (c) Hyphen Corporation.\n"), "{notices}");

        // A file that changed since it was clarified: cargo-about only warns
        // that the checksum doesn't match, which the refusal passes on.
        let stale = Product::new(&["hyphen"], &clarify(&"0".repeat(64)));
        let e = stale.notices(&[], &[]).err().unwrap().to_string();
        assert!(e.starts_with("hyphen 0.3.0: its MIT license's text is the SPDX license list's own"), "{e}");
        assert!(e.contains("What cargo-about said:") && e.contains("checksum mismatch"), "{e}");
    }

    /// A crate with no license file anywhere, under a license that asks for
    /// no notice, takes the SPDX list's text where the product names it, and
    /// only there. A name on that list whose crate has a file, or that
    /// nothing links, fails.
    #[test]
    fn a_crate_without_files_takes_the_spdx_text_where_named() {
        let product = Product::new(&["bare", "plain"], "");
        let e = product.notices(&[], &[]).err().unwrap().to_string();
        assert!(e.starts_with("bare 0.6.0: its WTFPL license's text is the SPDX license list's own"), "{e}");
        assert!(e.contains("name the crate among those without license files"), "{e}");

        let notices = product.notices(&[], &["bare"]).unwrap();
        assert!(notices.contains("bare 0.6.0\n  License: WTFPL\n  Text: [1]\n"), "{notices}");
        assert!(notices.contains("[1]\n\nDO WHAT THE ") && notices.contains("Version 2, December 2004"), "{notices}");

        let e = product.notices(&[], &["bare", "plain"]).err().unwrap().to_string();
        assert!(e.starts_with("plain 0.1.0: it's named among the crates without license files, but"), "{e}");
        let e = product.notices(&[], &["bare", "absent"]).err().unwrap().to_string();
        assert!(e.starts_with("absent: it's named among the crates without license files, but nothing"), "{e}");
    }

    /// A crate whose own license file is the template, never filled in, is
    /// refused too.
    #[test]
    fn a_template_nobody_filled_in_is_refused() {
        let product = Product::new(&["template"], "");
        let e = product.notices(&[], &[]).err().unwrap().to_string();
        assert!(e.starts_with("template 0.4.0: its MIT license's text still has the placeholder <year>"), "{e}");
        let unfilled = component("c-library", &mit("[year] [fullname]"), None);
        let e = generate_with(
            "no-such-program",
            &[],
            &Notices {
                title: "t",
                intro: "i",
                manifests: &[],
                config: Path::new("about.toml"),
                components: &[unfilled],
                without_files: &[],
            },
        )
        .err()
        .unwrap()
        .to_string();
        assert_eq!(e, "c-library: its license's text still has the placeholder [year], so the notice names nobody.");
    }

    /// A license the product doesn't accept fails cargo-about, whose own
    /// words say which crate's.
    #[test]
    fn a_license_not_accepted_fails() {
        let product = Product::new(&["plain"], "");
        std::fs::write(product.config(), "accepted = [\"ISC\"]\nprivate = { ignore = true }\n").unwrap();
        let e = product.notices(&[], &[]).err().unwrap().to_string();
        assert!(e.starts_with("cargo-about failed for "), "{e}");
        assert!(e.contains("failed to satisfy license requirements") && e.contains("MIT OR Apache-2.0"), "{e}");
    }

    /// Without cargo-about, the crates' notices can't be written, and the
    /// error says what to install; components alone don't need it.
    #[test]
    fn cargo_about_has_to_be_on_path() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let c = [component("c-library", &mit("2019 The C Authors"), None)];
        let mut notices = Notices {
            title: "t",
            intro: "i",
            manifests: &[manifest],
            config: Path::new("about.toml"),
            components: &c,
            without_files: &[],
        };
        let e = generate_with("no-such-program", &[], &notices).err().unwrap().to_string();
        assert!(e.starts_with("no-such-program isn't on PATH"), "{e}");
        assert!(e.contains("cargo install --locked --features cli cargo-about"), "{e}");
        notices.manifests = &[];
        let text = generate_with("no-such-program", &[], &notices).unwrap();
        assert!(text.starts_with("t\n\ni\n\nc-library 1.2\n  License: MIT\n"), "{text}");
    }

    /// A placeholder is one wherever it is but in the appendix its license
    /// has for those who apply it to their own work.
    #[test]
    fn placeholders_are_found_outside_a_license_s_appendix() {
        assert_eq!(placeholder(&mit("<year> <copyright holders>")), Some("<year>"));
        assert_eq!(placeholder(&mit("2026 <COPYRIGHT HOLDER>")), Some("<copyright holder>"));
        assert_eq!(placeholder("Copyright (c) <year> <owner>.\nRedistribution and use"), Some("<year>"));
        assert_eq!(placeholder("Copyright (c) [year] [fullname]"), Some("[year]"));
        // A name with an address, and a link, are neither.
        assert_eq!(placeholder(&mit("2014 A. Person <person@example.com>")), None);
        assert_eq!(placeholder("see <https://www.gnu.org/licenses/>."), None);
        // Apache-2.0's appendix, and the GNU licenses', as published.
        let apache = "APPENDIX: How to apply the Apache License to your work.\n\n   Copyright [yyyy] [name of \
                      copyright owner]\n\n   Licensed under the Apache License, Version 2.0";
        assert_eq!(placeholder(apache), None);
        let gnu = "    <one line to give the program's name and a brief idea of what it does.>\n    Copyright (C) \
                   <year>  <name of author>\n\n    <program>  Copyright (C) <year>  <name of author>\n";
        assert_eq!(placeholder(gnu), None);
        // The same words, as a file's own notice.
        assert_eq!(placeholder("Copyright [yyyy] [name of copyright owner], all rights reserved"), Some("[yyyy]"));
    }
}
