# Installs a test-signed copy of the Store package on a throwaway Windows (the build server) and checks that the
# connection (MCP) mode answers through the app execution alias, the path that Ilgam shows for the Claude app.
# Do not run this on your own computer: it adds a test certificate to the trusted ones.
# Usage: powershell -File scripts/test-msix.ps1 -Msix <file>      (ASCII only, see pack-msix.ps1)
param([Parameter(Mandatory)][string]$Msix)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'this script is only for the build server' }

$copy = Join-Path $env:RUNNER_TEMP 'ilgam-test-signed.msix'
Copy-Item $Msix $copy -Force
# The subject of the certificate must be the Publisher of the manifest, character for character.
$cert = New-SelfSignedCertificate -Type Custom -KeyUsage DigitalSignature -CertStoreLocation 'Cert:\CurrentUser\My' `
  -Subject $env:MSIX_PUBLISHER -FriendlyName 'Ilgam CI test signing' -NotAfter (Get-Date).AddDays(3) `
  -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
$cer = Join-Path $env:RUNNER_TEMP 'ilgam-ci-test.cer'
Export-Certificate -Cert $cert -FilePath $cer | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation 'Cert:\LocalMachine\TrustedPeople' | Out-Null
$signtool = Get-ChildItem (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin\10.*\x64\signtool.exe') |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
& $signtool.FullName sign /fd SHA256 /sha1 $cert.Thumbprint $copy | Out-Host
if ($LASTEXITCODE -ne 0) { throw ('signtool exit code ' + $LASTEXITCODE) }

Add-AppxPackage -Path $copy
$pkg = Get-AppxPackage -Name $env:MSIX_IDENTITY_NAME
if (-not $pkg) { throw 'the package is not installed' }
Write-Host ('installed: ' + $pkg.PackageFullName)

$alias = Join-Path $env:LOCALAPPDATA ('Microsoft\WindowsApps\' + $pkg.PackageFamilyName + '\ilgam.exe')
if (-not (Test-Path -LiteralPath $alias)) { throw ('the alias does not exist: ' + $alias) }

# With a UTF-8 console (the build server uses code page 65001) .NET Framework puts a byte order mark in front of a
# child's standard input, even when only the BaseStream is used. The server then rejects the first line.
[Console]::InputEncoding = New-Object System.Text.UTF8Encoding($false)
function Invoke-Mcp([string[]]$Lines) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = $alias
  $psi.Arguments = '--mcp'
  $psi.UseShellExecute = $false
  $psi.RedirectStandardInput = $true
  $psi.RedirectStandardOutput = $true
  $psi.StandardOutputEncoding = [System.Text.Encoding]::UTF8
  $p = [System.Diagnostics.Process]::Start($psi)
  $output = $p.StandardOutput.ReadToEndAsync()
  $bytes = [System.Text.Encoding]::ASCII.GetBytes(($Lines -join "`n") + "`n")
  $p.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length)
  $p.StandardInput.BaseStream.Close()
  if (-not $p.WaitForExit(60000)) { $p.Kill(); throw 'the connection mode did not end within a minute' }
  return $output.Result
}
$init = '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}'
$tag = 'ci-' + [guid]::NewGuid().ToString('N')
$first = Invoke-Mcp @($init, '{"jsonrpc":"2.0","id":2,"method":"tools/list"}',
  ('{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add_task","arguments":{"title":"' + $tag + '"}}}'))
if (-not $first.Contains('"serverInfo"')) { throw ('initialize did not answer through the alias: ' + $first) }
if ($first -notmatch 'finish_note') { throw ('tools/list did not answer through the alias: ' + $first) }
$second = Invoke-Mcp @($init, '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_tasks","arguments":{}}}')
if (-not $second.Contains($tag)) { throw 'a second process did not see the task that the first one added' }
Write-Host 'OK: the connection mode answers through the alias, and a second process sees the added task.'
