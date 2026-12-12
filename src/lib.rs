// SPDX-License-Identifier: GPL-2.0-only OR AGPL-3.0-or-later
//! fe-msi-kit: what it takes to write a Windows Installer package with
//! Windows' own tools only: the Windows Installer API (`msi.dll`) writes the
//! database and `makecab` packs the files. No WiX, no installer toolchain
//! (Parker, 2026-11-18). Warlock's builder, `warlock-msi`, uses it, and so
//! does Koala's (Parker, 2026-11-21). It began in Warlock, as
//! `warlock-msi-kit`, and moved to a repository of its own (Parker,
//! 2026-12-04).
//!
//! A builder fills in [`Table`]s, most of them begun by [`schema`]; its files
//! ([`Payload`], [`file_table`], [`media_table`]); its searches ([`Search`]),
//! the Visual C++ runtime's among them ([`VcRuntime`]); and its pages
//! ([`ui`]), whose license and privacy text comes from Markdown ([`rtf`]). A
//! [`Database`] then takes the tables, the files as one cabinet, any binaries
//! and the summary information. A package is for one processor
//! ([`Architecture`]): x64 or ARM64, whose Visual C++ runtime it needs
//! ([`VcRuntime::launch_condition_for`]). [`winget`] writes winget's
//! manifests for a finished package, or for a product's packages for both,
//! from what each package records ([`package_properties`]), with what each
//! needs of its own ([`winget::Installer::dependencies`]).
//!
//! [`notices`] writes the third-party notices a package installs: the
//! licenses of the crates built into the product's programs, which
//! cargo-about reads, and of what else the product says is built in.
//!
//! Tables are written as Windows Installer's own `.idt` text and imported
//! (`MsiDatabaseImportW`).

mod files;
mod msi;
pub mod notices;
pub mod rtf;
pub mod schema;
mod search;
pub mod ui;
pub mod winget;

use std::error::Error;

pub use files::{Payload, file_table, file_version, media_table, version_string, with_sizes};
pub use msi::{Database, Handle, Summary, check, new_guid, package_properties, record_string, wide, wide_path};
pub use search::{Search, VC_RUNTIME_PACKAGE, VC_RUNTIME_PACKAGE_ARM64, VcRuntime, linker_version, runtime_min};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

// The values of the tables' attribute and type columns, by the names
// Windows Installer's documentation gives them.

/// `msidbComponentAttributes64bit`.
pub const COMPONENT_64BIT: i32 = 256;
/// `msidbFileAttributesVital`.
pub const FILE_VITAL: i32 = 512;
/// Custom action type 1: a function of a DLL in the Binary table.
pub const CA_DLL: i32 = 1;
/// Custom action type 18: an EXE installed with the product, its Source a
/// File key.
pub const CA_EXE_FILE: i32 = 18;
/// `msidbCustomActionTypeContinue`: the exit code doesn't fail the install.
pub const CA_CONTINUE: i32 = 64;
/// `msidbCustomActionTypeRollback`: runs only if the install rolls back.
pub const CA_ROLLBACK: i32 = 256;
/// `msidbCustomActionTypeInScript`: deferred, run from the install script.
pub const CA_DEFERRED: i32 = 1024;
/// `msidbCustomActionTypeNoImpersonate`: a deferred action runs as SYSTEM,
/// not as the user.
pub const CA_NO_IMPERSONATE: i32 = 2048;
/// `msidbUpgradeAttributesMigrateFeatures`.
pub const UPGRADE_MIGRATE_FEATURES: i32 = 1;
/// `msidbUpgradeAttributesOnlyDetect`.
pub const UPGRADE_ONLY_DETECT: i32 = 2;
/// `msidbUpgradeAttributesVersionMinInclusive`.
pub const UPGRADE_MIN_INCLUSIVE: i32 = 0x100;
/// `msidbUpgradeAttributesVersionMaxInclusive`.
pub const UPGRADE_MAX_INCLUSIVE: i32 = 0x200;
/// `msidbRegistryRootLocalMachine`, in the Registry and RegLocator tables.
pub const HKLM: i32 = 2;
/// `msidbLocatorTypeDirectory`: the value is a folder, which must exist.
pub const LOCATOR_DIRECTORY: i32 = 0;
/// `msidbLocatorTypeFileName`: a component's key path is a file.
pub const LOCATOR_FILE: i32 = 1;
/// `msidbLocatorType64bit`: the 64-bit registry, not the 32-bit view.
pub const LOCATOR_64BIT: i32 = 16;
/// `SERVICE_WIN32_OWN_PROCESS`.
pub const SERVICE_OWN_PROCESS: i32 = 0x10;
/// `SERVICE_AUTO_START`.
pub const SERVICE_AUTO_START: i32 = 2;
/// `SERVICE_ERROR_NORMAL`.
pub const SERVICE_ERROR_NORMAL: i32 = 1;
/// ServiceControl event `msidbServiceControlEventStart`: start on install.
pub const SERVICE_START_INSTALL: i32 = 1;
/// ... `msidbServiceControlEventStop`: stop on install.
pub const SERVICE_STOP_INSTALL: i32 = 2;
/// ... `msidbServiceControlEventUninstallStop`: stop on uninstall.
pub const SERVICE_STOP_UNINSTALL: i32 = 32;
/// ... `msidbServiceControlEventUninstallDelete`: delete on uninstall.
pub const SERVICE_DELETE_UNINSTALL: i32 = 128;
/// MsiServiceConfig event `msidbServiceConfigEventInstall`.
pub const SERVICE_CONFIG_INSTALL: i32 = 1;
/// ... `msidbServiceConfigEventReinstall`.
pub const SERVICE_CONFIG_REINSTALL: i32 = 4;
/// MsiServiceConfig type: `ChangeServiceConfig2`'s info level
/// `SERVICE_CONFIG_DELAYED_AUTO_START_INFO`.
pub const SERVICE_CONFIG_DELAYED_AUTO_START: i32 = 3;
/// ... `SERVICE_CONFIG_FAILURE_ACTIONS_FLAG`.
pub const SERVICE_CONFIG_FAILURE_ACTIONS_FLAG: i32 = 4;
/// ... `SERVICE_CONFIG_SERVICE_SID_INFO`.
pub const SERVICE_CONFIG_SERVICE_SID: i32 = 5;
/// ... `SERVICE_CONFIG_REQUIRED_PRIVILEGES_INFO`.
pub const SERVICE_CONFIG_REQUIRED_PRIVILEGES: i32 = 6;

/// A processor a package is built for. A package holds one platform
/// (the Template Summary property refuses two), so a product built for
/// both is two packages, which [`winget::manifests_for`] lists together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Architecture {
    X64,
    Arm64,
}

impl Architecture {
    /// Every one, in the order manifests list them.
    pub const ALL: [Self; 2] = [Self::X64, Self::Arm64];

    /// The one for Rust's `target_arch` (`std::env::consts::ARCH`):
    /// `x86_64` or `aarch64`.
    pub fn from_target_arch(arch: &str) -> Option<Self> {
        match arch {
            "x86_64" => Some(Self::X64),
            "aarch64" => Some(Self::Arm64),
            _ => None,
        }
    }

    /// The platform in [`Summary::template`], before its `;`, as the
    /// Template Summary property names it: `x64`, `Arm64`.
    pub fn platform(self) -> &'static str {
        match self {
            Self::X64 => "x64",
            Self::Arm64 => "Arm64",
        }
    }

    /// winget's name for it, as an installer's `Architecture`: `x64`,
    /// `arm64`.
    pub fn winget(self) -> &'static str {
        match self {
            Self::X64 => "x64",
            Self::Arm64 => "arm64",
        }
    }
}

/// A cell: `None` is null.
pub type Cell = Option<String>;

/// A text cell.
pub fn s(v: &str) -> Cell {
    Some(v.to_string())
}

/// A number cell.
pub fn n(v: i32) -> Cell {
    Some(v.to_string())
}

/// One table: its columns as (name, `.idt` type), its primary key, its rows.
pub struct Table {
    pub name: &'static str,
    pub columns: &'static [(&'static str, &'static str)],
    pub keys: &'static [&'static str],
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    pub fn new(
        name: &'static str,
        columns: &'static [(&'static str, &'static str)],
        keys: &'static [&'static str],
    ) -> Self {
        Self { name, columns, keys, rows: Vec::new() }
    }

    /// Adds a row, a cell for each column.
    pub fn row(&mut self, cells: Vec<Cell>) -> &mut Self {
        assert_eq!(cells.len(), self.columns.len(), "a {} row", self.name);
        self.rows.push(cells);
        self
    }

    /// The table as `.idt` text: column names, types, the table and its
    /// keys, then a line per row, tab-separated, a null being empty.
    pub fn idt(&self) -> Result<String> {
        let mut out = String::new();
        let line = |cells: Vec<&str>| cells.join("\t") + "\r\n";
        out += &line(self.columns.iter().map(|c| c.0).collect());
        out += &line(self.columns.iter().map(|c| c.1).collect());
        out += &line(std::iter::once(self.name).chain(self.keys.iter().copied()).collect());
        for row in &self.rows {
            for cell in row.iter().flatten() {
                if !cell.is_ascii() || cell.contains(['\t', '\r', '\n']) {
                    return Err(format!("{}: {cell:?} needs escaping this builder doesn't do", self.name).into());
                }
            }
            out += &line(row.iter().map(|c| c.as_deref().unwrap_or("")).collect());
        }
        Ok(out)
    }
}

/// A sequence table (`InstallUISequence`, `InstallExecuteSequence`, ...):
/// each action with its condition and number.
pub fn sequence(name: &'static str, actions: &[(&str, Option<&str>, i32)]) -> Table {
    let mut t = schema::sequence(name);
    for (action, condition, number) in actions {
        t.row(vec![s(action), condition.map(str::to_string), n(*number)]);
    }
    t
}

/// `version` if Windows Installer takes it as a ProductVersion:
/// major.minor.build, numbers only, at most 255.255.65535, so no
/// pre-release or build suffixes.
pub fn product_version(version: &str) -> Result<&str> {
    let parts: Vec<&str> = version.split('.').collect();
    let fits = parts.len() == 3
        && parts[0].parse::<u8>().is_ok()
        && parts[1].parse::<u8>().is_ok()
        && parts[2].parse::<u16>().is_ok();
    if !fits {
        return Err(format!("{version} isn't a version Windows Installer takes (major.minor.build)").into());
    }
    Ok(version)
}

/// The ProductVersion for a version that's a release date, which
/// [`product_version`]'s major.minor.build can't hold as it is:
/// - `YYYY.M.D`, or a later release of the same day, `YYYY.M.D_N` (`_1` to
///   `_99`): the year less 2000, the month, and the day times 100 plus that
///   number, as Koala's releases have it (Parker, 2026-11-22). `26.11.2200`
///   for `2026.11.22`, `26.11.2201` for `2026.11.22_1`.
/// - `HOST.YYYY.M.D`, after the major version of the host it's built for,
///   up to 255, as ChronoTV's have it, after OBS's (Parker, 2026-12-10), or a
///   later release of the same day, `HOST.YYYY.M.D_N` (`_1` to `_9`), as
///   Parker asked for ChronoTV (2026-12-10): that major, the year less 2000,
///   and the month times 100 plus the day, times 10, plus that number.
///   `33.26.12100` for `33.2026.12.10`, `33.26.12101` for `33.2026.12.10_1`.
///   The build number, at most 65535, has no room for more than nine later
///   releases of a day after the month and day. ChronoTV's first,
///   `33.2026.12.10`, recorded `33.26.1210`, which comes before them all.
///
/// Upgrades compare them part by part, and they keep the dates' order from
/// 2000 to 2255, and the host's ahead of it.
pub fn date_product_version(version: &str) -> Result<String> {
    let bad = || {
        format!(
            "{version} isn't a date version: YYYY.M.D, YYYY.M.D_N (N from 1 to 99), HOST.YYYY.M.D, or HOST.YYYY.M.D_N \
             (N from 1 to 9)"
        )
    };
    let (date, number) = match version.split_once('_') {
        Some((date, n)) => (date, Some(n.parse::<u32>().ok().filter(|n| (1..=99).contains(n)).ok_or_else(bad)?)),
        None => (version, None),
    };
    let parts: Vec<u32> = date.split('.').map(str::parse).collect::<std::result::Result<_, _>>().map_err(|_| bad())?;
    let (host, year, month, day) = match parts[..] {
        [year, month, day] => (None, year, month, day),
        [host, year, month, day] if host <= 255 && number.is_none_or(|n| n <= 9) => (Some(host), year, month, day),
        _ => return Err(bad().into()),
    };
    if !(2000..=2255).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(bad().into());
    }
    let mapped = match host {
        None => format!("{}.{month}.{}", year - 2000, day * 100 + number.unwrap_or(0)),
        Some(host) => format!("{host}.{}.{}", year - 2000, (month * 100 + day) * 10 + number.unwrap_or(0)),
    };
    Ok(product_version(&mapped)?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_is_idt_text() {
        let mut t = schema::property();
        t.row(vec![s("ProductName"), s("Warlock")]).row(vec![s("Empty"), None]);
        assert_eq!(
            t.idt().unwrap(),
            "Property\tValue\r\ns72\tl0\r\nProperty\tProperty\r\nProductName\tWarlock\r\nEmpty\t\r\n"
        );
    }

    #[test]
    fn cells_idt_cant_carry_are_refused() {
        for bad in ["a\tb", "a\nb", "é"] {
            let mut t = schema::property();
            t.row(vec![s("P"), s(bad)]);
            assert!(t.idt().is_err(), "{bad:?}");
        }
    }

    /// The names each consumer takes: Rust's `target_arch`, the Template
    /// Summary property's platform, and winget's.
    #[test]
    fn architectures_are_named_as_each_consumer_names_them() {
        assert_eq!(Architecture::from_target_arch("x86_64"), Some(Architecture::X64));
        assert_eq!(Architecture::from_target_arch("aarch64"), Some(Architecture::Arm64));
        assert_eq!(Architecture::from_target_arch("x86"), None);
        assert_eq!(Architecture::X64.platform(), "x64");
        assert_eq!(Architecture::Arm64.platform(), "Arm64");
        assert_eq!(Architecture::X64.winget(), "x64");
        assert_eq!(Architecture::Arm64.winget(), "arm64");
        assert!(
            Architecture::from_target_arch(std::env::consts::ARCH).is_some(),
            "the kit runs on Windows x64 or ARM64"
        );
    }

    #[test]
    fn product_versions_are_three_small_numbers() {
        assert!(product_version("0.2.5").is_ok());
        assert!(product_version("255.255.65535").is_ok());
        for bad in ["0.2", "0.2.5.1", "256.0.0", "0.2.5-rc.1", "1.0.65536"] {
            assert!(product_version(bad).is_err(), "{bad}");
        }
    }

    /// A date's ProductVersion, a later release's of the same day, and one
    /// after a host's major version; anything else, refused.
    #[test]
    fn dates_are_product_versions() {
        assert_eq!(date_product_version("2026.11.22").unwrap(), "26.11.2200");
        assert_eq!(date_product_version("2026.11.22_1").unwrap(), "26.11.2201");
        assert_eq!(date_product_version("2027.1.5").unwrap(), "27.1.500");
        assert_eq!(date_product_version("33.2026.12.10").unwrap(), "33.26.12100");
        assert_eq!(date_product_version("33.2026.12.10_1").unwrap(), "33.26.12101");
        assert_eq!(date_product_version("33.2027.1.5").unwrap(), "33.27.1050");
        assert_eq!(date_product_version("255.2255.12.31_9").unwrap(), "255.255.12319");
        for bad in [
            "0.0.0",
            "2026.13.1",
            "2026.0.1",
            "2026.1.32",
            "1999.12.31",
            "2256.1.1",
            "2026.11.22_0",
            "2026.11.22_100",
            "2026.11.22_x",
            "2026.11",
            "256.2026.12.10",
            "33.2026.12.10_0",
            "33.2026.12.10_10",
            "1.33.2026.12.10",
        ] {
            assert!(date_product_version(bad).is_err(), "{bad}");
        }
    }

    /// Upgrades compare ProductVersions as numbers, part by part, so they
    /// keep the releases' order: Koala's from its first, 2026.11.22, which
    /// recorded 26.11.22; ChronoTV's from 0.2.0, the last before its dates,
    /// and by OBS's major first, and from its first date, 33.2026.12.10, which
    /// recorded 33.26.1210.
    #[test]
    fn date_product_versions_keep_the_releases_order() {
        let as_numbers = |v: &str| v.split('.').map(|p| p.parse::<u32>().unwrap()).collect::<Vec<_>>();
        let ordered = |first: &str, later: &[&str]| {
            let versions: Vec<Vec<u32>> = std::iter::once(as_numbers(first))
                .chain(later.iter().map(|d| as_numbers(&date_product_version(d).unwrap())))
                .collect();
            assert!(versions.is_sorted(), "{versions:?}");
        };
        ordered("26.11.22", &["2026.11.22", "2026.11.22_1", "2026.11.22_2", "2026.11.23", "2026.12.1", "2027.1.1"]);
        ordered("0.2.0", &["33.2026.12.10", "33.2026.12.11", "33.2027.1.5", "34.2026.6.1"]);
        ordered(
            "33.26.1210",
            &[
                "33.2026.12.10_1",
                "33.2026.12.10_9",
                "33.2026.12.11",
                "33.2026.12.11_1",
                "33.2026.12.31_9",
                "33.2027.1.1",
            ],
        );
    }
}
