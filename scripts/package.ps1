param([string]$Stage, [string]$Target, [string]$Archive, [string]$WixBin)
$ErrorActionPreference='Stop'
$repo=Split-Path $PSScriptRoot
if(!$Stage){$Stage=Join-Path $repo 'dist/VersoBrowser'}
if(!$Target){$Target=Join-Path $repo 'target/release/verso-browser.exe'}
$lock=Get-Content (Join-Path $repo 'engine.lock.json') -Raw | ConvertFrom-Json
if(!(Test-Path -LiteralPath $Target)){throw "Build the release executable first: $Target"}
New-Item $Stage -ItemType Directory -Force | Out-Null
$temp=New-Item -Path (Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid().ToString())) -ItemType Directory
try{
 if(!$Archive){$Archive=Join-Path $temp 'servo.zip'; Invoke-WebRequest $lock.archive -OutFile $Archive}
 if((Get-FileHash -LiteralPath $Archive).Hash -ne $lock.sha256){throw 'Servo archive digest mismatch'}
 Expand-Archive -LiteralPath $Archive -DestinationPath $temp
 Copy-Item -LiteralPath $Target -Destination (Join-Path $Stage 'verso-browser.exe')
 $engine=Join-Path $Stage 'engine'
 New-Item $engine -ItemType Directory -Force | Out-Null
 Copy-Item -Path "$temp/servo/*" -Destination $engine -Recurse -Force
 Copy-Item "$repo/block.hosts","$repo/LICENSE","$repo/engine.lock.json" -Destination $Stage
 Copy-Item "$repo/ui/newtab.html" -Destination "$engine/resources/resource_protocol/newtab.html" -Force
 & python "$PSScriptRoot/windows_resources.py" $Stage
 if($LASTEXITCODE){throw "Windows branding failed"}
 if($WixBin){& python "$PSScriptRoot/msi.py" $Stage $WixBin (Join-Path (Split-Path $Stage) "Verso-Browser-0.1.0-windows-x64.msi");if($LASTEXITCODE){throw "MSI packaging failed"}}
}finally{
 $resolved=(Resolve-Path -LiteralPath $temp).Path
 if([IO.Path]::GetDirectoryName($resolved) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($resolved) -match '^[a-f0-9-]{36}$'){Remove-Item -LiteralPath $resolved -Recurse -Force}
}

