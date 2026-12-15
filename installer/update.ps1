param([Parameter(Mandatory=$true)][string]$WorkPath, [Parameter(Mandatory=$true)][string]$TargetExe, [int]$ParentProcessId, [switch]$NoRestart)
$ErrorActionPreference = 'Stop'
# 更新只使用当前 PowerShell 自带模块，避免继承其他终端版本的模块路径。
$env:PSModulePath = [IO.Path]::Combine($PSHOME, 'Modules')
$cacheAlias = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Daozai\Updates')).TrimEnd('\')
$workRoot = [IO.Path]::GetFullPath($WorkPath).TrimEnd('\')
$target = [IO.Path]::GetFullPath($TargetExe)
$targetDir = Split-Path $target -Parent
$stagedMain = $null
$workChecked = $false
$plans = @()
$done = @()
$exited = $false
function Test-LinkedPath([string]$PathToCheck) {
    $ancestor = [IO.Path]::GetFullPath($PathToCheck)
    while ($ancestor) {
        if ((Test-Path -LiteralPath $ancestor) -and ((Get-Item -LiteralPath $ancestor -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) { return $true }
        $ancestor = Split-Path $ancestor -Parent
    }
    return $false
}
function Assert-PlainPath([string]$PathToCheck) {
    if (Test-LinkedPath $PathToCheck) { throw '更新目录不能包含目录链接。' }
}
function Resolve-UpdateRoot([string]$Directory) {
    $path = [IO.Path]::GetFullPath($Directory)
    if ($path.Length -gt [IO.Path]::GetPathRoot($path).Length) { $path = $path.TrimEnd('\') }
    if (-not (Test-LinkedPath $path)) { return $path }
    # Windows PowerShell 5.1 的 Resolve-Path 不会展开父目录联接，按目录句柄取得最终路径。
    if (-not ('DaozaiUpdatePath' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;
public static class DaozaiUpdatePath {
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    private static extern SafeFileHandle CreateFile(string path, uint access, uint share, IntPtr security,
        uint disposition, uint flags, IntPtr template);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    private static extern uint GetFinalPathNameByHandle(SafeFileHandle handle, StringBuilder name, uint size, uint flags);
    public static string Directory(string path) {
        using (var file = CreateFile(path, 0, 7, IntPtr.Zero, 3, 0x02000000, IntPtr.Zero)) {
            if (file.IsInvalid) throw new Win32Exception();
            var name = new StringBuilder(32768);
            uint size = GetFinalPathNameByHandle(file, name, (uint)name.Capacity, 0);
            if (size == 0) throw new Win32Exception();
            if (size >= name.Capacity) throw new PathTooLongException();
            string result = name.ToString();
            if (result.StartsWith(@"\\?\UNC\", StringComparison.OrdinalIgnoreCase)) return @"\\" + result.Substring(8);
            if (result.StartsWith(@"\\?\", StringComparison.Ordinal) && result.Length > 5 && result[5] == ':') return result.Substring(4);
            return result;
        }
    }
}
'@
    }
    return [DaozaiUpdatePath]::Directory($path)
}
try {
    if (-not $workRoot.StartsWith($cacheAlias + '\', [StringComparison]::OrdinalIgnoreCase)) { throw '更新缓存目录无效。' }
    # 仅解析系统配置根和当前程序所在目录；专用缓存内的目录与目标文件继续逐项检查。
    $cacheRoot = Join-Path (Resolve-UpdateRoot $env:LOCALAPPDATA) 'Daozai\Updates'
    $workRoot = Join-Path $cacheRoot $workRoot.Substring($cacheAlias.Length + 1)
    Assert-PlainPath $workRoot
    $workChecked = $true
    $targetDir = Resolve-UpdateRoot $targetDir
    $target = Join-Path $targetDir ([IO.Path]::GetFileName($target))
    Assert-PlainPath $target
    if (-not (Test-Path -LiteralPath $target -PathType Leaf)) { throw '找不到当前程序。' }
    $guid = [Guid]::NewGuid().ToString('N')
    $stagedMain = Join-Path $targetDir ('daozai-update-' + $guid + '.exe')
    $stagedHalo = Join-Path $targetDir ('daozai-halo-update-' + $guid + '.exe')
    $stagedProbe = Join-Path $targetDir ('hid-probe-update-' + $guid + '.exe')
    $stagedBridge = Join-Path $targetDir ('daozai-bridge-update-' + $guid + '.exe')
    $stagedCodex = Join-Path $targetDir ('daozai-codex-adapter-update-' + $guid + '.exe')
    $stagedSw = Join-Path $targetDir ('sw-update-' + $guid + '.js')
    $stagedManifest = Join-Path $targetDir ('manifest-update-' + $guid + '.json')
    $backupMain = Join-Path $workRoot 'previous.exe'
    $backupHalo = Join-Path $workRoot 'previous-halo.exe'
    $backupProbe = Join-Path $workRoot 'previous-hid-probe.exe'
    $backupBridge = Join-Path $workRoot 'previous-bridge.exe'
    $backupCodex = Join-Path $workRoot 'previous-codex-adapter.exe'
    $backupSw = Join-Path $workRoot 'previous-sw.js'
    $backupManifest = Join-Path $workRoot 'previous-manifest.json' 
    $version = (Get-Content -LiteralPath (Join-Path $workRoot 'version.txt') -Raw).Trim()
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw '更新版本号无效。' }
    $archive = Join-Path $workRoot 'update.zip'
    $expectedHash = (Get-Content -LiteralPath (Join-Path $workRoot 'hash.txt') -Raw).Trim()
    if ($expectedHash -notmatch '^[a-fA-F0-9]{64}$' -or (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $expectedHash) { throw '更新包校验失败。' }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        $prefix = 'Daozai-v' + $version + '-windows-x64/'
        $plans = @(
            [pscustomobject]@{ Name='daozai.exe'; Entry=($prefix + 'daozai.exe'); Target=$target; Staged=$stagedMain; Backup=$backupMain; Required=$true },
            [pscustomobject]@{ Name='daozai-halo.exe'; Entry=($prefix + 'daozai-halo.exe'); Target=(Join-Path $targetDir 'daozai-halo.exe'); Staged=$stagedHalo; Backup=$backupHalo; Required=$false },
            [pscustomobject]@{ Name='hid-probe.exe'; Entry=($prefix + 'hid-probe.exe'); Target=(Join-Path $targetDir 'hid-probe.exe'); Staged=$stagedProbe; Backup=$backupProbe; Required=$false },
            [pscustomobject]@{ Name='daozai-bridge.exe'; Entry=($prefix + 'daozai-bridge.exe'); Target=(Join-Path $targetDir 'bridge\daozai_bridge.exe'); Staged=$stagedBridge; Backup=$backupBridge; Required=$false },
            [pscustomobject]@{ Name='daozai-codex-adapter.exe'; Entry=($prefix + 'daozai-codex-adapter.exe'); Target=(Join-Path $targetDir 'daozai-codex-adapter.exe'); Staged=$stagedCodex; Backup=$backupCodex; Required=$false },
            [pscustomobject]@{ Name='sw.js'; Entry=($prefix + 'sw.js'); Target=(Join-Path $targetDir 'bridge\extension\sw.js'); Staged=$stagedSw; Backup=$backupSw; Required=$false },
            [pscustomobject]@{ Name='manifest.json'; Entry=($prefix + 'manifest.json'); Target=(Join-Path $targetDir 'bridge\extension\manifest.json'); Staged=$stagedManifest; Backup=$backupManifest; Required=$false }
        )
        foreach ($plan in $plans) {
            $entries = @($zip.Entries | Where-Object {$_.FullName.Replace('\','/') -ceq $plan.Entry})
            if ($entries.Count -eq 0) {
                if ($plan.Required) { throw ('更新包中缺少：' + $plan.Name) }
                continue
            }
            if ($entries.Count -ne 1 -or $entries[0].Length -gt 200MB) { throw ('更新包中缺少唯一有效的：' + $plan.Name) }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0], $plan.Staged)
            if (-not (Test-Path -LiteralPath $plan.Target -PathType Leaf)) {
                # 可选组件（如新增的 hid-probe.exe）在旧版本里不存在：直接落位，不做备份/Replace。
                if ($plan.Required) { throw ('找不到当前文件：' + $plan.Name) }
                [IO.File]::Move($plan.Staged, $plan.Target)
                continue
            }
            [IO.File]::Copy($plan.Target, $plan.Backup, $true)
            $done += $plan
        }
    } finally { $zip.Dispose() }
    $actual = [Diagnostics.FileVersionInfo]::GetVersionInfo($stagedMain).FileVersion
    if ($actual -ne $version -and $actual -ne "$version.0") { throw '安装包版本不匹配。' }
    Set-Content -LiteralPath (Join-Path $workRoot 'ready') -Value 'ok'
    if ($ParentProcessId -gt 0) {
        $parent = Get-Process -Id $ParentProcessId -ErrorAction SilentlyContinue
        if ($parent -and -not $parent.WaitForExit(60000)) { throw '岛仔尚未退出，请稍后重试。' }
    }
    $exited = $true
    # 缓存可能启用 EFS；先复制备份，避免原子替换时跨加密边界移动旧文件。
    foreach ($plan in $done) {
        [IO.File]::Replace($plan.Staged, $plan.Target, [NullString]::Value)
    }
    if (-not $NoRestart) { Start-Process -FilePath $target -WorkingDirectory $targetDir -WindowStyle Hidden }
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Daozai'
    $registered = Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue
    if ($registered -and [string]::Equals($registered.InstallLocation.TrimEnd('\'), $targetDir, [StringComparison]::OrdinalIgnoreCase)) {
        Set-ItemProperty -LiteralPath $key -Name DisplayVersion -Value $version -ErrorAction SilentlyContinue
        # 只统计岛仔自己的文件，软件管家不会把共享安装文件夹的大小算到岛仔头上。
        $own = @('daozai.exe','daozai-codex-adapter.exe','daozai-halo.exe','hid-probe.exe','bridge\daozai_bridge.exe','Uninstall.exe','LICENSE','THIRD_PARTY_NOTICES.txt') | ForEach-Object { Join-Path $targetDir $_ } | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf }
        $sizeKb = [int][Math]::Ceiling((($own | ForEach-Object { (Get-Item -LiteralPath $_).Length }) | Measure-Object -Sum).Sum / 1KB)
        if ($sizeKb -gt 0) { Set-ItemProperty -LiteralPath $key -Name EstimatedSize -Value $sizeKb -Type DWord -ErrorAction SilentlyContinue }
        # 将旧版诊断快捷方式统一指向程序的诊断入口。失败不影响更新。
        try {
            $link = Join-Path ([Environment]::GetFolderPath('Programs')) '收集岛仔诊断.lnk'
            $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
            $shortcut.TargetPath = $target; $shortcut.Arguments = '--collect-diagnostics'
            $shortcut.WorkingDirectory = $targetDir; $shortcut.IconLocation = "$target,0"; $shortcut.Save()
        } catch { }
        foreach ($legacy in @('收集岛仔诊断.cmd', 'scripts\collect-diagnostics.ps1')) {
            try { $path = Join-Path $targetDir $legacy; if (Test-Path -LiteralPath $path -PathType Leaf) { Assert-PlainPath $path; Remove-Item -LiteralPath $path -Force } } catch { }
        }
        try { $scripts = Join-Path $targetDir 'scripts'; if ((Test-Path -LiteralPath $scripts) -and -not (Get-ChildItem -LiteralPath $scripts -Force)) { Remove-Item -LiteralPath $scripts -Force } } catch { }
    }
    # 只清理已经确认位于专用缓存内的本次更新目录。
    if ($workRoot.StartsWith($cacheRoot + '\', [StringComparison]::OrdinalIgnoreCase)) {
        try { Assert-PlainPath $workRoot; Remove-Item -LiteralPath $workRoot -Recurse -Force } catch { }
    }
} catch {
    $message = $_.Exception.Message
    if ($done.Count -gt 0) {
        foreach ($plan in $done) {
            if (Test-Path -LiteralPath $plan.Backup -PathType Leaf) {
                [IO.File]::Copy($plan.Backup, $plan.Target, $true)
            }
        }
    }
    foreach ($plan in $plans) {
        if ($plan.Staged -and (Test-Path -LiteralPath $plan.Staged -PathType Leaf)) {
            Remove-Item -LiteralPath $plan.Staged -Force
        }
    }
    if (-not $exited) {
        if ($workChecked) {
            $errorPath = Join-Path $workRoot 'error.txt'
            Assert-PlainPath $errorPath
            [IO.File]::WriteAllText($errorPath, $message)
        }
        exit 1
    }
    if ($exited -and -not $NoRestart) { Start-Process -FilePath $target -WorkingDirectory $targetDir -WindowStyle Hidden }
    Add-Type -AssemblyName System.Windows.Forms
    [System.Windows.Forms.MessageBox]::Show("更新未完成：$message`r`n原版本已保留，可稍后重试或通过浏览器下载后安装。", '岛仔更新') | Out-Null
    exit 1
}
