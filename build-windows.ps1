$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
function Run-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed: exit code $LASTEXITCODE" }
}
function Refresh-Path {
    $env:Path = "$env:USERPROFILE\.cargo\bin;" + [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User') + ';' + $env:Path
}
try {
    if (-not [Environment]::Is64BitOperatingSystem) { throw 'Windows x64 is required.' }
    Refresh-Path
    $winget = Get-Command winget.exe -ErrorAction SilentlyContinue
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    function Find-VS {
        if (Test-Path $vswhere) { & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1 }
    }
    $vs = Find-VS
    if (-not $vs) {
        if (-not $winget) { throw 'Install Visual Studio Build Tools with Desktop development with C++: https://visualstudio.microsoft.com/downloads/ then rerun BUILD.bat.' }
        Write-Host 'Installing Microsoft C++ Build Tools and Windows SDK (administrator approval may be required).'
        Run-Checked $winget.Source @('install','--id','Microsoft.VisualStudio.2022.BuildTools','-e','--accept-package-agreements','--accept-source-agreements','--override','--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended')
        $vs = Find-VS
        if (-not $vs) { throw 'C++ Build Tools were not detected. Complete the installer, reboot if requested, then rerun BUILD.bat.' }
    }
    if (-not (Get-Command rustup.exe -ErrorAction SilentlyContinue)) {
        if (-not $winget) { throw 'Install Rust from https://rustup.rs/ then rerun BUILD.bat.' }
        Write-Host 'Installing Rust.'
        Run-Checked $winget.Source @('install','--id','Rustlang.Rustup','-e','--accept-package-agreements','--accept-source-agreements')
        Refresh-Path
    }
    $rustup = Get-Command rustup.exe -ErrorAction Stop
    Run-Checked $rustup.Source @('toolchain','install','stable-x86_64-pc-windows-msvc','--profile','minimal')
    $cargo = Get-Command cargo.exe -ErrorAction Stop
    # Public builds never search for personal OAuth files or embed client credentials.
    Remove-Item Env:Z_GOOGLE_CLIENT_SECRET -ErrorAction SilentlyContinue
    Write-Host 'Google OAuth can be configured locally inside Z Browser.'
    # WebView2 Runtime is normally installed by Windows. The browser reports if it is missing.
    Write-Host 'Compiling Z Browser for Windows x64...'
    $devcmd = Join-Path $vs 'Common7\Tools\VsDevCmd.bat'
    if (-not (Test-Path $devcmd)) { throw 'Visual Studio developer environment was not found.' }
    if (-not (Test-Path 'Cargo.lock')) {
        Run-Checked $cargo.Source @('+stable-x86_64-pc-windows-msvc','generate-lockfile')
    }
    $cmd = 'call "' + $devcmd + '" -arch=x64 -host_arch=x64 && "' + $cargo.Source + '" +stable-x86_64-pc-windows-msvc build --locked --release --target x86_64-pc-windows-msvc'
    & cmd.exe /d /c $cmd
    if ($LASTEXITCODE -ne 0) { throw "Cargo build failed: exit code $LASTEXITCODE" }
    New-Item -ItemType Directory -Force -Path 'dist' | Out-Null
    Copy-Item 'target\x86_64-pc-windows-msvc\release\z-browser.exe' 'dist\Z Browser.exe' -Force
    Write-Host 'SUCCESS: dist\Z Browser.exe' -ForegroundColor Green
    Start-Process explorer.exe -ArgumentList ('"' + (Join-Path $PSScriptRoot 'dist') + '"')
    exit 0
} catch {
    Write-Host $_ -ForegroundColor Red
    Write-Host 'If the error persists, copy this message and send it for troubleshooting.'
    exit 1
}
