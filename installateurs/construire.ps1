# Construit le .exe et le .msi d'installation, ici comme sur GitHub. Rien n'est installé sur le PC.
#   ./installateurs/construire.ps1            (après cargo build --release)
# Avec -ExeArm, le .exe d'installation contient aussi la version ARM64 et choisit seul selon le PC. Le .msi reste en x64.
param([string]$Exe = "$PSScriptRoot\..\target\release\gipdada-router.exe", [string]$ExeArm, [string]$Sortie = "$PSScriptRoot\..\target\installateurs", [string]$Outils = "$PSScriptRoot\..\target\outils", [string]$Version)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (-not $Version) { $Version = [regex]::Match([IO.File]::ReadAllText("$PSScriptRoot\..\Cargo.toml"), '(?m)^version = "(.+?)"').Groups[1].Value }
$Exe = (Resolve-Path $Exe).Path
$arm = @(if ($ExeArm) { "/DExeArm=$((Resolve-Path $ExeArm).Path)" })
New-Item -ItemType Directory -Force $Sortie, $Outils | Out-Null
$Sortie = (Resolve-Path $Sortie).Path; $Outils = (Resolve-Path $Outils).Path

# Outils à version fixe, avec leur empreinte.
$paquets = @(
    @{ id = 'Tools.InnoSetup'; v = '7.1.1'; sha = '116CC1548C861F2F9BB9AEF9B3017ED834E49804B6435853A8B6BA2E8F76BA67' }
    @{ id = 'wix'; v = '5.0.2'; sha = 'F30EF0C74E2A986126539C5780BE93AC24E8136EAF723B1937B26272703AE173' }
    @{ id = 'WixToolset.UI.wixext'; v = '5.0.2'; sha = '5EF2C707614B9F70B6BBADD2D4ABCB4124EFEE215E9B16BFBC80113079A604C7' }
)
foreach ($p in $paquets) {
    $d = "$Outils\$($p.id)-$($p.v)"
    if (Test-Path "$d\pret") { continue }
    $zip = "$d.zip"
    Invoke-WebRequest -UseBasicParsing "https://www.nuget.org/api/v2/package/$($p.id)/$($p.v)" -OutFile $zip
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $p.sha) { throw "$($p.id) : empreinte inattendue" }
    Expand-Archive $zip $d -Force
    New-Item -ItemType File -Force "$d\pret" | Out-Null
}

& "$Outils\Tools.InnoSetup-7.1.1\tools\ISCC.exe" /Qp "/DVersion=$Version" "/DExe=$Exe" @arm "/DSortie=$Sortie" "$PSScriptRoot\exe.iss"
if ($LASTEXITCODE) { throw 'Inno Setup a échoué' }

Push-Location $PSScriptRoot
try {
    & dotnet --roll-forward Major "$Outils\wix-5.0.2\tools\net6.0\any\wix.dll" build msi.wxs -arch x64 -culture fr-FR -pdbtype none -d "Version=$Version" -d "Exe=$Exe" `
        -ext "$Outils\WixToolset.UI.wixext-5.0.2\wixext5\WixToolset.UI.wixext.dll" -o "$Sortie\Gipdada-Router-$Version-x64.msi"
    if ($LASTEXITCODE) { throw 'WiX a échoué' }
} finally { Pop-Location }
Get-ChildItem $Sortie -Filter "*$Version*" | ForEach-Object { '{0}  {1:N1} Mo' -f $_.Name, ($_.Length / 1MB) }
