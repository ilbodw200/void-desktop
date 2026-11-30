#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub static ASSETS: &[Asset] = &[
    Asset { name: "winws.exe", data: include_bytes!("windows-x86_64/winws.exe"), sha256: "a14bff1df6234ea555d2e0c61b589f0707c0b12d6c9b7eeccda76012154996e8" },
    Asset { name: "WinDivert.dll", data: include_bytes!("windows-x86_64/WinDivert.dll"), sha256: "c1e060ee19444a259b2162f8af0f3fe8c4428a1c6f694dce20de194ac8d7d9a2" },
    Asset { name: "WinDivert64.sys", data: include_bytes!("windows-x86_64/WinDivert64.sys"), sha256: "8da085332782708d8767bcace5327a6ec7283c17cfb85e40b03cd2323a90ddc2" },
    Asset { name: "cygwin1.dll", data: include_bytes!("windows-x86_64/cygwin1.dll"), sha256: "103104a52e5293ce418944725df19e2bf81ad9269b9a120d71d39028e821499b" },
];
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub static ASSETS: &[Asset] = &[
    Asset { name: "nfqws", data: include_bytes!("linux-x86_64/nfqws"), sha256: "f34615964d7321650197cd69d3f7cbfdaabe8118b5a0d57c6e41dccdff658999" },
];
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub static ASSETS: &[Asset] = &[
    Asset { name: "nfqws", data: include_bytes!("linux-arm64/nfqws"), sha256: "75fc3d6352eb9ebf510dfa470797c5ea079c475755ae3c0a79b1e9aaaf0c37a6" },
];
#[cfg(not(any(all(target_os = "windows", target_arch = "x86_64"), all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))))]
pub static ASSETS: &[Asset] = &[];
