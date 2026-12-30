param(
  [string]$Name = $(if ($env:MSIX_IDENTITY_NAME) { $env:MSIX_IDENTITY_NAME } else { "kiss.red.kiss.red" }),
  [string]$Publisher = $(if ($env:MSIX_PUBLISHER) { $env:MSIX_PUBLISHER } else { "CN=34DEED5E-0253-403C-86C7-93D4B52B0755" }),
  [string]$PublisherDisplay = $(if ($env:MSIX_PUBLISHER_DISPLAY) { $env:MSIX_PUBLISHER_DISPLAY } else { "kiss.red" })
)
$ErrorActionPreference = "Stop"
$v = ((Select-String -Path Cargo.toml -Pattern '^version').Line -split '"')[1] + ".0"
$pkg = "msix\pkg"
Remove-Item $pkg -Recurse -Force -ErrorAction SilentlyContinue
New-Item $pkg -ItemType Directory | Out-Null
Copy-Item target\release\kiss-red-presence.exe "$pkg\kiss-red-presence.exe"
Copy-Item target\release\kiss-red-presence.exe "$pkg\kiss-red-presence-startup.exe"
Copy-Item msix\Assets "$pkg\Assets" -Recurse
(Get-Content msix\AppxManifest.xml -Raw).Replace("{{NAME}}", $Name).Replace("{{PUBLISHER}}", $Publisher).Replace("{{PUBLISHER_DISPLAY}}", $PublisherDisplay).Replace("{{VERSION}}", $v) | Set-Content "$pkg\AppxManifest.xml" -Encoding UTF8
$tool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\makeappx.exe" | Sort-Object FullName | Select-Object -Last 1
& $tool.FullName pack /d $pkg /p kiss-red-presence.msix /o
if ($LASTEXITCODE -ne 0) { throw "makeappx failed" }
Get-Item kiss-red-presence.msix | Format-List Name, Length
