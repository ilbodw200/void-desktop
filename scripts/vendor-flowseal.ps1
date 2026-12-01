# Stage Windows binaries and extract the argument lists from the pinned Flowseal profiles.
param([string]$Archive)
$ErrorActionPreference = 'Stop'
$version = '1.10.4'
$package = "zapret-discord-youtube-$version"
$vendor = Join-Path (Split-Path -Parent $PSScriptRoot) 'src-tauri/vendor/flowseal'
$work = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $work | Out-Null

try {
    if (!$Archive) {
        $Archive = Join-Path $work "$package.zip"
        Invoke-WebRequest "https://github.com/Flowseal/zapret-discord-youtube/releases/download/$version/$package.zip" -OutFile $Archive
    }
    if ((Get-FileHash -LiteralPath $Archive).Hash -ne '291AF673BD0238506F9548E0E94CA0ABF244000F4C9A06960544FB01C5F97B34') {
        throw 'Flowseal Windows archive checksum mismatch'
    }
    Expand-Archive -LiteralPath $Archive -DestinationPath $work
    $source = Join-Path $work $package
    New-Item -ItemType Directory -Force "$vendor/bin", "$vendor/lists" | Out-Null

    $profiles = Get-ChildItem -LiteralPath $source -File -Filter 'general*.bat' |
        Sort-Object { $_.BaseName -ne 'general' }, Name
    if ($profiles.Count -eq 0) { throw 'No Flowseal General profiles found' }
    $profileLines = @('pub static PROFILES: &[(&str, &str)] = &[')
    $files = @('bin/winws.exe', 'bin/cygwin1.dll', 'bin/WinDivert.dll', 'bin/WinDivert64.sys',
        'lists/ipset-all.txt', 'lists/ipset-exclude.txt', 'lists/list-exclude.txt', 'lists/list-google.txt')
    foreach ($profile in $profiles) {
        $batch = Get-Content -Raw -LiteralPath $profile.FullName
        $command = $batch -replace '\^[ \t]*\r?\n', ' '
        if ($command -notmatch '(?m)^start "zapret: %~n0" /min "%BIN%winws\.exe" (?<args>--[^\r\n]+)\r?$') {
            throw "Could not read the winws command in $($profile.Name)"
        }
        $arguments = $Matches.args.Replace('"', '').Replace('^!', '!').Replace('%BIN%', './').Replace('%LISTS%', '../lists/').
            Replace('%GameFilterTCP%', '12').Replace('%GameFilterUDP%', '12') -split '\s+'
        if ($arguments -match '[%"&|<>^]' -or $arguments[0] -notmatch '^--wf-tcp=') {
            throw "Unexpected winws argument in $($profile.Name)"
        }
        $files += foreach ($argument in $arguments) {
            if ($argument -match '=\./([a-zA-Z0-9_]+\.bin)$') { "bin/$($Matches[1])" }
        }
        $profileName = $profile.BaseName -replace '^general', 'General'
        $argsFile = "$($profile.BaseName).args"
        Set-Content -LiteralPath (Join-Path $vendor $argsFile) -Value $arguments -Encoding utf8NoBOM
        $profileLines += '    ("{0}", include_str!("{1}")),' -f $profileName, $argsFile
    }
    Copy-Item -LiteralPath "$source/lists/list-general.txt" -Destination "$vendor/lists/list-general.txt" -Force
    $lines = @('pub static ASSETS: &[Asset] = &[')
    $lines += foreach ($file in ($files | Sort-Object -Unique)) {
        Copy-Item -LiteralPath "$source/$file" -Destination "$vendor/$file" -Force
        $digest = (Get-FileHash -LiteralPath "$vendor/$file").Hash.ToLowerInvariant()
        '    Asset {{ name: "{0}", data: include_bytes!("{0}"), sha256: "{1}" }},' -f $file, $digest
    }
    $lines += '];'
    Set-Content -LiteralPath "$vendor/assets.rs" -Value $lines -Encoding utf8NoBOM
    Set-Content -LiteralPath "$vendor/profiles.rs" -Value ($profileLines + '];') -Encoding utf8NoBOM
} finally {
    Remove-Item -LiteralPath $work -Recurse -Force
}
