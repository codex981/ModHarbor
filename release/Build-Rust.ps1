[CmdletBinding()]
param(
    [string]$LlvmBin,
    [switch]$Offline,
    [switch]$SmokeTest
)
$ErrorActionPreference='Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $rustInfo = rustc -vV
    $gnu = $rustInfo -contains 'host: x86_64-pc-windows-gnu'
    $argsBuild = @('--release','--locked')
    if ($Offline) { $argsBuild+='--offline' }
    $link = @()
    if ($LlvmBin) {
        if (!$gnu) { throw 'LLVM-MinGW requires the x86_64-pc-windows-gnu host.' }
        $LlvmBin = (Resolve-Path $LlvmBin).Path
        $env:WINDRES = Join-Path $LlvmBin 'windres.exe'
        $env:RUSTFLAGS = '-C dlltool='+(Join-Path $LlvmBin 'llvm-dlltool.exe')+' -C link-self-contained=yes'
        $link = @('--','-C',('linker='+(Join-Path $LlvmBin 'ld.lld.exe')),'-C','linker-flavor=ld.lld','-C','link-arg=-m','-C','link-arg=i386pep')
    }
    # Avoid embedding personal directories in panic locations, including linked crates.
    $prefixes=@($env:USERPROFILE,$env:CARGO_HOME,$env:CARGO_TARGET_DIR,$PWD.Path) | Where-Object { $_ }
    $remap=@($prefixes | ForEach-Object { "--remap-path-prefix=$_=/build" })
    $flags=if($env:CARGO_ENCODED_RUSTFLAGS){$env:CARGO_ENCODED_RUSTFLAGS.Split([char]31)}else{($env:RUSTFLAGS -split '\s+') | Where-Object { $_ }}
    $env:CARGO_ENCODED_RUSTFLAGS=(@($flags)+$remap) -join [char]31
    $meta = cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'cargo metadata' }
    $version = $meta.packages[0].version
    $release = Join-Path $meta.target_directory 'release'
    $build = Join-Path $release 'ModHarbor.exe'
    $package = Join-Path $PWD "dist/ModHarbor-$version"
    New-Item -ItemType Directory -Path $package -Force | Out-Null
    $output = cargo rustc --tests --message-format=json-render-diagnostics @argsBuild @link
    if ($LASTEXITCODE) { throw 'Test build failed' }
    $test = $output | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.target.name -eq 'ModHarbor' -and $_.executable } | Select-Object -Last 1
    if (!$test) { throw 'Test binary missing' }
    if ($gnu) {
        $loader = Get-ChildItem -LiteralPath (Join-Path $release 'build') -Recurse -Filter WebView2Loader.dll |
            Where-Object { $_.FullName -like '*webview2-com-sys*\out\x64\WebView2Loader.dll' } | Sort-Object LastWriteTime | Select-Object -Last 1
        if (!$loader) { throw 'WebView2 loader missing' }
        $env:Path = $loader.DirectoryName+';'+$env:Path
        Copy-Item -LiteralPath $loader.FullName -Destination $package -Force
    }
    & $test.executable
    if ($LASTEXITCODE) { throw 'Tests failed' }
    cargo rustc --bin ModHarbor @argsBuild @link
    if ($LASTEXITCODE) { throw 'Application build failed' }
    Copy-Item -LiteralPath $build -Destination $package -Force
    $app = Join-Path $package 'ModHarbor.exe'
    $portable=Join-Path $PWD "dist/ModHarbor-$version-win-x64.exe"
    if ($gnu) {
        $env:HARBOR_BIN=$app
        $env:HARBOR_LOADER=Join-Path $package 'WebView2Loader.dll'
        $icon=Join-Path $release 'portable-icon.o'
        $rc=if ($env:WINDRES) {$env:WINDRES} else {'windres'}
        & $rc -i desktop/icon.rc -O coff -o $icon
        if ($LASTEXITCODE) { throw 'Icon build failed' }
        $native=@()
        if ($LlvmBin) {
            $native=@('-C',('dlltool='+(Join-Path $LlvmBin 'llvm-dlltool.exe')),'-C','link-self-contained=yes')+$link[1..($link.Length-1)]
        }
        rustc --edition=2024 @remap -C opt-level=s -C strip=symbols -C ('link-arg='+$icon) @native release/portable.rs -o $portable
        if ($LASTEXITCODE) { throw 'Standalone packaging failed' }
    } else { Copy-Item -LiteralPath $app -Destination $portable -Force }
    if ($SmokeTest) {
        foreach ($lang in @('ar','en','ru','tr')) {
            $process = Start-Process -FilePath $portable -ArgumentList "--smoke-test=$lang" -WindowStyle Hidden -Wait -PassThru
            if ($process.ExitCode) { throw "UI smoke test failed ($lang) exit code $($process.ExitCode)" }
            Write-Output "UI + scanner IPC passed ($lang)"
        }
    }
    Copy-Item -LiteralPath 'README.md','LANGUAGES.md','SECURITY.md','CHANGELOG.md' -Destination $package -Force
    $releaseNotes = Join-Path $package 'release'
    New-Item -ItemType Directory -Path $releaseNotes -Force | Out-Null
    Copy-Item -LiteralPath "release/v$version.md" -Destination $releaseNotes -Force
    $licenseDir = Join-Path $package 'licenses'
    New-Item -ItemType Directory -Path $licenseDir -Force | Out-Null
    Get-ChildItem -LiteralPath 'licenses' -Filter '*.txt' | Copy-Item -Destination $licenseDir -Force
    $manifest = cargo metadata --format-version 1 --offline --locked --filter-platform (($rustInfo | Where-Object { $_ -like 'host: *' }) -replace '^host: ','') | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'License inventory failed' }
    $notices = Join-Path $licenseDir 'Rust.txt'
    'Rust dependencies and notices' | Set-Content -LiteralPath $notices -Encoding utf8
    foreach ($lib in ($manifest.packages | Sort-Object name,version)) {
        if (!$lib.source) { continue }
        $line = "`n$($lib.name) $($lib.version)  $($lib.license)  $($lib.repository)"
        Add-Content -LiteralPath $notices -Value $line -Encoding utf8
        Get-ChildItem -LiteralPath (Split-Path $lib.manifest_path -Parent) -File |
            Where-Object { $_.Name -match '^(LICENSE|LICENCE|NOTICE|COPYING)([-_.].*)?$' } |
            ForEach-Object {Get-Content -LiteralPath $_.FullName -Raw -Encoding utf8 | Add-Content -LiteralPath $notices -Encoding utf8}
    }
    Compress-Archive -LiteralPath $package -DestinationPath "$package.zip" -Force
    Get-FileHash -Algorithm SHA256 -LiteralPath $portable,$app,"$package.zip" | Format-List
} finally {
    Pop-Location
}
