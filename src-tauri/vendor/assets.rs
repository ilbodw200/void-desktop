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
