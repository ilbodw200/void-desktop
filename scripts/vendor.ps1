# Build the embedded component set from pinned release archives.
param([string]$ZapretArchive, [string]$FlowsealArchive)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$vendor = Join-Path $root 'src-tauri/vendor'
$work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Force $work, $vendor | Out-Null
if (!$ZapretArchive) {
    $ZapretArchive = Join-Path $work 'zapret.zip'
    Invoke-WebRequest 'https://github.com/bol-van/zapret/releases/download/v72.13/zapret-v72.13.zip' -OutFile $ZapretArchive
}
if (!$FlowsealArchive) {
    $FlowsealArchive = Join-Path $work 'flowseal.zip'
    Invoke-WebRequest 'https://github.com/Flowseal/zapret-discord-youtube/releases/download/2.0.0-rc2/zapret-discord-youtube-2.0.0-rc2.zip' -OutFile $FlowsealArchive
}
if ((Get-FileHash $ZapretArchive).Hash -ne 'C493E33A0DC4EBA23A8686EFDABA55F59755AD6ADE3564AEBD9D13F4C65E2E0C') {
    throw 'Zapret archive checksum mismatch'
}
if ((Get-FileHash $FlowsealArchive).Hash -ne 'FCB3588A679413DB96793E731CEA8762BDD509E9991949DEE552732B4228E3CC') {
    throw 'Flowseal archive checksum mismatch'
}
Expand-Archive -LiteralPath $ZapretArchive -DestinationPath $work
Expand-Archive -LiteralPath $FlowsealArchive -DestinationPath $work
$source = Join-Path $work 'zapret-v72.13'
$list = Join-Path $work 'zapret-discord-youtube-2.0.0-rc2/lists/list-general.txt'
Copy-Item -LiteralPath $list -Destination "$vendor/domains.txt" -Force
Copy-Item -LiteralPath "$source/docs/LICENSE.txt" -Destination "$vendor/LICENSE.zapret.txt" -Force
$platforms = @(
    @{ name = 'windows-x86_64'; os = 'windows'; arch = 'x86_64'; files = @('winws.exe', 'WinDivert.dll', 'WinDivert64.sys', 'cygwin1.dll') },
    @{ name = 'linux-x86_64'; os = 'linux'; arch = 'x86_64'; files = @('nfqws') },
    @{ name = 'linux-arm64'; os = 'linux'; arch = 'aarch64'; files = @('nfqws') }
)
$lines = foreach ($platform in $platforms) {
    $name = $platform.name
    $location = Join-Path $vendor $name
    New-Item -ItemType Directory -Force $location | Out-Null
    '#[cfg(all(target_os = "{0}", target_arch = "{1}"))]' -f $platform.os, $platform.arch
    'pub static ASSETS: &[Asset] = &['
    foreach ($file in $platform.files) {
        Copy-Item -LiteralPath "$source/binaries/$name/$file" -Destination "$location/$file" -Force
        $digest = (Get-FileHash "$location/$file").Hash.ToLowerInvariant()
        '    Asset {{ name: "{0}", data: include_bytes!("{1}/{0}"), sha256: "{2}" }},' -f $file, $name, $digest
    }
    '];'
}
$lines += '#[cfg(not(any(all(target_os = "windows", target_arch = "x86_64"), all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))))]'
$lines += 'pub static ASSETS: &[Asset] = &[];'
Set-Content -LiteralPath "$vendor/assets.rs" -Value $lines -Encoding utf8NoBOM
