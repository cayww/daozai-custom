# 使用独立目录和最小测试程序验证更新，不启动或替换日常使用的岛仔。
param([switch]$EncryptedCache)
$ErrorActionPreference = 'Stop'
$project = Split-Path $PSScriptRoot -Parent
$testRoot = Join-Path $project ('target\update-test-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $testRoot | Out-Null
$oldLocal = $env:LOCALAPPDATA
try {
    $env:LOCALAPPDATA = if ($EncryptedCache) { Join-Path $oldLocal ('DaozaiUpdateTest-' + [Guid]::NewGuid().ToString('N')) } else { Join-Path $testRoot 'local' }
    New-Item -ItemType Directory -Path $env:LOCALAPPDATA -Force | Out-Null
    if ($EncryptedCache -and -not ((Get-Item -LiteralPath $env:LOCALAPPDATA).Attributes -band [IO.FileAttributes]::Encrypted)) { throw '测试缓存目录必须启用 EFS 加密' }
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $source = Join-Path $testRoot 'fixture.cs'
    '[assembly:System.Reflection.AssemblyFileVersion("9.8.7")] class Fixture { static void Main() { System.IO.File.WriteAllText(System.IO.Path.Combine(System.AppDomain.CurrentDomain.BaseDirectory,"started.txt"),"ok"); } }' | Set-Content -LiteralPath $source
    $fixture = Join-Path $testRoot 'fixture.exe'
    & $compiler /nologo /target:winexe "/out:$fixture" $source
    if ($LASTEXITCODE -ne 0) { throw '测试程序编译失败' }
    $installer = Join-Path $testRoot 'apply.ps1'
    [IO.File]::WriteAllText($installer, [IO.File]::ReadAllText((Join-Path $project 'installer\update.ps1')), [Text.UTF8Encoding]::new($true))
    $targetDir = Join-Path $testRoot 'installed'
    New-Item -ItemType Directory -Path $targetDir | Out-Null
$target = Join-Path $targetDir 'daozai.exe'
$haloTarget = Join-Path $targetDir 'daozai-halo.exe'
$codexTarget = Join-Path $targetDir 'daozai-codex-adapter.exe'
$bridgeDir = Join-Path $targetDir 'bridge'
$bridgeTarget = Join-Path $bridgeDir 'daozai_bridge.exe'
$extensionDir = Join-Path $bridgeDir 'extension'
$swTarget = Join-Path $extensionDir 'sw.js'
$manifestTarget = Join-Path $extensionDir 'manifest.json'
New-Item -ItemType Directory -Path $bridgeDir -Force | Out-Null
New-Item -ItemType Directory -Path $extensionDir -Force | Out-Null
$data = Join-Path $targetDir 'settings.json'
Set-Content -LiteralPath $data -Value 'keep-user-data'
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    foreach ($case in @('success','inherited-shell','bad-hash','wrong-version','traversal')) {
        $started = Join-Path $targetDir 'started.txt'
        if (Test-Path -LiteralPath $started) { Remove-Item -LiteralPath $started -Force }
        Set-Content -LiteralPath $target -Value 'previous-program'
        Set-Content -LiteralPath $haloTarget -Value 'previous-halo'
        Set-Content -LiteralPath $codexTarget -Value 'previous-codex'
        Set-Content -LiteralPath $bridgeTarget -Value 'previous-bridge'
        Set-Content -LiteralPath $swTarget -Value 'previous-sw'
        Set-Content -LiteralPath $manifestTarget -Value 'previous-manifest'
        $before = (Get-FileHash -LiteralPath $target).Hash
        $haloBefore = (Get-FileHash -LiteralPath $haloTarget).Hash
        $codexBefore = (Get-FileHash -LiteralPath $codexTarget).Hash
        $bridgeBefore = (Get-FileHash -LiteralPath $bridgeTarget).Hash
        $swBefore = (Get-FileHash -LiteralPath $swTarget).Hash
        $manifestBefore = (Get-FileHash -LiteralPath $manifestTarget).Hash
        $work = Join-Path $env:LOCALAPPDATA ('Daozai\Updates\' + $case)
        New-Item -ItemType Directory -Path $work -Force | Out-Null
        $archive = Join-Path $work 'update.zip'
        $zip = [IO.Compression.ZipFile]::Open($archive, [IO.Compression.ZipArchiveMode]::Create)
        $version = if ($case -eq 'wrong-version') {'9.8.8'} else {'9.8.7'}
        $entry = if ($case -eq 'traversal') {'../daozai.exe'} else {"Daozai-v$version-windows-x64/daozai.exe"}
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $fixture, $entry) | Out-Null
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $fixture, "Daozai-v$version-windows-x64/daozai-halo.exe") | Out-Null
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $fixture, "Daozai-v$version-windows-x64/daozai-codex-adapter.exe") | Out-Null
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $fixture, "Daozai-v$version-windows-x64/daozai-bridge.exe") | Out-Null
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $fixture, "Daozai-v$version-windows-x64/sw.js") | Out-Null
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $fixture, "Daozai-v$version-windows-x64/manifest.json") | Out-Null
        $zip.Dispose()
        Set-Content -LiteralPath (Join-Path $work 'version.txt') -Value $version
        $hash = if ($case -eq 'bad-hash') {'a' * 64} else {(Get-FileHash -LiteralPath $archive).Hash}
        Set-Content -LiteralPath (Join-Path $work 'hash.txt') -Value $hash
        $shell = Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
        if ($case -eq 'inherited-shell') {
            # 模拟应用继承 PowerShell 7 的模块路径；脚本内部会重置为自带模块。
            $inherited = $env:PSModulePath
            $env:PSModulePath = "$inherited;C:\Program Files\PowerShell\7\Modules"
            & $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $installer -WorkPath $work -TargetExe $target -ParentProcessId 0
            $code = $LASTEXITCODE
            $env:PSModulePath = $inherited
        } else {
            & $shell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $installer -WorkPath $work -TargetExe $target -ParentProcessId 0
            $code = $LASTEXITCODE
        }
        if ($case -in @('success','inherited-shell')) {
            if ($code -ne 0) { throw "更新安装失败：$case" }
            if ((Get-FileHash -LiteralPath $target).Hash -ne (Get-FileHash -LiteralPath $fixture).Hash) { throw '未替换为新版程序' }
            if ((Get-FileHash -LiteralPath $haloTarget).Hash -ne (Get-FileHash -LiteralPath $fixture).Hash) { throw '未替换为新版电量组件' }
            if ((Get-FileHash -LiteralPath $codexTarget).Hash -ne (Get-FileHash -LiteralPath $fixture).Hash) { throw '未替换为新版 Codex 适配器' }
            if ((Get-FileHash -LiteralPath $bridgeTarget).Hash -ne (Get-FileHash -LiteralPath $fixture).Hash) { throw '未替换为新版桥接组件' }
            if ((Get-FileHash -LiteralPath $swTarget).Hash -ne (Get-FileHash -LiteralPath $fixture).Hash) { throw '未替换为新版浏览器扩展脚本' }
            if ((Get-FileHash -LiteralPath $manifestTarget).Hash -ne (Get-FileHash -LiteralPath $fixture).Hash) { throw '未替换为新版浏览器扩展清单' }
            for ($attempt=0; $attempt -lt 50 -and -not (Test-Path -LiteralPath (Join-Path $targetDir 'started.txt')); $attempt++) { Start-Sleep -Milliseconds 100 }
            if (-not (Test-Path -LiteralPath (Join-Path $targetDir 'started.txt'))) { throw '更新后没有重启' }
        } else {
            if ($code -eq 0 -or -not (Test-Path -LiteralPath (Join-Path $work 'error.txt'))) { throw "未拒绝无效更新：$case" }
            if ((Get-FileHash -LiteralPath $target).Hash -ne $before) { throw '无效更新修改了原程序' }
            if ((Get-FileHash -LiteralPath $haloTarget).Hash -ne $haloBefore) { throw '无效更新修改了电量组件' }
            if ((Get-FileHash -LiteralPath $codexTarget).Hash -ne $codexBefore) { throw '无效更新修改了 Codex 适配器' }
            if ((Get-FileHash -LiteralPath $bridgeTarget).Hash -ne $bridgeBefore) { throw '无效更新修改了桥接组件' }
            if ((Get-FileHash -LiteralPath $swTarget).Hash -ne $swBefore) { throw '无效更新修改了浏览器扩展脚本' }
            if ((Get-FileHash -LiteralPath $manifestTarget).Hash -ne $manifestBefore) { throw '无效更新修改了浏览器扩展清单' }
        }
        if ((Get-Content -LiteralPath $data -Raw).Trim() -ne 'keep-user-data') { throw '用户数据被修改' }
        Write-Output "通过：$case"
    }
} finally {
    $env:LOCALAPPDATA = $oldLocal
}
exit 0
