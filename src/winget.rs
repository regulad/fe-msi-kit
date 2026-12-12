// SPDX-License-Identifier: GPL-2.0-only OR AGPL-3.0-or-later
//! winget's three manifests (version, installer, default locale) for a
//! finished package, or for a product's packages for several processors
//! ([`manifests_for`]), from what each package itself records (version,
//! product and upgrade codes, manufacturer) and its SHA-256. So they're
//! written for the packages as published: after signing, which changes the
//! hash.

use std::collections::BTreeMap;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::{Architecture, Result};

/// winget's manifest schema the manifests are written to.
const MANIFEST_VERSION: &str = "1.10.0";

/// A winget package the package needs, which winget installs first.
pub struct Dependency<'a> {
    /// Its identifier, as `Microsoft.VCRedist.2015+.x64`.
    pub package: &'a str,
    /// The least version that will do, if any.
    pub min_version: Option<String>,
}

/// What the manifests say of a package besides what it records.
pub struct Manifest<'a> {
    /// The winget package, as `Regulad.Warlock`.
    pub package: &'a str,
    /// Its name, as winget shows it.
    pub name: &'a str,
    /// What wrote the manifests, for their first line: `warlock-msi`.
    pub generator: &'a str,
    /// The license, as an SPDX expression.
    pub license: &'a str,
    pub short_description: &'a str,
    pub privacy_url: Option<String>,
    /// Why the package has its dependencies, as a comment above them.
    pub dependencies_note: Option<&'a str>,
    pub dependencies: &'a [Dependency<'a>],
    /// The package's version in winget, where it isn't its ProductVersion:
    /// Koala's dates, as `2026.11.22`, which Windows Installer can't take
    /// (Koala's package records `26.11.22`). winget then knows the installed
    /// product by its ProductVersion, given as `AppsAndFeaturesEntries`'
    /// `DisplayVersion`. `None`: the ProductVersion is the version.
    pub package_version: Option<&'a str>,
}

/// winget's version for a version that's a release date
/// ([`crate::date_product_version`]'s): a later release of the day as a part
/// of its own, `2026.11.22.1` for `2026.11.22_1`, `33.2026.12.10.1` for
/// `33.2026.12.10_1`. winget takes `22_1` for 22 with a suffix, which it
/// ranks below 22 itself, as it ranks a pre-release (`Version::Part`'s
/// `operator<`, in winget-cli's `src/AppInstallerSharedLib/Versions.cpp`), so
/// `2026.11.22_1` would come before `2026.11.22`; a further part of 1 comes
/// after it. It's Koala's `winget_version` (`crates/koala-msi`).
pub fn date_package_version(version: &str) -> String {
    version.replacen('_', ".", 1)
}

/// Single-quoted YAML scalars: only `'` needs escaping, as `''`.
fn quoted(v: &str) -> String {
    format!("'{}'", v.replace('\'', "''"))
}

/// A YAML scalar, plain when it can't be read as anything but the text.
fn plain(v: &str) -> String {
    let safe = v.starts_with(|c: char| c.is_ascii_alphabetic())
        && v.chars().all(|c| c.is_ascii_alphanumeric() || " .-_+".contains(c))
        && !v.ends_with(' ');
    if safe { v.to_string() } else { quoted(v) }
}

/// One of a product's packages, for the processor it's built for.
pub struct Installer<'a> {
    pub architecture: Architecture,
    /// The package, as published.
    pub msi: &'a Path,
    /// Its Property table ([`crate::package_properties`]).
    pub properties: &'a BTreeMap<String, String>,
    /// Where winget downloads it from.
    pub url: &'a str,
}

/// What the manifests take from one package.
struct Package<'a> {
    architecture: Architecture,
    file: String,
    url: &'a str,
    sha256: String,
    product_version: &'a str,
    product_code: &'a str,
    upgrade_code: &'a str,
    publisher: &'a str,
}

impl<'a> Package<'a> {
    fn read(installer: &Installer<'a>) -> Result<Self> {
        let (msi, url, properties) = (installer.msi, installer.url, installer.properties);
        if !url.starts_with("https://") {
            return Err(format!("{url}: winget downloads installers over https").into());
        }
        let get = |k: &str| {
            properties.get(k).map(String::as_str).ok_or_else(|| format!("{}: no {k} property", msi.display()))
        };
        Ok(Self {
            architecture: installer.architecture,
            file: msi.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned()),
            url,
            sha256: Sha256::digest(std::fs::read(msi)?).iter().map(|b| format!("{b:02X}")).collect(),
            product_version: get("ProductVersion")?,
            product_code: get("ProductCode")?,
            upgrade_code: get("UpgradeCode")?,
            publisher: get("Manufacturer")?,
        })
    }
}

/// The three manifests, as (file name, text), for the x64 package at `msi`,
/// whose Property table is `properties` ([`crate::package_properties`]), to
/// be downloaded from `url`.
pub fn manifests(
    manifest: &Manifest,
    msi: &Path,
    properties: &BTreeMap<String, String>,
    url: &str,
) -> Result<Vec<(String, String)>> {
    manifests_for(manifest, &[Installer { architecture: Architecture::X64, msi, properties, url }])
}

/// The three manifests, as (file name, text), for a product's packages, one
/// for each processor, of which winget installs the computer's. They must
/// be of one version and one publisher. A single package's product code
/// and Apps and Features entry go at the installer manifest's top, as
/// winget-pkgs' manifests of one installer have them; several packages'
/// each go under its installer, as each build has a product code of its
/// own.
pub fn manifests_for(manifest: &Manifest, installers: &[Installer]) -> Result<Vec<(String, String)>> {
    let packages = installers.iter().map(Package::read).collect::<Result<Vec<_>>>()?;
    let first = packages.first().ok_or("winget's manifests need a package")?;
    for (i, p) in packages.iter().enumerate() {
        if packages[..i].iter().any(|q| q.architecture == p.architecture) {
            return Err(format!("{} is a second package for {}", p.file, p.architecture.winget()).into());
        }
        if (p.product_version, p.publisher) != (first.product_version, first.publisher) {
            return Err(format!(
                "{} is {} {}, and {} is {} {}: a product's packages are of one version and publisher",
                p.file, p.publisher, p.product_version, first.file, first.publisher, first.product_version
            )
            .into());
        }
    }
    let (product_version, publisher) = (first.product_version, first.publisher);
    let version = manifest.package_version.unwrap_or(product_version);
    // A package's product code and Apps and Features entry, each line after
    // `indent`, with the installed product's version where winget's differs
    // from it.
    let entry = |p: &Package, indent: &str| {
        let display_version = manifest
            .package_version
            .filter(|v| *v != product_version)
            .map_or_else(String::new, |_| format!("{indent}  DisplayVersion: {}\n", quoted(product_version)));
        format!(
            "{indent}ProductCode: {code}\n{indent}AppsAndFeaturesEntries:\n{indent}- Publisher: {}\n\
             {indent}  ProductCode: {code}\n{indent}  UpgradeCode: {}\n{display_version}",
            quoted(p.publisher),
            quoted(p.upgrade_code),
            code = quoted(p.product_code),
        )
    };
    let installer = |p: &Package, entry: &str| {
        format!(
            "- Architecture: {}\n  InstallerUrl: {}\n  InstallerSha256: {}\n{entry}",
            p.architecture.winget(),
            quoted(p.url),
            p.sha256
        )
    };
    let (top, installers): (String, String) = match &packages[..] {
        [one] => (entry(one, ""), installer(one, "")),
        several => (String::new(), several.iter().map(|p| installer(p, &entry(p, "  "))).collect()),
    };
    let files = packages.iter().map(|p| p.file.as_str()).collect::<Vec<_>>().join(" and ");
    let package = manifest.package;
    let header = |kind: &str| {
        format!(
            "# Written by {} for {files}.\n\
             # yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.{MANIFEST_VERSION}.schema.json\n\n\
             PackageIdentifier: {package}\nPackageVersion: {}\n",
            manifest.generator,
            quoted(version)
        )
    };
    let footer = |kind: &str| format!("ManifestType: {kind}\nManifestVersion: {MANIFEST_VERSION}\n");
    let mut dependencies = String::new();
    if !manifest.dependencies.is_empty() {
        if let Some(note) = manifest.dependencies_note {
            dependencies += &format!("# {note}\n");
        }
        dependencies += "Dependencies:\n  PackageDependencies:\n";
        for d in manifest.dependencies {
            dependencies += &format!("  - PackageIdentifier: {}\n", d.package);
            if let Some(min) = &d.min_version {
                dependencies += &format!("    MinimumVersion: {}\n", quoted(min));
            }
        }
    }
    let privacy = manifest.privacy_url.as_ref().map_or_else(String::new, |u| format!("PrivacyUrl: {}\n", quoted(u)));
    Ok(vec![
        (format!("{package}.yaml"), format!("{}DefaultLocale: en-US\n{}", header("version"), footer("version"))),
        (
            format!("{package}.installer.yaml"),
            format!(
                "{}InstallerType: msi\nScope: machine\nInstallModes:\n- interactive\n- silent\n- silentWithProgress\n\
                 UpgradeBehavior: install\n{dependencies}{top}Installers:\n{installers}{}",
                header("installer"),
                footer("installer")
            ),
        ),
        (
            format!("{package}.locale.en-US.yaml"),
            format!(
                "{}PackageLocale: en-US\nPublisher: {}\n{privacy}PackageName: {}\nLicense: {}\nShortDescription: {}\n{}",
                header("defaultLocale"),
                quoted(publisher),
                plain(manifest.name),
                quoted(manifest.license),
                quoted(manifest.short_description),
                footer("defaultLocale")
            ),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn properties() -> BTreeMap<String, String> {
        [("ProductVersion", "1.2.3"), ("ProductCode", "{P}"), ("UpgradeCode", "{U}"), ("Manufacturer", "Regulad")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn installer(m: &Manifest) -> String {
        // Any file stands in for the package: only its hash and name are read.
        let msi = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        manifests(m, &msi, &properties(), "https://example.com/x.msi").unwrap().swap_remove(1).1
    }

    #[test]
    fn dependencies_are_listed_with_their_least_versions() {
        let dependencies = [
            Dependency { package: "vadimgrn.usbip-win2", min_version: Some("0.9.8.0".into()) },
            Dependency { package: "Regulad.Warlock", min_version: None },
        ];
        let m = Manifest {
            package: "Regulad.Koala",
            name: "Koala",
            generator: "koala-msi",
            license: "AGPL-3.0-or-later",
            short_description: "d",
            privacy_url: None,
            dependencies_note: Some("What Koala needs."),
            dependencies: &dependencies,
            package_version: None,
        };
        let text = installer(&m);
        let expected = concat!(
            "UpgradeBehavior: install\n",
            "# What Koala needs.\n",
            "Dependencies:\n",
            "  PackageDependencies:\n",
            "  - PackageIdentifier: vadimgrn.usbip-win2\n",
            "    MinimumVersion: '0.9.8.0'\n",
            "  - PackageIdentifier: Regulad.Warlock\n",
            "ProductCode: '{P}'\n",
        );
        assert!(text.contains(expected), "{text}");
        let none = Manifest { dependencies: &[], ..m };
        assert!(installer(&none).contains("UpgradeBehavior: install\nProductCode: "));
    }

    #[test]
    fn only_https_will_do() {
        let m = Manifest {
            package: "A.B",
            name: "B",
            generator: "g",
            license: "MIT",
            short_description: "d",
            privacy_url: None,
            dependencies_note: None,
            dependencies: &[],
            package_version: None,
        };
        let msi = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(manifests(&m, &msi, &properties(), "http://example.com/x.msi").is_err());
    }

    /// A version of winget's own (a date) goes in every manifest, and the
    /// installed product is known by its ProductVersion; without one, the
    /// ProductVersion is the version, and there's no DisplayVersion.
    #[test]
    fn a_package_version_of_its_own_maps_the_product_version() {
        let m = Manifest {
            package: "Regulad.Koala",
            name: "Koala",
            generator: "koala-msi",
            license: "AGPL-3.0-or-later",
            short_description: "d",
            privacy_url: None,
            dependencies_note: None,
            dependencies: &[],
            package_version: Some("2026.11.22"),
        };
        let msi = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let all = manifests(&m, &msi, &properties(), "https://example.com/x.msi").unwrap();
        for (name, text) in &all {
            assert!(text.contains("PackageVersion: '2026.11.22'\n"), "{name}: {text}");
        }
        assert!(all[1].1.contains("  UpgradeCode: '{U}'\n  DisplayVersion: '1.2.3'\nInstallers:"), "{}", all[1].1);
        let same = Manifest { package_version: None, ..m };
        let text = installer(&same);
        assert!(text.contains("PackageVersion: '1.2.3'\n") && !text.contains("DisplayVersion"), "{text}");
    }

    fn product(package_version: Option<&'static str>) -> Manifest<'static> {
        Manifest {
            package: "Regulad.beamdump",
            name: "beamdump",
            generator: "beamdump-msi",
            license: "AGPL-3.0-or-later",
            short_description: "d",
            privacy_url: None,
            dependencies_note: None,
            dependencies: &[],
            package_version,
        }
    }

    /// Two files stand in for two packages, x64's and ARM64's: only their
    /// hashes and names are read.
    fn two(x64: &BTreeMap<String, String>, arm64: &BTreeMap<String, String>) -> Result<Vec<(String, String)>> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (a, b) = (root.join("Cargo.toml"), root.join("README.md"));
        manifests_for(
            &product(Some("2026.12.11")),
            &[
                Installer {
                    architecture: Architecture::X64,
                    msi: &a,
                    properties: x64,
                    url: "https://example.com/a.msi",
                },
                Installer {
                    architecture: Architecture::Arm64,
                    msi: &b,
                    properties: arm64,
                    url: "https://example.com/b.msi",
                },
            ],
        )
    }

    /// Packages for two processors: each installer with its architecture,
    /// its URL and hash, and its own product code and Apps and Features
    /// entry, which aren't at the top; the rest once.
    #[test]
    fn several_packages_are_one_installer_each() {
        let x64 = properties();
        let mut arm64 = properties();
        arm64.insert("ProductCode".into(), "{Q}".into());
        let all = two(&x64, &arm64).unwrap();
        let text = &all[1].1;
        assert!(text.starts_with("# Written by beamdump-msi for Cargo.toml and README.md.\n"), "{text}");
        let hash = |file: &str| -> String {
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
            Sha256::digest(std::fs::read(path).unwrap()).iter().map(|b| format!("{b:02X}")).collect()
        };
        let expected = format!(
            "UpgradeBehavior: install\nInstallers:\n\
             - Architecture: x64\n  InstallerUrl: 'https://example.com/a.msi'\n  InstallerSha256: {}\n\
             \x20 ProductCode: '{{P}}'\n  AppsAndFeaturesEntries:\n  - Publisher: 'Regulad'\n    ProductCode: '{{P}}'\n\
             \x20   UpgradeCode: '{{U}}'\n    DisplayVersion: '1.2.3'\n\
             - Architecture: arm64\n  InstallerUrl: 'https://example.com/b.msi'\n  InstallerSha256: {}\n\
             \x20 ProductCode: '{{Q}}'\n  AppsAndFeaturesEntries:\n  - Publisher: 'Regulad'\n    ProductCode: '{{Q}}'\n\
             \x20   UpgradeCode: '{{U}}'\n    DisplayVersion: '1.2.3'\n\
             ManifestType: installer\n",
            hash("Cargo.toml"),
            hash("README.md")
        );
        assert!(text.contains(&expected), "{text}");
        for (name, text) in &all {
            assert!(text.contains("PackageVersion: '2026.12.11'\n"), "{name}: {text}");
        }
    }

    /// One package's manifest has its product code at the top, as before
    /// there were several.
    #[test]
    fn one_package_keeps_its_product_code_at_the_top() {
        let text = installer(&product(None));
        assert!(
            text.contains(
                "UpgradeBehavior: install\nProductCode: '{P}'\nAppsAndFeaturesEntries:\n- Publisher: 'Regulad'\n  \
                 ProductCode: '{P}'\n  UpgradeCode: '{U}'\nInstallers:\n- Architecture: x64\n  InstallerUrl: \
                 'https://example.com/x.msi'\n  InstallerSha256: "
            ),
            "{text}"
        );
    }

    /// A product's packages are of one version and one publisher, and one
    /// for each processor.
    #[test]
    fn packages_that_dont_go_together_are_refused() {
        let mut older = properties();
        older.insert("ProductVersion".into(), "1.2.2".into());
        let e = two(&properties(), &older).unwrap_err().to_string();
        assert!(e.contains("one version and publisher"), "{e}");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (a, p) = (root.join("Cargo.toml"), properties());
        let same =
            Installer { architecture: Architecture::X64, msi: &a, properties: &p, url: "https://example.com/a.msi" };
        let again =
            Installer { architecture: Architecture::X64, msi: &a, properties: &p, url: "https://example.com/b.msi" };
        let e = manifests_for(&product(None), &[same, again]).unwrap_err().to_string();
        assert!(e.contains("a second package for x64"), "{e}");
        assert!(manifests_for(&product(None), &[]).is_err());
    }

    /// A later release of a day is a part of its own in winget, after the
    /// date's; a date alone is as it is.
    #[test]
    fn a_later_release_of_a_day_is_a_part_of_its_own() {
        assert_eq!(date_package_version("2026.11.22_1"), "2026.11.22.1");
        assert_eq!(date_package_version("33.2026.12.10_1"), "33.2026.12.10.1");
        assert_eq!(date_package_version("33.2026.12.10"), "33.2026.12.10");
    }

    #[test]
    fn names_are_plain_only_when_safe() {
        assert_eq!(plain("Warlock"), "Warlock");
        assert_eq!(plain("Koala 2"), "Koala 2");
        assert_eq!(plain("Koala: the app"), "'Koala: the app'");
        assert_eq!(plain("#1"), "'#1'");
        assert_eq!(plain("it's"), "'it''s'");
    }
}
