// SPDX-License-Identifier: GPL-2.0-only OR AGPL-3.0-or-later
//! winget's three manifests (version, installer, default locale) for a
//! finished package, or for a product's packages for several processors
//! ([`manifests_for`]), from what each package itself records (version,
//! product and upgrade codes, manufacturer) and its SHA-256. So they're
//! written for the packages as published: after signing, which changes the
//! hash. Each package can need winget packages of its own besides the
//! product's ([`Installer::dependencies`]), as the Visual C++ runtime is a
//! winget package for each processor ([`crate::VcRuntime::dependency_for`]).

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
    /// The winget packages every package of the product needs. One that
    /// only some need, such as the runtime of one processor, is theirs
    /// ([`Installer::dependencies`]).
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
    /// The winget packages this package needs besides the product's
    /// ([`Manifest::dependencies`]): the Visual C++ runtime for its
    /// processor, say ([`crate::VcRuntime::dependency_for`]).
    pub dependencies: &'a [Dependency<'a>],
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
    dependencies: &'a [Dependency<'a>],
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
            dependencies: installer.dependencies,
        })
    }
}

/// A package's own dependencies, then the product's.
fn all_dependencies<'a>(own: &'a [Dependency<'a>], product: &'a [Dependency<'a>]) -> Vec<&'a Dependency<'a>> {
    own.iter().chain(product).collect()
}

/// The three manifests, as (file name, text), for the x64 package at `msi`,
/// whose Property table is `properties` ([`crate::package_properties`]), to
/// be downloaded from `url`. Its dependencies are the manifest's.
pub fn manifests(
    manifest: &Manifest,
    msi: &Path,
    properties: &BTreeMap<String, String>,
    url: &str,
) -> Result<Vec<(String, String)>> {
    manifests_for(manifest, &[Installer { architecture: Architecture::X64, msi, properties, url, dependencies: &[] }])
}

/// The three manifests, as (file name, text), for a product's packages, one
/// for each processor, of which winget installs the computer's. They must
/// be of one version and one publisher.
///
/// A single package's product code, Apps and Features entry and
/// dependencies, its own and then the product's, go at the installer
/// manifest's top, as winget-pkgs' manifests of one installer have them.
/// Several packages' product codes and entries each go under its installer,
/// as each build has a product code of its own. Their dependencies stay at
/// the top while none has any of its own. Otherwise each installer lists
/// all of its own, then the product's, and the top lists none: an
/// installer's `Dependencies` replace the top's, not add to them ("Clear
/// dependencies as installer specific overrides root", in
/// `ManifestYamlPopulator::PopulateManifestInternal`, winget-cli's
/// `src/AppInstallerCommonCore/Manifest/ManifestYamlPopulator.cpp`, at
/// `630ec84`). The schema the manifests are written to, 1.10.0, takes
/// `Dependencies` at either level (`manifest.installer.1.10.0.json`'s root
/// and its `Installer` definition, in winget-cli's `schemas/JSON`).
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
        let all = all_dependencies(p.dependencies, manifest.dependencies);
        if let Some(twice) = all.iter().enumerate().find(|(j, d)| all[..*j].iter().any(|e| e.package == d.package)) {
            return Err(format!("{} depends on {} twice", p.file, twice.1.package).into());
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
    // Dependencies, each line after `indent`, under the note.
    let dependencies = |list: &[&Dependency], indent: &str| {
        let mut out = String::new();
        if list.is_empty() {
            return out;
        }
        if let Some(note) = manifest.dependencies_note {
            out += &format!("{indent}# {note}\n");
        }
        out += &format!("{indent}Dependencies:\n{indent}  PackageDependencies:\n");
        for d in list {
            out += &format!("{indent}  - PackageIdentifier: {}\n", d.package);
            if let Some(min) = &d.min_version {
                out += &format!("{indent}    MinimumVersion: {}\n", quoted(min));
            }
        }
        out
    };
    let (top, installers): (String, String) = match &packages[..] {
        [one] => (
            dependencies(&all_dependencies(one.dependencies, manifest.dependencies), "") + &entry(one, ""),
            installer(one, ""),
        ),
        several if several.iter().all(|p| p.dependencies.is_empty()) => (
            dependencies(&manifest.dependencies.iter().collect::<Vec<_>>(), ""),
            several.iter().map(|p| installer(p, &entry(p, "  "))).collect(),
        ),
        several => (
            String::new(),
            several
                .iter()
                .map(|p| {
                    let all = all_dependencies(p.dependencies, manifest.dependencies);
                    installer(p, &(dependencies(&all, "  ") + &entry(p, "  ")))
                })
                .collect(),
        ),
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
    let privacy = manifest.privacy_url.as_ref().map_or_else(String::new, |u| format!("PrivacyUrl: {}\n", quoted(u)));
    Ok(vec![
        (format!("{package}.yaml"), format!("{}DefaultLocale: en-US\n{}", header("version"), footer("version"))),
        (
            format!("{package}.installer.yaml"),
            format!(
                "{}InstallerType: msi\nScope: machine\nInstallModes:\n- interactive\n- silent\n- silentWithProgress\n\
                 UpgradeBehavior: install\n{top}Installers:\n{installers}{}",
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

    /// Two files stand in for two packages, x64's and ARM64's, each with its
    /// Property table and its own dependencies: only their hashes and names
    /// are read.
    fn two_for(
        manifest: &Manifest,
        x64: (&BTreeMap<String, String>, &[Dependency]),
        arm64: (&BTreeMap<String, String>, &[Dependency]),
    ) -> Result<Vec<(String, String)>> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (a, b) = (root.join("Cargo.toml"), root.join("README.md"));
        manifests_for(
            manifest,
            &[
                Installer {
                    architecture: Architecture::X64,
                    msi: &a,
                    properties: x64.0,
                    url: "https://example.com/a.msi",
                    dependencies: x64.1,
                },
                Installer {
                    architecture: Architecture::Arm64,
                    msi: &b,
                    properties: arm64.0,
                    url: "https://example.com/b.msi",
                    dependencies: arm64.1,
                },
            ],
        )
    }

    /// [`two_for`], with no dependencies.
    fn two(x64: &BTreeMap<String, String>, arm64: &BTreeMap<String, String>) -> Result<Vec<(String, String)>> {
        two_for(&product(Some("2026.12.11")), (x64, &[]), (arm64, &[]))
    }

    /// The SHA-256 a file of the crate's stands in with.
    fn hash(file: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(file);
        Sha256::digest(std::fs::read(path).unwrap()).iter().map(|b| format!("{b:02X}")).collect()
    }

    /// A package's own dependency on the Visual C++ runtime's winget
    /// `package`, as ChronoTV's packages have one for each processor.
    fn runtime(package: &str) -> [Dependency<'_>; 1] {
        [Dependency { package, min_version: Some("14.50.0.0".into()) }]
    }

    /// OBS Studio, which ChronoTV's packages need on either processor.
    const OBS: Dependency<'static> = Dependency { package: "OBSProject.OBSStudio", min_version: None };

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
        let x64 = |url: &'static str| Installer {
            architecture: Architecture::X64,
            msi: &a,
            properties: &p,
            url,
            dependencies: &[],
        };
        let e = manifests_for(&product(None), &[x64("https://example.com/a.msi"), x64("https://example.com/b.msi")])
            .unwrap_err()
            .to_string();
        assert!(e.contains("a second package for x64"), "{e}");
        assert!(manifests_for(&product(None), &[]).is_err());
    }

    /// Packages for two processors, each with a dependency of its own: each
    /// installer lists its own, then the product's, under the note, since
    /// winget takes an installer's for all it needs; and the top lists none.
    /// A package with none of its own lists the product's.
    #[test]
    fn each_package_lists_its_own_dependencies_then_the_products() {
        let shared = [OBS];
        let manifest = Manifest {
            dependencies_note: Some("What beamdump needs."),
            dependencies: &shared,
            ..product(Some("2026.12.11"))
        };
        let (x64, arm64) = (runtime("Microsoft.VCRedist.2015+.x64"), runtime("Microsoft.VCRedist.2015+.arm64"));
        let mut arm64_properties = properties();
        arm64_properties.insert("ProductCode".into(), "{Q}".into());
        let all = two_for(&manifest, (&properties(), &x64), (&arm64_properties, &arm64)).unwrap();
        let expected = format!(
            "UpgradeBehavior: install\nInstallers:\n\
             - Architecture: x64\n  InstallerUrl: 'https://example.com/a.msi'\n  InstallerSha256: {}\n\
             \x20 # What beamdump needs.\n  Dependencies:\n    PackageDependencies:\n\
             \x20   - PackageIdentifier: Microsoft.VCRedist.2015+.x64\n      MinimumVersion: '14.50.0.0'\n\
             \x20   - PackageIdentifier: OBSProject.OBSStudio\n\
             \x20 ProductCode: '{{P}}'\n  AppsAndFeaturesEntries:\n  - Publisher: 'Regulad'\n    ProductCode: '{{P}}'\n\
             \x20   UpgradeCode: '{{U}}'\n    DisplayVersion: '1.2.3'\n\
             - Architecture: arm64\n  InstallerUrl: 'https://example.com/b.msi'\n  InstallerSha256: {}\n\
             \x20 # What beamdump needs.\n  Dependencies:\n    PackageDependencies:\n\
             \x20   - PackageIdentifier: Microsoft.VCRedist.2015+.arm64\n      MinimumVersion: '14.50.0.0'\n\
             \x20   - PackageIdentifier: OBSProject.OBSStudio\n\
             \x20 ProductCode: '{{Q}}'\n  AppsAndFeaturesEntries:\n  - Publisher: 'Regulad'\n    ProductCode: '{{Q}}'\n\
             \x20   UpgradeCode: '{{U}}'\n    DisplayVersion: '1.2.3'\n\
             ManifestType: installer\n",
            hash("Cargo.toml"),
            hash("README.md")
        );
        assert!(all[1].1.contains(&expected), "{}", all[1].1);

        let all = two_for(&manifest, (&properties(), &x64), (&arm64_properties, &[])).unwrap();
        let expected = format!(
            "- Architecture: arm64\n  InstallerUrl: 'https://example.com/b.msi'\n  InstallerSha256: {}\n\
             \x20 # What beamdump needs.\n  Dependencies:\n    PackageDependencies:\n\
             \x20   - PackageIdentifier: OBSProject.OBSStudio\n  ProductCode: '{{Q}}'\n",
            hash("README.md")
        );
        assert!(all[1].1.contains("UpgradeBehavior: install\nInstallers:\n"), "{}", all[1].1);
        assert!(all[1].1.contains(&expected), "{}", all[1].1);
    }

    /// Several packages with no dependencies of their own list the
    /// product's once, at the top, as before a package could have its own.
    #[test]
    fn packages_without_their_own_dependencies_list_the_products_at_the_top() {
        let shared = [OBS];
        let manifest = Manifest { dependencies: &shared, ..product(Some("2026.12.11")) };
        let all = two_for(&manifest, (&properties(), &[]), (&properties(), &[])).unwrap();
        let text = &all[1].1;
        assert!(
            text.contains(
                "UpgradeBehavior: install\nDependencies:\n  PackageDependencies:\n  - PackageIdentifier: \
                 OBSProject.OBSStudio\nInstallers:\n- Architecture: x64\n"
            ),
            "{text}"
        );
        assert!(!text.contains("  Dependencies:"), "an installer's own: {text}");
    }

    /// One package's own dependencies go at the top, before the product's,
    /// so a builder that moves the runtime from the product's to its one
    /// package's writes the same manifests.
    #[test]
    fn one_packages_own_dependencies_go_at_the_top_before_the_products() {
        let (msi, p, url) = (Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"), properties(), "https://x.com/a");
        let (x64, shared) = (runtime("Microsoft.VCRedist.2015+.x64"), [OBS]);
        let own = Manifest { dependencies: &shared, ..product(None) };
        let installer =
            Installer { architecture: Architecture::X64, msi: &msi, properties: &p, url, dependencies: &x64 };
        let moved = manifests_for(&own, &[installer]).unwrap();
        let [runtime] = runtime("Microsoft.VCRedist.2015+.x64");
        let both = [runtime, OBS];
        let product_wide = Manifest { dependencies: &both, ..product(None) };
        assert_eq!(moved, manifests(&product_wide, &msi, &p, url).unwrap());
    }

    /// A package depends on a winget package once: not as its own and as
    /// the product's too.
    #[test]
    fn a_dependency_twice_is_refused() {
        let shared = [OBS];
        let manifest = Manifest { dependencies: &shared, ..product(None) };
        let e = two_for(&manifest, (&properties(), &[OBS]), (&properties(), &[])).unwrap_err().to_string();
        assert!(e.contains("Cargo.toml depends on OBSProject.OBSStudio twice"), "{e}");
    }

    /// One package's three manifests, whole, as [`manifests`] wrote them
    /// before a package could have dependencies of its own (`1c5b8eb`, the
    /// commit Koala and ChronoTV pinned), so they stay byte for byte the same
    /// for a builder that writes them for one package.
    #[test]
    fn one_package_writes_what_it_always_did() {
        let dir = tempfile::Builder::new().prefix("fe-msi-kit-winget-").tempdir().unwrap();
        let msi = dir.path().join("koala.msi");
        std::fs::write(&msi, b"a package").unwrap();
        // The SHA-256 of `a package`, from PowerShell 7.6.11's
        // `[Security.Cryptography.SHA256]::HashData()`.
        let sha256 = "C0CD5CCFDB563A59366E33E73001B78FDB8CCA5A6C48E2F90FFFCDE44B81F1F6";
        let dependencies = [
            Dependency { package: "Microsoft.VCRedist.2015+.x64", min_version: Some("14.50.0.0".into()) },
            Dependency { package: "Regulad.Warlock", min_version: None },
        ];
        let m = Manifest {
            package: "Regulad.Koala",
            name: "Koala",
            generator: "koala-msi",
            license: "AGPL-3.0-or-later",
            short_description: "d",
            privacy_url: Some("https://example.com/privacy".into()),
            dependencies_note: Some("What Koala needs."),
            dependencies: &dependencies,
            package_version: Some("2026.11.22"),
        };
        let header = |kind: &str| {
            format!(
                "# Written by koala-msi for koala.msi.\n\
                 # yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.1.10.0.schema.json\n\n\
                 PackageIdentifier: Regulad.Koala\nPackageVersion: '2026.11.22'\n"
            )
        };
        let expected = [
            (
                "Regulad.Koala.yaml".to_string(),
                format!("{}DefaultLocale: en-US\nManifestType: version\nManifestVersion: 1.10.0\n", header("version")),
            ),
            (
                "Regulad.Koala.installer.yaml".to_string(),
                format!(
                    "{}InstallerType: msi\nScope: machine\nInstallModes:\n- interactive\n- silent\n- silentWithProgress\n\
                     UpgradeBehavior: install\n# What Koala needs.\nDependencies:\n  PackageDependencies:\n\
                     \x20 - PackageIdentifier: Microsoft.VCRedist.2015+.x64\n    MinimumVersion: '14.50.0.0'\n\
                     \x20 - PackageIdentifier: Regulad.Warlock\n\
                     ProductCode: '{{P}}'\nAppsAndFeaturesEntries:\n- Publisher: 'Regulad'\n  ProductCode: '{{P}}'\n\
                     \x20 UpgradeCode: '{{U}}'\n  DisplayVersion: '1.2.3'\n\
                     Installers:\n- Architecture: x64\n  InstallerUrl: 'https://example.com/koala.msi'\n\
                     \x20 InstallerSha256: {sha256}\nManifestType: installer\nManifestVersion: 1.10.0\n",
                    header("installer")
                ),
            ),
            (
                "Regulad.Koala.locale.en-US.yaml".to_string(),
                format!(
                    "{}PackageLocale: en-US\nPublisher: 'Regulad'\nPrivacyUrl: 'https://example.com/privacy'\n\
                     PackageName: Koala\nLicense: 'AGPL-3.0-or-later'\nShortDescription: 'd'\n\
                     ManifestType: defaultLocale\nManifestVersion: 1.10.0\n",
                    header("defaultLocale")
                ),
            ),
        ];
        let written = manifests(&m, &msi, &properties(), "https://example.com/koala.msi").unwrap();
        assert_eq!(written, expected);
        dir.close().unwrap();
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
