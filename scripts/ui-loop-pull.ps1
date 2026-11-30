# Copy the latest UI-loop pictures and recordings from the Mac to this Windows PC.
#   pwsh scripts/ui-loop-pull.ps1 [-Repo /Volumes/xt1/plusy/mousse-mobile] [-Dest <folder>]
param(
    [string]$Mac = 'avarniclabs',
    [string]$Repo = '/Volumes/xt1/plusy/mousse-mobile',
    [string]$Dest = "$env:USERPROFILE\.mousse\profiles\d9d018ad-5de0-43be-9cb5-90253e174c2c\bots\files\bot-5f6a410ce4c1\gallery"
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Dest | Out-Null
foreach ($platform in 'android', 'ios') {
    $target = Join-Path $Dest $platform
    $listing = ssh $Mac "ls '$Repo/build/ui-loop/$platform' 2>/dev/null | grep -q . && echo yes"
    if ($listing -ne 'yes') { continue }
    if (Test-Path $target) { Remove-Item -Recurse -Force $target }
    scp -q -r "${Mac}:$Repo/build/ui-loop/$platform" $Dest
    if ($LASTEXITCODE -ne 0) { throw "scp failed for $platform" }
    $files = Get-ChildItem $target -File
    "{0}: {1} files, {2:N1} MB in {3}" -f $platform, $files.Count, (($files | Measure-Object Length -Sum).Sum / 1MB), $target
}
