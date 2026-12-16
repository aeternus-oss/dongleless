# Downloads the signed com0com 2.2.2.0 x64 package, checks its SHA1 and
# copies its setup.exe and read-me files to the folder the installer bundles.
param(
    [Parameter(Mandatory = $true)] [string] $Destination
)

$ErrorActionPreference = 'Stop'

$Url = 'https://sourceforge.net/projects/com0com/files/com0com/2.2.2.0/com0com-2.2.2.0-x64-fre-signed.zip/download'
$ExpectedSha1 = '91f07a4a4a34f2162057c128f5afebe05e074156'
$PackageFolder = 'com0com-2.2.2.0-x64-fre-signed'

$work = Join-Path ([System.IO.Path]::GetTempPath()) ([System.Guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $work | Out-Null
$zip = Join-Path $work 'com0com.zip'

Invoke-WebRequest -Uri $Url -OutFile $zip -UserAgent 'Wget' -MaximumRedirection 10

$actualSha1 = (Get-FileHash -Path $zip -Algorithm SHA1).Hash.ToLowerInvariant()
if ($actualSha1 -ne $ExpectedSha1) {
    throw "com0com package SHA1 is $actualSha1, expected $ExpectedSha1"
}

Expand-Archive -Path $zip -DestinationPath $work
New-Item -ItemType Directory -Force -Path $Destination | Out-Null
foreach ($file in 'setup.exe', 'ReadMe.txt', 'ReadMe1st.txt') {
    Copy-Item -Path (Join-Path $work "$PackageFolder\$file") -Destination $Destination
}
Write-Host "com0com $ExpectedSha1 verified and copied to $Destination"
