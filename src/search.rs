// SPDX-License-Identifier: GPL-2.0-only OR AGPL-3.0-or-later
//! What a package looks for before it installs (AppSearch): files, registry
//! values, installed components; and the Visual C++ runtime, which a fresh
//! Windows lacks.

use std::path::Path;

use crate::{Architecture, Result, Table, n, s, schema, winget};

/// The AppSearch table and the locator tables its signatures come from.
/// Each method adds a signature, and an AppSearch row for each property the
/// search sets when it finds it.
pub struct Search {
    pub app_search: Table,
    pub signature: Table,
    pub dr_locator: Table,
    pub reg_locator: Table,
    pub comp_locator: Table,
}

impl Default for Search {
    fn default() -> Self {
        Self {
            app_search: schema::app_search(),
            signature: schema::signature(),
            dr_locator: schema::dr_locator(),
            reg_locator: schema::reg_locator(),
            comp_locator: schema::comp_locator(),
        }
    }
}

impl Search {
    pub fn new() -> Self {
        Self::default()
    }

    fn sets(&mut self, signature: &str, properties: &[&str]) {
        for property in properties {
            self.app_search.row(vec![s(property), s(signature)]);
        }
    }

    /// The file `file_name` (`short|long`) in `folder` itself, which may
    /// name properties (`[System64Folder]`), at `min_version` or later if
    /// given: each of `properties` gets its path.
    ///
    /// A file whose version equals `min_version` passes only if its
    /// language matches the Signature's, which is left null; so a floor a
    /// real file can equal goes one below it, as Microsoft's documentation
    /// of the Signature table says (2.0.2600.1182 for 2.0.2600.1183).
    pub fn file(
        &mut self,
        signature: &str,
        file_name: &str,
        min_version: Option<&str>,
        folder: &str,
        properties: &[&str],
    ) -> &mut Self {
        self.file_in(signature, file_name, min_version, None, folder, properties)
    }

    /// The file `file_name` in `path`, a folder under the one another
    /// search finds (`parent`: a [`Search::registry`] signature read as a
    /// folder, say), at `min_version` or later as [`Search::file`] takes it:
    /// each of `properties` gets its path. Found only if the parent is.
    /// That other search needs no properties of its own.
    ///
    /// For a product that records its folder in the registry, which a file
    /// under it then says the version of.
    pub fn file_under(
        &mut self,
        signature: &str,
        file_name: &str,
        min_version: Option<&str>,
        parent: &str,
        path: &str,
        properties: &[&str],
    ) -> &mut Self {
        self.file_in(signature, file_name, min_version, Some(parent), path, properties)
    }

    fn file_in(
        &mut self,
        signature: &str,
        file_name: &str,
        min_version: Option<&str>,
        parent: Option<&str>,
        path: &str,
        properties: &[&str],
    ) -> &mut Self {
        self.sets(signature, properties);
        let min = min_version.map(str::to_string);
        self.signature.row(vec![s(signature), s(file_name), min, None, None, None, None, None, None]);
        self.dr_locator.row(vec![s(signature), parent.map(str::to_string), s(path), n(0)]);
        self
    }

    /// The registry value `name` under `key` (`root` [`crate::HKLM`]; `""`
    /// for the key's default value), read as `kind` says
    /// ([`crate::LOCATOR_DIRECTORY`], [`crate::LOCATOR_64BIT`], ...): each
    /// of `properties` gets it.
    pub fn registry(
        &mut self,
        signature: &str,
        root: i32,
        key: &str,
        name: &str,
        kind: i32,
        properties: &[&str],
    ) -> &mut Self {
        self.sets(signature, properties);
        self.reg_locator.row(vec![s(signature), n(root), s(key), s(name), n(kind)]);
        self
    }

    /// The component `component_id`, if installed: each of `properties` gets
    /// its key path, a file ([`crate::LOCATOR_FILE`]) or folder.
    pub fn component(&mut self, signature: &str, component_id: &str, kind: i32, properties: &[&str]) -> &mut Self {
        self.sets(signature, properties);
        self.comp_locator.row(vec![s(signature), s(component_id), n(kind)]);
        self
    }

    pub fn into_tables(self) -> [Table; 5] {
        [self.app_search, self.signature, self.dr_locator, self.reg_locator, self.comp_locator]
    }
}

/// The x64 Visual C++ runtime's winget package, which an x64 package can
/// depend on so winget installs it first ([`VcRuntime::package`]).
pub const VC_RUNTIME_PACKAGE: &str = "Microsoft.VCRedist.2015+.x64";

/// The ARM64 Visual C++ runtime's winget package, for an ARM64 package: its
/// folder in `microsoft/winget-pkgs`, `manifests/m/Microsoft/VCRedist/2015+`,
/// has `arm64` beside `x64` and `x86`, at 14.52.37025.0 (read 2026-12-11).
pub const VC_RUNTIME_PACKAGE_ARM64: &str = "Microsoft.VCRedist.2015+.arm64";

/// The Visual C++ runtime a package's binaries link to. A fresh Windows has
/// none, and then they don't start (Warlock's PLAN.md, W5): the package
/// installs only where it's there, at least as new as the toolset that
/// linked them, and its winget manifest depends on it. The runtime isn't
/// shipped, so Microsoft's isn't ours to redistribute.
///
/// It's the runtime for the processor the package is for ([`Architecture`]):
/// "The redistributable package architecture must match your app's target
/// architecture" (Microsoft Learn, "Microsoft Visual C++ Redistributable
/// latest supported downloads"). What isn't said for one is x64's.
pub struct VcRuntime<'a> {
    /// The runtime DLLs the binaries import, each with the property its
    /// search sets and its `short|long` name. The short name only counts
    /// where long names don't.
    pub dlls: &'a [(&'a str, &'a str)],
    /// The least runtime version they need, as `14.50` ([`runtime_min`]).
    pub min: String,
}

impl VcRuntime<'_> {
    /// The runtime's winget package for `architecture`'s packages.
    pub fn package(architecture: Architecture) -> &'static str {
        match architecture {
            Architecture::X64 => VC_RUNTIME_PACKAGE,
            Architecture::Arm64 => VC_RUNTIME_PACKAGE_ARM64,
        }
    }

    /// Any build of that minor version or later. (The version is compared
    /// with the language only when equal, which a real build number isn't.)
    fn floor(&self) -> String {
        format!("{}.0.0", self.min)
    }

    /// Searches System32 for each DLL at [`Self::min`] or later, as the
    /// signature `Sig<property>`: the DLLs the package's binaries load,
    /// whichever processor it's for, so the search is the same for both.
    ///
    /// - The redistributables install them there: "In central deployment,
    ///   library DLL files are installed in the `Windows\System32`
    ///   directory" (Microsoft Learn, "Deployment in Microsoft C++").
    /// - `[System64Folder]` names that folder on 64-bit Windows (Microsoft
    ///   Learn, "System64Folder property"), x64 and ARM64 alike.
    /// - On ARM64, it serves ARM64 programs and x64 ones both: "With Windows
    ///   11 on Arm, both x64 applications and Arm64 applications can load
    ///   binaries and call APIs by using the binaries in `System32`"
    ///   (Microsoft Learn, "Arm64X PE files"). And the x64 redistributable
    ///   "contains both ARM64 and X64 binaries", to install the ARM64 ones
    ///   when it's installed on an ARM64 device ("Microsoft Visual C++
    ///   Redistributable latest supported downloads").
    ///
    /// The registry's record of each runtime,
    /// `HKLM\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\{x86|x64|arm64}`
    /// ("Redistribute Visual C++ files"), isn't read: the DLLs' own versions
    /// are what the binaries get.
    pub fn search(&self, search: &mut Search) {
        let floor = self.floor();
        for (property, file_name) in self.dlls {
            search.file(&format!("Sig{property}"), file_name, Some(&floor), "[System64Folder]", &[property]);
        }
    }

    /// [`Self::launch_condition_for`] an x64 package.
    pub fn launch_condition(&self, product: &str) -> (String, String) {
        self.launch_condition_for(Architecture::X64, product)
    }

    /// The launch condition of `architecture`'s package: every DLL found, or
    /// the product installed already (it isn't needed to uninstall); and
    /// what `product`'s package says when it doesn't hold, which names the
    /// runtime for that processor and its winget package.
    pub fn launch_condition_for(&self, architecture: Architecture, product: &str) -> (String, String) {
        let found = self.dlls.iter().map(|(p, _)| *p).collect::<Vec<_>>().join(" AND ");
        // As Microsoft Learn names the redistributables (its "latest
        // supported downloads" page).
        let processor = match architecture {
            Architecture::X64 => "x64",
            Architecture::Arm64 => "ARM64",
        };
        (
            format!("Installed OR ({found})"),
            format!(
                "{product} needs the Microsoft Visual C++ v14 Redistributable ({processor}), version {} or later: \
                 winget install {}",
                self.min,
                Self::package(architecture)
            ),
        )
    }

    /// [`Self::dependency_for`] an x64 package.
    pub fn dependency(&self) -> winget::Dependency<'static> {
        self.dependency_for(Architecture::X64)
    }

    /// The runtime's winget package for `architecture`'s package, at
    /// [`Self::min`] or later: one of [`winget::Installer::dependencies`].
    pub fn dependency_for(&self, architecture: Architecture) -> winget::Dependency<'static> {
        winget::Dependency { package: Self::package(architecture), min_version: Some(self.floor()) }
    }
}

/// The least Visual C++ runtime version the binaries need, as `14.50`: a
/// runtime at least as new as the newest toolset that linked any of them
/// ("C++ binary compatibility between Visual Studio versions", Microsoft
/// Learn). The toolset is read from each one's PE header.
pub fn runtime_min(exes: &[&Path]) -> Result<String> {
    let mut newest = None;
    for exe in exes {
        let (major, minor) = linker_version(exe)?;
        if major != 14 {
            return Err(format!("{}: linker {major}.{minor} isn't an MSVC v14 toolset", exe.display()).into());
        }
        newest = newest.max(Some(minor));
    }
    Ok(format!("14.{}", newest.ok_or("no binaries to package")?))
}

/// A PE file's linker version (14.50 for Visual Studio 18's).
pub fn linker_version(path: &Path) -> Result<(u8, u8)> {
    let b = std::fs::read(path)?;
    let bad = || format!("{} isn't a PE file", path.display());
    let pe = b.get(0x3c..0x40).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize).ok_or_else(bad)?;
    if b.get(pe..pe + 4) != Some(&b"PE\0\0"[..]) {
        return Err(bad().into());
    }
    // The optional header follows the 20-byte file header: its magic, then
    // the linker's major and minor version.
    let optional = pe + 4 + 20;
    match b.get(optional + 2..optional + 4) {
        Some(&[major, minor]) => Ok((major, minor)),
        _ => Err(bad().into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This test binary, linked by the MSVC toolset this kit's builders use.
    #[test]
    fn the_linker_version_is_read_from_the_header() {
        let exe = std::env::current_exe().unwrap();
        let min = runtime_min(&[&exe]).unwrap();
        assert!(min.starts_with("14."), "{min}");
        assert!(linker_version(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml").as_path()).is_err());
    }

    /// Each property AppSearch sets in `search`'s package, as Windows
    /// Installer's own AppSearch sets it, on this PC.
    fn app_search(name: &str, search: Search, properties: &[&str]) -> Vec<Option<String>> {
        use windows_sys::Win32::Foundation::ERROR_MORE_DATA;
        use windows_sys::Win32::System::ApplicationInstallationAndServicing::{
            INSTALLUILEVEL_NONE, MSIOPENPACKAGEFLAGS_IGNOREMACHINESTATE, MsiDoActionW, MsiGetPropertyW,
            MsiOpenPackageExW, MsiSetInternalUI,
        };

        use crate::{Database, Handle, Summary, check, new_guid, wide, wide_path};

        let dir = tempfile::Builder::new().prefix(&format!("fe-msi-kit-{name}-")).tempdir().unwrap();
        let path = dir.path().join("search.msi");
        let db = Database::create(&path).unwrap();
        let mut property = schema::property();
        for (k, v) in [
            ("ProductCode", new_guid().unwrap()),
            ("ProductName", "Test".into()),
            ("ProductVersion", "1.0.0".into()),
            ("ProductLanguage", "1033".into()),
            ("Manufacturer", "Test".into()),
        ] {
            property.row(vec![s(k), s(&v)]);
        }
        db.import(&property).unwrap();
        for t in search.into_tables() {
            db.import(&t).unwrap();
        }
        db.summary(&Summary {
            subject: "Test",
            author: "Test",
            keywords: "",
            comments: "",
            template: "x64;1033",
            package_code: &new_guid().unwrap(),
            application: "fe-msi-kit's tests",
        })
        .unwrap();
        db.commit().unwrap();

        let get = |session: u32, name: &str| -> Option<String> {
            let name = wide(name);
            let mut buf = vec![0u16; 1];
            let mut len = 0u32;
            // SAFETY: a buffer of the length passed: first for the length
            // needed (without the NUL), then for the value.
            unsafe {
                if MsiGetPropertyW(session, name.as_ptr(), buf.as_mut_ptr(), &mut len) == ERROR_MORE_DATA {
                    len += 1;
                    buf.resize(len as usize, 0);
                    check("reading a property", MsiGetPropertyW(session, name.as_ptr(), buf.as_mut_ptr(), &mut len))
                        .unwrap();
                }
            }
            (len > 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
        };
        let found = {
            // SAFETY: no window; a valid path and out-parameter; a session
            // handle closed when done.
            let session = unsafe {
                MsiSetInternalUI(INSTALLUILEVEL_NONE, std::ptr::null_mut());
                let mut session = 0;
                let flags = MSIOPENPACKAGEFLAGS_IGNOREMACHINESTATE as u32;
                let rc = MsiOpenPackageExW(wide_path(&path).as_ptr(), flags, &mut session);
                check("opening the package", rc).unwrap();
                Handle(session)
            };
            // SAFETY: a valid session and action name.
            check("AppSearch", unsafe { MsiDoActionW(session.0, wide("AppSearch").as_ptr()) }).unwrap();
            properties.iter().map(|p| get(session.0, p)).collect()
        };
        dir.close().unwrap();
        found
    }

    /// A file under the folder a registry value names: found at its version
    /// or later, and not when it's older or the value names nothing. Windows'
    /// own `kernel32.dll`, under the folder Windows records as its root.
    #[test]
    fn a_file_is_found_under_a_folder_the_registry_names() {
        let (key, kind) =
            (r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", crate::LOCATOR_DIRECTORY | crate::LOCATOR_64BIT);
        let mut search = Search::new();
        search
            .registry("SigRoot", crate::HKLM, key, "SystemRoot", kind, &[])
            .file_under("SigNew", "kernel32.dll", Some("6.0.0.0"), "SigRoot", "System32", &["NEW"])
            .file_under("SigOld", "kernel32.dll", Some("99.0.0.0"), "SigRoot", "System32", &["OLD"])
            .registry("SigNone", crate::HKLM, key, "NoSuchValue", kind, &[])
            .file_under("SigLost", "kernel32.dll", None, "SigNone", "System32", &["LOST"]);
        let found = app_search("file-under", search, &["NEW", "OLD", "LOST"]);
        let root = std::env::var("SystemRoot").unwrap();
        let expected = format!(r"{root}\System32\kernel32.dll");
        assert!(found[0].as_ref().is_some_and(|p| p.eq_ignore_ascii_case(&expected)), "{found:?}");
        assert_eq!(found[1..], [None, None]);
    }

    #[test]
    fn the_runtime_is_searched_for_and_named() {
        let runtime = VcRuntime { dlls: &[("VCRUNTIME140", "VCRT140.DLL|vcruntime140.dll")], min: "14.50".into() };
        let mut search = Search::new();
        runtime.search(&mut search);
        let [app_search, signature, dr_locator, ..] = search.into_tables();
        assert_eq!(app_search.rows, [vec![s("VCRUNTIME140"), s("SigVCRUNTIME140")]]);
        assert_eq!(signature.rows[0][..3], [s("SigVCRUNTIME140"), s("VCRT140.DLL|vcruntime140.dll"), s("14.50.0.0")]);
        assert_eq!(dr_locator.rows, [vec![s("SigVCRUNTIME140"), None, s("[System64Folder]"), n(0)]]);
        let (condition, message) = runtime.launch_condition("Koala");
        assert_eq!(condition, "Installed OR (VCRUNTIME140)");
        assert_eq!(
            message,
            "Koala needs the Microsoft Visual C++ v14 Redistributable (x64), version 14.50 or later: winget install \
             Microsoft.VCRedist.2015+.x64"
        );
        let dependency = runtime.dependency();
        assert_eq!((dependency.package, dependency.min_version.as_deref()), (VC_RUNTIME_PACKAGE, Some("14.50.0.0")));
        assert_eq!(runtime.launch_condition_for(Architecture::X64, "Koala"), (condition, message));
    }

    /// An ARM64 package looks for the runtime where an x64 one does, and
    /// names ARM64's, and depends on its winget package.
    #[test]
    fn an_arm64_package_names_the_arm64_runtime() {
        let runtime = VcRuntime { dlls: &[("VCRUNTIME140", "VCRT140.DLL|vcruntime140.dll")], min: "14.50".into() };
        let (condition, message) = runtime.launch_condition_for(Architecture::Arm64, "ChronoTV");
        assert_eq!(condition, "Installed OR (VCRUNTIME140)");
        assert_eq!(
            message,
            "ChronoTV needs the Microsoft Visual C++ v14 Redistributable (ARM64), version 14.50 or later: winget \
             install Microsoft.VCRedist.2015+.arm64"
        );
        let dependency = runtime.dependency_for(Architecture::Arm64);
        assert_eq!(
            (dependency.package, dependency.min_version.as_deref()),
            ("Microsoft.VCRedist.2015+.arm64", Some("14.50.0.0"))
        );
        assert_eq!(VcRuntime::package(Architecture::X64), VC_RUNTIME_PACKAGE);
        assert_eq!(VcRuntime::package(Architecture::Arm64), VC_RUNTIME_PACKAGE_ARM64);
    }
}
