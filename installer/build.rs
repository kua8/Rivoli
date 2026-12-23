fn main() {
    println!("cargo:rerun-if-changed=../Cargo.toml");
    println!("cargo:rerun-if-changed=../app/assets/icon.ico");
    println!("cargo:rerun-if-changed=assets");
    slint_build::compile("ui/setup.slint").expect("the interface has an error");
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    println!("cargo:rustc-link-arg-bins=/guard:cf");

    let root = std::fs::read_to_string("../Cargo.toml").expect("Rivoli's Cargo.toml");
    let version = root.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')).expect("Rivoli's version").to_string();
    let part = |i: usize| version.split('.').nth(i).and_then(|p| p.parse::<u64>().ok()).unwrap_or(0);
    let number = part(0) << 48 | part(1) << 32 | part(2) << 16;

    let mut res = winresource::WindowsResource::new();
    res.set_icon("../app/assets/icon.ico").set("ProductName", "Rivoli").set("FileDescription", "Rivoli Setup");
    res.set("ProductVersion", &version).set("FileVersion", &version);
    res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, number).set_version_info(winresource::VersionInfo::FILEVERSION, number);
    res.set_manifest(
        r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>"#,
    );
    res.compile().expect("the icon and version details could not be added");
}
