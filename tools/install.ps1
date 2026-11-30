# Installs or updates Unabridged on Windows, with no admin rights:
#
#   powershell -ExecutionPolicy ByPass -c "irm https://github.com/hk-vk/unabridged/releases/latest/download/install.ps1 | iex"
#
# Downloads the latest per-user installer and runs it silently: a Start menu
# entry, an uninstaller, and an in-place update when it's already installed.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $release = Invoke-RestMethod 'https://api.github.com/repos/hk-vk/unabridged/releases/latest'
    $asset = $release.assets |
        Where-Object name -Match '^Unabridged-[0-9.]+-windows-x64-setup\.exe$' |
        Select-Object -First 1
    if (-not $asset) { throw 'No Windows installer in the latest release.' }
    $setup = Join-Path ([IO.Path]::GetTempPath()) $asset.name
    Write-Host "Downloading Unabridged $($release.tag_name)"
    Invoke-WebRequest $asset.browser_download_url -OutFile $setup -UseBasicParsing
    # An update replaces Unabridged.exe, which is locked while it runs.
    Get-Process Unabridged -ErrorAction SilentlyContinue | Stop-Process -Force
    Write-Host 'Installing'
    $run = Start-Process $setup -ArgumentList '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    Remove-Item $setup -ErrorAction SilentlyContinue
    if ($run.ExitCode -ne 0) { throw "The installer stopped with code $($run.ExitCode)." }
    Write-Host 'Unabridged is installed. Open it from the Start menu.'
}
