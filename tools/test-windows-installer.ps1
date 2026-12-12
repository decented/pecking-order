# Run in a disposable Windows account with a fresh profile. This exercises the
# candidate setup and uninstaller with either a published or simulated 0.9.61 install.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $Setup,
    [Parameter(Mandatory, ParameterSetName='Published')][string] $LegacySetup,
    [Parameter(Mandatory, ParameterSetName='Fixture')][string] $LegacyFixture
)

$ErrorActionPreference = 'Stop'
$Setup = (Resolve-Path -LiteralPath $Setup).Path
$legacySetupHash = 'c2f143db955fca177bb06803178036f7cec13088062a332c582517a911b82f39'
$legacyRemovalHash = '24b4c5aaf00fb6b2367380b96fec7831e8a4321277b51c4b6c6229446a5fdb67'
if ($LegacySetup) {
    $LegacySetup = (Resolve-Path -LiteralPath $LegacySetup).Path
    if ((Get-FileHash -LiteralPath $LegacySetup).Hash -ne $legacySetupHash) { throw 'Unexpected legacy setup' }
}
if ((Get-FileHash -LiteralPath $Setup).Hash -in @($legacySetupHash, $legacyRemovalHash)) {
    throw 'Expected the new candidate setup'
}
$appEntry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PeckingOrder'
$ownership = 'HKCU:\Software\decented\PeckingOrder\Installer'
$protocol = 'HKCU:\Software\Classes\pecking-order'
$command = "$protocol\shell\open\command"
$startLink = Join-Path ([Environment]::GetFolderPath('Programs')) 'Pecking Order.lnk'
$desktopLink = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Pecking Order.lnk'
$defaultInstall = Join-Path $env:LOCALAPPDATA 'Programs\Pecking Order'
$profileDirectory = Join-Path $env:LOCALAPPDATA 'pecking-order'
# TEMP can contain an 8.3 user name. WScript.Shell expands shortcut
# targets to long paths. Use the same profile root as the real installer
# so the fixture writes identical paths to the shortcut and the registry.
$workspace = Join-Path $env:LOCALAPPDATA "Pecking Order installer test $([Guid]::NewGuid())"
$shell = New-Object -ComObject WScript.Shell

function Assert-That([bool] $Condition, [string] $Message) {
    if (!$Condition) {
        $caller = (Get-PSCallStack | Select-Object -Skip 1 -First 3).Location -join ' from '
        throw "$Message ($caller)"
    }
}

function Assert-Missing([string[]] $Paths) {
    foreach ($path in $Paths) {
        Assert-That (!(Test-Path -LiteralPath $path)) "Unexpected item at $path"
    }
}

function Invoke-Setup([string] $Installer, [string] $Directory, [bool] $Success = $true) {
    $arguments = '/S'
    if ($Directory) { $arguments += " /D=$Directory" }
    $process = Start-Process -FilePath $Installer -ArgumentList $arguments -PassThru -Wait
    Assert-That (($process.ExitCode -eq 0) -eq $Success) "Unexpected setup exit code $($process.ExitCode) for '$Directory'"
}

function Invoke-Uninstall([string] $Directory, [bool] $Success = $true, [switch] $Direct) {
    $uninstaller = Join-Path $Directory 'Uninstall.exe'
    # Never execute a leftover legacy binary, even after a partial upgrade.
    $owned = Get-ItemProperty -LiteralPath $ownership
    $hash = (Get-FileHash -LiteralPath $uninstaller).Hash
    Assert-That ($owned.InstallLocation -eq $Directory -and $owned.'Uninstall.exe' -eq $hash -and
        $hash -ne $legacyRemovalHash -and $hash -eq $script:candidateRemovalHash) 'Unverified uninstaller'
    if ($Direct) {
        # Run the verified candidate outside the target to observe the uninstall
        # process exit code directly. NSIS normally starts a temporary child.
        $probe = Join-Path $workspace 'uninstall-probe.exe'
        Copy-Item -LiteralPath $uninstaller -Destination $probe
        try {
            $process = Start-Process -FilePath $probe -ArgumentList "/S _?=$Directory" -PassThru -Wait
        } finally {
            Remove-Item -LiteralPath $probe
        }
    } else {
        $process = Start-Process -FilePath $uninstaller -ArgumentList '/S' -PassThru -Wait
    }
    Assert-That (($process.ExitCode -eq 0) -eq $Success) "Unexpected uninstall exit code $($process.ExitCode) for '$Directory'"
    if ($Success) {
        Assert-Missing @($uninstaller, (Join-Path $Directory 'pecking-order.exe'), $ownership)
    }
}

function Assert-OwnedRegistration([string] $Directory) {
    $game = Join-Path $Directory 'pecking-order.exe'
    $expectedCommand = '"' + $game + '" "%1"'
    Assert-That ((Get-Item -LiteralPath $command).GetValue('') -eq $expectedCommand) 'Expected the game protocol handler'
    Assert-That ((Get-ItemProperty -LiteralPath $appEntry).InstallLocation -eq $Directory) 'Expected the installed app entry'
    $target = $shell.CreateShortcut($startLink).TargetPath
    Assert-That ($target -eq $game) "Expected the game Start menu shortcut to target '$game', found '$target'"
}

function Write-ForeignShortcut([string] $Path) {
    $shortcut = $shell.CreateShortcut($Path)
    $shortcut.TargetPath = Join-Path $env:SystemRoot 'notepad.exe'
    $shortcut.Save()
    return (Get-FileHash -LiteralPath $Path).Hash
}

Assert-Missing @($appEntry, $ownership, $protocol, $startLink, $desktopLink, $defaultInstall, $profileDirectory)
Assert-Missing @('Registry::HKEY_CLASSES_ROOT\pecking-order')
New-Item -ItemType Directory -Path $workspace, $profileDirectory | Out-Null
$profileSentinel = Join-Path $profileDirectory 'profile-sentinel.txt'
Set-Content -LiteralPath $profileSentinel -Value 'player data'

Write-Host 'Default install, reinstall and uninstall'
Invoke-Setup $Setup ''
Assert-OwnedRegistration $defaultInstall
$hasCharacterLicense = Test-Path -LiteralPath (Join-Path $defaultInstall '600B-Character-LICENSE.txt')
if ($LegacyFixture) {
    Assert-That ($hasCharacterLicense -eq ((Split-Path $Setup -Leaf) -eq 'council-Setup.exe')) 'Wrong license payload'
}
$candidateRemovalHash = (Get-FileHash -LiteralPath (Join-Path $defaultInstall 'Uninstall.exe')).Hash
Assert-That ($candidateRemovalHash -ne $legacyRemovalHash) 'Candidate produced the legacy uninstaller'
Assert-That (Test-Path -LiteralPath $desktopLink) 'Expected the default desktop shortcut'
Invoke-Setup $Setup $defaultInstall
$installedGame = Join-Path $defaultInstall 'pecking-order.exe'
$installedGameHash = (Get-FileHash -LiteralPath $installedGame).Hash
$lock = [IO.File]::Open($installedGame, 'Open', 'Read', 'None')
try {
    Invoke-Uninstall $defaultInstall $false -Direct
} finally {
    $lock.Dispose()
}
Assert-That ((Get-ItemProperty -LiteralPath $ownership).'pecking-order.exe' -eq $installedGameHash) 'Lost ownership of the locked game'
Assert-That ((Get-FileHash -LiteralPath $installedGame).Hash -eq $installedGameHash) 'Changed the locked game'
Assert-OwnedRegistration $defaultInstall
Invoke-Uninstall $defaultInstall -Direct
Assert-Missing @($defaultInstall, $startLink, $desktopLink, $appEntry, $protocol)

Write-Host 'Preserve edited shortcuts, extra registry values and an existing empty folder'
$existing = Join-Path $workspace 'Already here'
New-Item -ItemType Directory -Path $existing | Out-Null
Invoke-Setup $Setup $existing
$edited = $shell.CreateShortcut($desktopLink)
$edited.Arguments = '--help'
$edited.Save()
Set-ItemProperty -LiteralPath $protocol -Name Other -Value 'keep'
Invoke-Setup $Setup $existing
Invoke-Uninstall $existing
Assert-That (Test-Path -LiteralPath $existing) 'Deleted a preexisting directory'
Assert-That ($shell.CreateShortcut($desktopLink).Arguments -eq '--help') 'Deleted edited shortcut'
Assert-That ((Get-ItemProperty -LiteralPath $protocol).Other -eq 'keep') 'Deleted unrelated registry value'
Assert-Missing @($startLink, $command, $appEntry)
Remove-Item -LiteralPath $desktopLink, $protocol

Write-Host 'Install refuses foreign files at payload paths before writing anything'
$custom = Join-Path $workspace 'Custom folder'
$nested = Join-Path $custom 'Other program'
New-Item -ItemType Directory -Path $nested | Out-Null
$before = Join-Path $custom 'preexisting.txt'
$nestedFile = Join-Path $nested 'pecking-order.exe'
Set-Content -LiteralPath $before -Value 'preexisting'
Set-Content -LiteralPath $nestedFile -Value 'other program'
$payload = @('pecking-order.exe', 'LICENSE.txt', 'Barlow-LICENSE.txt', 'Uninstall.exe')
if ($hasCharacterLicense) { $payload += '600B-Character-LICENSE.txt' }
foreach ($name in $payload) {
    $collision = Join-Path $custom $name
    Set-Content -LiteralPath $collision -Value 'unrelated collision'
    Invoke-Setup $Setup $custom $false
    Assert-That ((Get-Content -LiteralPath $collision) -eq 'unrelated collision') "Setup overwrote $collision"
    Assert-That (@(Get-ChildItem -LiteralPath $custom -Force).Count -eq 3) 'Blocked setup left extra files'
    Assert-Missing @($appEntry, $protocol, $startLink, $desktopLink, $ownership)
    Remove-Item -LiteralPath $collision
}

Write-Host 'Custom install leaves existing registrations and filesystem content intact'
$foreignCommand = '"' + (Join-Path $env:SystemRoot 'notepad.exe') + '" "%1"'
New-Item -Path $appEntry, $command -Force | Out-Null
Set-ItemProperty -LiteralPath $appEntry -Name 'InstallLocation' -Value $workspace
Set-ItemProperty -LiteralPath $appEntry -Name 'UninstallString' -Value 'foreign uninstaller'
Set-Item -LiteralPath $command -Value $foreignCommand
$foreignStartHash = Write-ForeignShortcut $startLink
$foreignDesktopHash = Write-ForeignShortcut $desktopLink
Invoke-Setup $Setup $custom
$after = Join-Path $custom 'added-after-setup.txt'
$license = Join-Path $custom 'LICENSE.txt'
Set-Content -LiteralPath $after -Value 'added later'
Set-Content -LiteralPath $license -Value 'replacement license'
Invoke-Setup $Setup $custom $false
Invoke-Uninstall $custom
Assert-That ((Get-Content -LiteralPath $before) -eq 'preexisting') 'Lost preexisting file'
Assert-That ((Get-Content -LiteralPath $nestedFile) -eq 'other program') 'Lost preexisting subfolder'
Assert-That ((Get-Content -LiteralPath $after) -eq 'added later') 'Lost file added after setup'
Assert-That ((Get-Content -LiteralPath $license) -eq 'replacement license') 'Lost replacement at payload path'
Assert-That ((Get-ItemProperty -LiteralPath $appEntry).UninstallString -eq 'foreign uninstaller') 'Changed foreign app entry'
Assert-That ((Get-Item -LiteralPath $command).GetValue('') -eq $foreignCommand) 'Changed foreign handler'
Assert-That ((Get-FileHash -LiteralPath $startLink).Hash -eq $foreignStartHash) 'Changed foreign Start shortcut'
Assert-That ((Get-FileHash -LiteralPath $desktopLink).Hash -eq $foreignDesktopHash) 'Changed foreign desktop shortcut'
Remove-Item -LiteralPath $appEntry, $protocol -Recurse
Remove-Item -LiteralPath $startLink, $desktopLink

Write-Host 'Refuse earlier releases without changing either path'
$older = Join-Path $workspace 'Older shared folder'
$olderUninstaller = Join-Path $older 'Uninstall.exe'
$olderSentinel = Join-Path $older 'unrelated.txt'
$olderCommand = '"' + $olderUninstaller + '"'
$other = Join-Path $workspace 'Wrong destination'
New-Item -ItemType Directory -Path $older | Out-Null
Set-Content -LiteralPath $olderUninstaller -Value 'inert older uninstaller'
Set-Content -LiteralPath $olderSentinel -Value 'keep this'
New-Item -Path $appEntry -Force | Out-Null
Set-ItemProperty -LiteralPath $appEntry -Name InstallLocation -Value $older
Set-ItemProperty -LiteralPath $appEntry -Name UninstallString -Value $olderCommand
foreach ($version in '0.9.60', '0.9.59') {
    Set-ItemProperty -LiteralPath $appEntry -Name DisplayVersion -Value $version
    Invoke-Setup $Setup '' $false
    Invoke-Setup $Setup $other $false
    Assert-Missing @($other, $ownership, $protocol, $startLink, $desktopLink)
    Assert-That ((Get-Content -LiteralPath $olderUninstaller) -eq 'inert older uninstaller') 'Changed the older uninstaller'
    Assert-That ((Get-Content -LiteralPath $olderSentinel) -eq 'keep this') 'Changed a file in the older shared folder'
    Assert-That (@(Get-ChildItem -LiteralPath $older -Force).Count -eq 2) 'Added files to the older shared folder'
    Assert-That ((Get-ItemProperty -LiteralPath $appEntry).UninstallString -eq $olderCommand) 'Changed the older app entry'
    Assert-That ((Get-ItemProperty -LiteralPath $appEntry).DisplayVersion -eq $version) 'Changed the older version'
}
Remove-Item -LiteralPath $appEntry

Write-Host 'Upgrade 0.9.61 in place, then preserve redirected registrations'
$legacyParent = Join-Path $workspace 'Legacy parent'
$legacy = Join-Path $legacyParent 'Legacy folder'
New-Item -ItemType Directory -Path $legacy | Out-Null
$legacySentinel = Join-Path $legacy 'legacy-sentinel.txt'
Set-Content -LiteralPath $legacySentinel -Value 'kept across upgrade'
if ($LegacySetup) {
    Invoke-Setup $LegacySetup $legacy
} else {
    # Inert files and the same per-user paths/commands written by 0.9.61.
    Copy-Item -Path "$LegacyFixture\*" -Destination $legacy
    $game = Join-Path $legacy 'pecking-order.exe'
    New-Item -Path $appEntry, $command -Force | Out-Null
    Set-ItemProperty -LiteralPath $appEntry -Name InstallLocation -Value $legacy
    Set-ItemProperty -LiteralPath $appEntry -Name DisplayVersion -Value '0.9.61'
    Set-ItemProperty -LiteralPath $appEntry -Name UninstallString -Value ('"' + $legacy + '\Uninstall.exe"')
    Set-Item -LiteralPath $command -Value ('"' + $game + '" "%1"')
    foreach ($link in $desktopLink, $startLink) {
        $shortcut = $shell.CreateShortcut($link)
        $shortcut.TargetPath = $game
        $shortcut.Save()
    }
}
Assert-OwnedRegistration $legacy
$legacyUninstaller = Join-Path $legacy 'Uninstall.exe'
$legacyHash = (Get-FileHash -LiteralPath $legacyUninstaller).Hash
$legacyCommand = (Get-ItemProperty -LiteralPath $appEntry).UninstallString
$legacyGame = Join-Path $legacy 'pecking-order.exe'
$legacyGameHash = (Get-FileHash -LiteralPath $legacyGame).Hash
Invoke-Setup $Setup $other $false
Assert-Missing @($other, $ownership)
try {
    Set-ItemProperty -LiteralPath $appEntry -Name UninstallString -Value $olderCommand
    Invoke-Setup $Setup $legacy $false
    Assert-Missing @($other, $ownership)
    Assert-That ((Get-FileHash -LiteralPath $legacyGame).Hash -eq $legacyGameHash) 'Changed the game with an invalid command'
    Assert-That ((Get-FileHash -LiteralPath $legacyUninstaller).Hash -eq $legacyHash) 'Changed the uninstaller with an invalid command'
} finally {
    Set-ItemProperty -LiteralPath $appEntry -Name UninstallString -Value $legacyCommand
}
$junction = Join-Path $workspace 'Redirected parent'
New-Item -ItemType Junction -Path $junction -Target $legacyParent | Out-Null
$redirected = Join-Path $junction 'Legacy folder'
try {
    Set-ItemProperty -LiteralPath $appEntry -Name InstallLocation -Value $redirected
    Set-ItemProperty -LiteralPath $appEntry -Name UninstallString -Value ('"' + $redirected + '\Uninstall.exe"')
    Invoke-Setup $Setup $redirected $false
    Assert-Missing @($ownership)
    Assert-That ((Get-FileHash -LiteralPath $legacyUninstaller).Hash -eq $legacyHash) 'Replaced an uninstaller through a junction'
} finally {
    Set-ItemProperty -LiteralPath $appEntry -Name InstallLocation -Value $legacy
    Set-ItemProperty -LiteralPath $appEntry -Name UninstallString -Value $legacyCommand
    [IO.Directory]::Delete($junction)
}
Move-Item -LiteralPath $legacyUninstaller -Destination "$legacyUninstaller.original"
try {
    Set-Content -LiteralPath $legacyUninstaller -Value 'unverified uninstaller'
    Invoke-Setup $Setup $legacy $false
    Assert-Missing @($ownership)
    Assert-That ((Get-Content -LiteralPath $legacyUninstaller) -eq 'unverified uninstaller') 'Replaced an unverified uninstaller'
} finally {
    Remove-Item -LiteralPath $legacyUninstaller
    Move-Item -LiteralPath "$legacyUninstaller.original" -Destination $legacyUninstaller
}
Move-Item -LiteralPath $legacyGame -Destination "$legacyGame.original"
Set-Content -LiteralPath $legacyGame -Value 'unrelated replacement'
Invoke-Setup $Setup $legacy $false
Assert-That ((Get-Content -LiteralPath $legacyGame) -eq 'unrelated replacement') 'Overwrote modified legacy game'
Assert-That ((Get-FileHash -LiteralPath $legacyUninstaller).Hash -eq $legacyHash) 'Partial upgrade'
Remove-Item -LiteralPath $legacyGame
Move-Item -LiteralPath "$legacyGame.original" -Destination $legacyGame

Write-Host 'Replace the unsafe uninstaller before changing game files and allow retry'
$lock = [IO.File]::Open($legacyUninstaller, 'Open', 'Read', 'Read')
try {
    Invoke-Setup $Setup $legacy $false
} finally {
    $lock.Dispose()
}
Assert-That ((Get-FileHash -LiteralPath $legacyGame).Hash -eq $legacyGameHash) 'Changed the game while the unsafe uninstaller was locked'
Assert-That ((Get-FileHash -LiteralPath $legacyUninstaller).Hash -eq $legacyHash) 'Changed the locked uninstaller'
$lock = [IO.File]::Open($legacyGame, 'Open', 'Read', 'Read')
try {
    Invoke-Setup $Setup $legacy $false
} finally {
    $lock.Dispose()
}
Assert-That ((Get-FileHash -LiteralPath $legacyUninstaller).Hash -eq $candidateRemovalHash) 'Interrupted upgrade left the unsafe uninstaller in place'
Assert-That ((Get-FileHash -LiteralPath $legacyGame).Hash -eq $legacyGameHash) 'Changed the locked game during upgrade'
Invoke-Setup $Setup ''
Assert-That ((Get-ItemProperty -LiteralPath $appEntry).DisplayVersion -eq '0.9.62') 'Stale app version'
Assert-That ((Get-FileHash -LiteralPath $legacyGame).Hash -eq $installedGameHash) 'The upgrade did not install the new game'
Assert-OwnedRegistration $legacy
Assert-That ((Get-FileHash -LiteralPath $legacyUninstaller).Hash -ne $legacyHash) 'The recursive legacy uninstaller is still installed'
$foreignStartHash = Write-ForeignShortcut $startLink
Set-Item -LiteralPath $command -Value $foreignCommand
Set-ItemProperty -LiteralPath $appEntry -Name 'UninstallString' -Value 'redirected uninstaller'
Invoke-Uninstall $legacy
Assert-Missing @($desktopLink, (Join-Path $legacy 'LICENSE.txt'), (Join-Path $legacy 'Barlow-LICENSE.txt'), (Join-Path $legacy '600B-Character-LICENSE.txt'))
Assert-That ((Get-Content -LiteralPath $legacySentinel) -eq 'kept across upgrade') 'Lost file during legacy upgrade or removal'
Assert-That ((Get-ItemProperty -LiteralPath $appEntry).UninstallString -eq 'redirected uninstaller') 'Lost redirected app entry'
Assert-That ((Get-Item -LiteralPath $command).GetValue('') -eq $foreignCommand) 'Lost redirected protocol handler'
Assert-That ((Get-FileHash -LiteralPath $startLink).Hash -eq $foreignStartHash) 'Lost redirected Start shortcut'
Assert-That ((Get-Content -LiteralPath $profileSentinel) -eq 'player data') 'Lost local player data'

Remove-Item -LiteralPath $appEntry, $protocol -Recurse
Remove-Item -LiteralPath $startLink
Remove-Item -LiteralPath $profileSentinel
[IO.Directory]::Delete($profileDirectory)
Remove-Item -LiteralPath $workspace -Recurse
Write-Host 'Windows installer ownership checks passed.'
