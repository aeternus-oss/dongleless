# Downloads the official Inno Setup 7.1.1 (64-bit edition) installer, checks
# its SHA-256 and installs it silently for the current user, without administrator
# rights, into Destination, where ISCC.exe lands.
# Listed on https://jrsoftware.org/isdl.php; the hash matches the digest
# GitHub reports for the release asset.
param(
    [Parameter(Mandatory = $true)] [string] $Destination
)

$ErrorActionPreference = 'Stop'

$Url = 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe'
$ExpectedSha256 = '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'

$work = Join-Path ([System.IO.Path]::GetTempPath()) ([System.Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $work | Out-Null
$setup = Join-Path $work 'innosetup-setup.exe'

Invoke-WebRequest -Uri $Url -OutFile $setup -MaximumRedirection 10

$actualSha256 = (Get-FileHash -Path $setup -Algorithm SHA256).Hash.ToLowerInvariant()
if ($actualSha256 -ne $ExpectedSha256) {
    throw "Inno Setup installer SHA-256 is $actualSha256, expected $ExpectedSha256"
}

$log = Join-Path $work 'innosetup-install.log'
$arguments = @(
    '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/CURRENTUSER',
    "/DIR=`"$Destination`"", "/LOG=`"$log`""
)
$install = Start-Process -FilePath $setup -ArgumentList $arguments -Wait -PassThru
if ($install.ExitCode -ne 0) {
    Get-Content -Path $log -Tail 30 -ErrorAction SilentlyContinue
    throw "Inno Setup installer exited with $($install.ExitCode)"
}

$compiler = Join-Path $Destination 'ISCC.exe'
if (-not (Test-Path -Path $compiler)) {
    throw "ISCC.exe was not found in $Destination"
}
Write-Host "Inno Setup $ExpectedSha256 verified and installed to $Destination"
