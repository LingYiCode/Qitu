#Requires -Version 7.4
# SPDX-License-Identifier: AGPL-3.0-only
# Run with pwsh -File scripts/install/test-windows.ps1 on GitHub's windows-2025 image.
param([ValidatePattern('^S-1-5-21-\d+-\d+-\d+-\d+$')][string]$ProbeSid)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
# A Windows secondary logon creates a new user environment. Only the parent
# can rely on Actions variables; the probe checks the exact staged script and SID.
if (-not $IsWindows -or (-not $ProbeSid -and ($env:GITHUB_ACTIONS -cne 'true' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_OS -cne 'Windows'))) {
    throw '仅允许在 GitHub 托管的 Windows 临时运行器上执行。'
}
$nt = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
if ((Get-ItemPropertyValue $nt ProductName) -notlike '*Server 2025*' -or
    -not [Environment]::Is64BitProcess) { throw '需要 Windows Server 2025 和 64 位 PowerShell。' }

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$admin = [Security.Principal.WindowsPrincipal]::new($identity).IsInRole(
    [Security.Principal.WindowsBuiltInRole]::Administrator)
$files = 'Qitu.exe', 'LICENSE', 'Qitu-THIRD-PARTY.txt', 'Qitu-source.zip'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Qitu'
$local = [Environment]::GetFolderPath('LocalApplicationData', 'DoNotVerify')
$install = Join-Path $local 'Programs\Qitu'
$data = Join-Path $local 'Qitu'
$menu = Join-Path ([Environment]::GetFolderPath('Programs', 'DoNotVerify')) '栖图.lnk'
$desktop = Join-Path ([Environment]::GetFolderPath('DesktopDirectory', 'DoNotVerify')) '栖图.lnk'
foreach ($path in $key, $install, $data, $menu, $desktop) {
    if (Test-Path -LiteralPath $path) { throw "已有栖图文件或配置，停止测试。$path" }
}

function Invoke-QituSetup([string]$Path) {
    $process = Start-Process -FilePath $Path -ArgumentList '/S' -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "静默安装或卸载失败，退出码 $($process.ExitCode)。" }
}

if ($ProbeSid) {
    # The elevated parent never runs the installer. Reject even a filtered admin token.
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    if ((Split-Path $PSScriptRoot) -ne $env:ProgramData -or
        (Split-Path -Leaf $PSScriptRoot) -notmatch '^Qitu-CI-[0-9a-f]{32}$' -or
        $PSCommandPath -ne (Join-Path $PSScriptRoot 'probe.ps1') -or
        $admin -or $identity.Groups.Value -contains 'S-1-5-32-544' -or
        $identity.User.Value -ne $ProbeSid -or $identity.Name -notmatch '\\qitu[0-9a-f]{15}$' -or
        -not (Test-Path -LiteralPath "Registry::HKEY_USERS\$ProbeSid")) {
        throw '验收进程必须属于本次新建的标准用户。'
    }
    $imagePath = Get-ItemPropertyValue "$nt\ProfileList\$ProbeSid" ProfileImagePath
    $homeDir = [Environment]::ExpandEnvironmentVariables($imagePath)
    if ($homeDir -ne $env:USERPROFILE -or $local -ne "$homeDir\AppData\Local" -or
        $local -ne $env:LOCALAPPDATA -or $menu -notlike "$homeDir\*" -or $desktop -notlike "$homeDir\*") {
        throw 'Expected an isolated Windows user profile at secondary logon.'
    }
    $keep = Join-Path $data 'Qitu.library\keep.txt'
    $uninstaller = Join-Path $install 'Uninstall.exe'
    $extra = Join-Path $install 'keep.txt'
    New-Item -ItemType Directory -Path (Split-Path $keep) -Force | Out-Null
    [IO.File]::WriteAllText($keep, $ProbeSid)
    foreach ($pass in 1, 2) {
        Invoke-QituSetup "$PSScriptRoot\Qitu-Setup.exe"
        $record = Get-ItemProperty -LiteralPath $key
        if ($record.InstallLocation -ne $install -or $record.DisplayName -ne '栖图' -or
            $record.QuietUninstallString -ne ('"' + $uninstaller + '" /S') -or
            -not (Test-Path -LiteralPath $uninstaller -PathType Leaf) -or
            -not (Test-Path -LiteralPath $menu -PathType Leaf) -or
            (Test-Path -LiteralPath $desktop) -or (Test-Path "$install\Qitu.portable")) {
            throw '当前用户安装记录、快捷方式或安装目录有误。'
        }
        # WScript.Shell reads shortcut filenames through the system code page.
        # Inspect an identical ASCII-named copy on English Windows runners.
        $probeLink = Join-Path $env:TEMP "Qitu-$pass.lnk"
        Copy-Item -LiteralPath $menu -Destination $probeLink
        if ((Get-FileHash -LiteralPath $probeLink).Hash -ne (Get-FileHash -LiteralPath $menu).Hash) {
            throw '快捷方式副本校验失败。'
        }
        $link = (New-Object -ComObject WScript.Shell).CreateShortcut($probeLink)
        if ($link.TargetPath -ne "$install\Qitu.exe" -or $link.Arguments) {
            throw "快捷方式目标错误 $($link.TargetPath) 参数 [$($link.Arguments)] 预期 $install\Qitu.exe"
        }
        foreach ($file in $files) {
            if ((Get-FileHash -LiteralPath "$install\$file").Hash -ne
                (Get-FileHash -LiteralPath "$PSScriptRoot\$file").Hash) { throw "$file 的 SHA-256 不匹配。" }
        }
        if ($pass -eq 1) { [IO.File]::WriteAllText($extra, $ProbeSid) }
    }
    # Explorer or a shell extension may be reading a shortcut without delete sharing.
    $locked = [IO.File]::Open($menu, 'Open', 'Read', 'ReadWrite')
    try {
        Start-Process -FilePath $uninstaller -ArgumentList '/S' -Wait
        foreach ($path in $key, $menu, $uninstaller, "$install\Qitu.exe") {
            if (-not (Test-Path -LiteralPath $path)) { throw "快捷方式被占用时仍删除了 $path" }
        }
    } finally {
        $locked.Dispose()
    }
    Invoke-QituSetup $uninstaller
    # An NSIS uninstaller first starts a temporary copy and exits.
    for ($i = 0; $i -lt 100 -and (Test-Path -LiteralPath $key); $i++) {
        Start-Sleep -Milliseconds 100
    }
    foreach ($path in @($menu, $uninstaller, $key) + ($files | ForEach-Object { "$install\$_" })) {
        if (Test-Path -LiteralPath $path) { throw "卸载后有残留。$path" }
    }
    foreach ($path in $keep, $extra) {
        if ([IO.File]::ReadAllText($path) -cne $ProbeSid) { throw "用户文件发生变化。$path" }
    }
    exit 0
}

# Stage only the script and release allowlist. Do not pass job secrets to the probe.
if (-not $admin -or $PSCommandPath -ne (Join-Path $env:GITHUB_WORKSPACE 'scripts\install\test-windows.ps1')) {
    throw '需要从当前项目的 GitHub Actions 临时运行器工作区启动验收。'
}
$dist = Join-Path $env:GITHUB_WORKSPACE 'dist\.build\windows'
$installer = Join-Path $env:GITHUB_WORKSPACE 'dist\Qitu.exe'
if ((Get-FileHash -LiteralPath $installer).Hash -ne
    (Get-FileHash -LiteralPath "$dist\Qitu-Setup.exe").Hash) {
    throw '发布目录中的 Windows 安装器与构建结果不一致。'
}
$nonce = [guid]::NewGuid().ToString('N')
$name = 'qitu' + $nonce.Substring(0, 15)
$profiles = Get-ItemPropertyValue "$nt\ProfileList" ProfilesDirectory
$homeDir = Join-Path ([Environment]::ExpandEnvironmentVariables($profiles)) $name
if (Test-Path -LiteralPath $homeDir) { throw '临时用户名对应的配置文件已存在。' }
$password = ConvertTo-SecureString ([guid]::NewGuid().ToString('N') + 'Zq7!') -AsPlainText -Force
$user = $null
$stage = New-Item -ItemType Directory -Path "$env:ProgramData\Qitu-CI-$nonce"
try {
    $user = New-LocalUser -Name $name -Password $password -AccountExpires (Get-Date).AddHours(1)
    $sid = $user.SID.Value
    if (-not (Get-LocalGroupMember -SID 'S-1-5-32-545' | Where-Object { $_.SID.Value -eq $sid })) {
        Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $user
    }
    & "$env:SystemRoot\System32\icacls.exe" $stage.FullName /inheritance:r /grant:r `
        '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' "*${sid}:(OI)(CI)RX" | Out-Null
    if ($LASTEXITCODE -ne 0) { throw '无法隔离临时文件夹。' }
    Copy-Item -LiteralPath $PSCommandPath -Destination (Join-Path $stage.FullName 'probe.ps1')
    foreach ($file in $files + 'Qitu-Setup.exe') {
        $source = if ($file -eq 'Qitu-Setup.exe') { $installer } else { Join-Path $dist $file }
        $destination = Join-Path $stage.FullName $file
        Copy-Item -LiteralPath $source -Destination $destination
        if ((Get-FileHash -LiteralPath $source).Hash -ne
            (Get-FileHash -LiteralPath $destination).Hash) { throw "待测的 $file 与发布文件不一致。" }
    }
    $probe = @{
        FilePath = "$PSHOME\pwsh.exe"
        ArgumentList = "-NoLogo -NoProfile -NonInteractive -File probe.ps1 -ProbeSid $sid"
        WorkingDirectory = $stage.FullName
        RedirectStandardOutput = Join-Path $stage.FullName 'stdout.log'
        RedirectStandardError = Join-Path $stage.FullName 'stderr.log'
        Credential = [pscredential]::new("$env:COMPUTERNAME\$name", $password)
        LoadUserProfile = $true
        UseNewEnvironment = $true
    }
    $child = Start-Process @probe -PassThru -Wait
    $status = $child.ExitCode
    $child.Dispose()
    if ($status -ne 0) {
        Get-Content -LiteralPath (Join-Path $stage.FullName 'stderr.log') -Tail 16 | Write-Host
        throw "标准用户验收失败，退出码 $status。"
    }
    Write-Host '标准用户安装、文件校验、重复安装、卸载与数据保留均已通过。'
} finally {
    $password.Dispose()
    try {
        if ($user) {
            for ($i = 0; $i -lt 30; $i++) {
                $profileInfo = Get-CimInstance Win32_UserProfile -Filter "SID='$($user.SID.Value)'"
                if (-not $profileInfo -or -not $profileInfo.Loaded) { break }
                Start-Sleep -Milliseconds 300
            }
            if ($profileInfo) {
                if ($profileInfo.Special -or $profileInfo.Loaded -or $profileInfo.LocalPath -ne $homeDir) {
                    throw '临时配置文件仍在使用或位置不符，已停止清理该文件夹。'
                }
                Remove-CimInstance -InputObject $profileInfo
            }
        }
    } finally {
        try {
            if ($user) { Remove-LocalUser -SID $user.SID }
        } finally {
            Remove-Item -LiteralPath $stage.FullName -Recurse -Force
        }
    }
}
