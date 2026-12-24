# Makes the Microsoft Store package (.msix) from an ilgam.exe that is already built. Needs the Windows SDK.
# Usage: powershell -File scripts/pack-msix.ps1 -Out <folder>
# The identity comes from Partner Center > Product identity, through the environment variables
#   MSIX_IDENTITY_NAME, MSIX_PUBLISHER, MSIX_PUBLISHER_DISPLAY_NAME, MSIX_DISPLAY_NAME
# The package is NOT signed: Partner Center signs it after the upload.
# (This file is ASCII only: Windows PowerShell 5.1 misreads other characters in a file without a BOM.)
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $repo 'src-tauri\target\release\ilgam.exe'
$model = Join-Path $repo 'src-tauri\resources\models\ggml-small-q5_1.bin'
$modelBytes = 190085487  # src-tauri/src/stt.rs accepts the bundled model only at exactly this size

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$work = Join-Path ([System.IO.Path]::GetTempPath()) ('ilgam-msix-' + [guid]::NewGuid().ToString('N'))
$layout = Join-Path $work 'layout'
$assets = Join-Path $layout 'Assets'
New-Item -ItemType Directory -Force $assets, (Join-Path $layout 'models') | Out-Null

# MakePri prints UTF-16 and MakeAppx one line per file: keep the log readable.
filter Format-ToolLine {
  $t = ([string]$_ -replace "`0", '').Trim()
  if ($t -and $t -notmatch '^Processing ".*\\Assets\\') { Write-Host ('  ' + $t) }
}

try {
  # 1) The newest Windows SDK on this computer
  $sdk = Get-ChildItem (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin') -Directory |
    Where-Object { $_.Name -match '^10\.\d+\.\d+\.\d+$' -and (Test-Path (Join-Path $_.FullName 'x64\makeappx.exe')) } |
    Sort-Object { [version]$_.Name } | Select-Object -Last 1
  if (-not $sdk) { throw 'makeappx.exe was not found. Install the Windows SDK.' }
  $tools = Join-Path $sdk.FullName 'x64'

  # 2) Version. Store rule: four parts, the first not 0, the fourth 0 -> (major+1).minor.patch.0
  $conf = [System.IO.File]::ReadAllText((Join-Path $repo 'src-tauri\tauri.conf.json')) | ConvertFrom-Json
  $m = [regex]::Match([string]$conf.version, '^(\d+)\.(\d+)\.(\d+)$')
  if (-not $m.Success) { throw ('the version in tauri.conf.json must look like 1.2.3, found ' + $conf.version) }
  $version = '{0}.{1}.{2}.0' -f ([int]$m.Groups[1].Value + 1), [int]$m.Groups[2].Value, [int]$m.Groups[3].Value

  # 3) Manifest
  $xml = [System.IO.File]::ReadAllText((Join-Path $repo 'src-tauri\msix\AppxManifest.xml'))
  $values = [ordered]@{
    '{{IDENTITY_NAME}}' = $env:MSIX_IDENTITY_NAME
    '{{PUBLISHER}}' = $env:MSIX_PUBLISHER
    '{{PUBLISHER_DISPLAY_NAME}}' = $env:MSIX_PUBLISHER_DISPLAY_NAME
    '{{DISPLAY_NAME}}' = $env:MSIX_DISPLAY_NAME
    '{{VERSION}}' = $version
  }
  foreach ($key in $values.Keys) {
    if ([string]::IsNullOrWhiteSpace($values[$key])) { throw ('no value for ' + $key) }
    $xml = $xml.Replace($key, [System.Security.SecurityElement]::Escape($values[$key]))
  }
  if ($xml -match '\{\{[A-Z_]+\}\}') { throw ('a placeholder is left in the manifest: ' + $Matches[0]) }
  $manifest = Join-Path $layout 'AppxManifest.xml'
  [System.IO.File]::WriteAllText($manifest, $xml, (New-Object System.Text.UTF8Encoding($false)))

  # 4) The app and the dictation model. The app looks for the model in [folder of ilgam.exe]\models.
  Copy-Item $exe (Join-Path $layout 'ilgam.exe')
  if ((Get-Item $model).Length -ne $modelBytes) { throw 'the size of the dictation model is wrong' }
  Copy-Item $model (Join-Path $layout 'models\ggml-small-q5_1.bin')

  # 5) Logos, drawn from icon.png (512x512). The manifest names the three plain files; the others are the same
  #    picture at the sizes Windows asks for on the taskbar and in Start.
  Add-Type -AssemblyName System.Drawing
  $icon = [System.Drawing.Image]::FromFile((Join-Path $repo 'src-tauri\icons\icon.png'))
  function Save-Logo([string]$Name, [int]$Size) {
    $bmp = New-Object System.Drawing.Bitmap -ArgumentList $Size, $Size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $attr = New-Object System.Drawing.Imaging.ImageAttributes
    try {
      $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
      $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
      $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
      $g.Clear([System.Drawing.Color]::Transparent)
      $attr.SetWrapMode([System.Drawing.Drawing2D.WrapMode]::TileFlipXY)
      $rect = New-Object System.Drawing.Rectangle -ArgumentList 0, 0, $Size, $Size
      $g.DrawImage($icon, $rect, 0, 0, $icon.Width, $icon.Height, [System.Drawing.GraphicsUnit]::Pixel, $attr)
      $bmp.Save((Join-Path $assets $Name), [System.Drawing.Imaging.ImageFormat]::Png)
    } finally { $attr.Dispose(); $g.Dispose(); $bmp.Dispose() }
  }
  try {
    foreach ($logo in @(@('StoreLogo', 50), @('Square44x44Logo', 44), @('Square150x150Logo', 150))) {
      Save-Logo ($logo[0] + '.png') $logo[1]
      foreach ($scale in 125, 150, 200, 400) {
        $px = [int][Math]::Ceiling($logo[1] * $scale / 100.0)
        if ($px -le $icon.Width) { Save-Logo ($logo[0] + '.scale-' + $scale + '.png') $px }
      }
    }
    foreach ($size in 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256) {
      foreach ($form in '', '_altform-unplated', '_altform-lightunplated') { Save-Logo ('Square44x44Logo.targetsize-' + $size + $form + '.png') $size }
    }
  } finally { $icon.Dispose() }

  # 6) resources.pri: the index that tells Windows which logo file to use for each size
  $priRoot = Join-Path $work 'pri-root'
  New-Item -ItemType Directory -Force $priRoot | Out-Null
  Copy-Item $assets (Join-Path $priRoot 'Assets') -Recurse
  $priConfig = Join-Path $work 'priconfig.xml'
  & (Join-Path $tools 'makepri.exe') createconfig /cf $priConfig /dq en-US /pv 10.0.0 /o | Format-ToolLine
  if ($LASTEXITCODE -ne 0) { throw ('makepri createconfig exit code ' + $LASTEXITCODE) }
  # createconfig asks for one .pri per language and scale, which is for bundles. This is a single package.
  $cfg = New-Object System.Xml.XmlDocument
  $cfg.Load($priConfig)
  foreach ($node in @($cfg.SelectNodes('/resources/packaging'))) { [void]$node.ParentNode.RemoveChild($node) }
  $cfg.Save($priConfig)
  & (Join-Path $tools 'makepri.exe') new /pr $priRoot /cf $priConfig /mn $manifest /of (Join-Path $layout 'resources.pri') /o | Format-ToolLine
  if ($LASTEXITCODE -ne 0) { throw ('makepri new exit code ' + $LASTEXITCODE) }

  # 7) Pack
  $msix = Join-Path $Out ('Ilgam_' + $version + '_x64.msix')
  & (Join-Path $tools 'makeappx.exe') pack /o /h SHA256 /d $layout /p $msix | Format-ToolLine
  if ($LASTEXITCODE -ne 0) { throw ('makeappx pack exit code ' + $LASTEXITCODE) }
  Write-Host ('package: ' + $msix + '  (' + (Get-Item $msix).Length + ' bytes, version ' + $version + ', not signed)')
} finally {
  Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
